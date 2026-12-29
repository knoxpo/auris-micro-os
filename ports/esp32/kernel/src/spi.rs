//! Lets a thread sleep while an SPI transfer runs, so that others can use the processor, and lets
//! threads share a bus.
//!
//! What is in a `.text` section by name is in flash, unlike the rest of this package: while flash is
//! written, no thread could go on anyway.

use auris_chip_esp32::{
    pin::{Output, Pin},
    spi::{Bus, Error, Settings, Spi, Wait, on_interrupt},
};
use auris_kernel::{Deadline, Duration, Instant, Mutex, Semaphore, ThreadCx};
use auris_runtime_esp32::interrupt::{self, Level};

use embedded_hal::spi::{ErrorType, Operation};

use crate::in_interrupt;

static READY: [Semaphore; 2] = [const { Semaphore::with_max(0, 1) }; 2];

/// Not in RAM as the rest of this package: while flash is written, no thread could go on anyway.
#[unsafe(link_section = ".text.spi_handler")]
fn bus_two() {
    handle(Bus::Two);
}

#[unsafe(link_section = ".text.spi_handler")]
fn bus_three() {
    handle(Bus::Three);
}

fn handle(bus: Bus) {
    // SAFETY: only the two handlers above use this, for an interrupt of level 1.
    unsafe {
        in_interrupt(|cx| {
            on_interrupt(bus);
            READY[index(bus)].release_from_isr(cx);
        })
    }
}

const fn index(bus: Bus) -> usize {
    match bus {
        Bus::Two => 0,
        Bus::Three => 1,
    }
}

/// Blocks the thread until the bus interrupts.
struct Sleep<'a> {
    bus: Bus,
    cx: &'a ThreadCx,
}

impl Wait for Sleep<'_> {
    fn wait(&mut self, until: u64) {
        // If the time is over, the transfer notices that itself. A signal that is left from an
        // earlier piece only makes it look once more.
        let deadline = Deadline::at(Instant::from_micros(until));
        let _ = READY[index(self.bus)].acquire(self.cx, deadline);
    }

    fn pause(&mut self, us: u32) {
        self.cx.sleep(Duration::from_micros(us.into()));
    }
}

/// The controllers that a [`SpiBus`] uses. Each is set up at the first transfer.
static SHARED: [Mutex<Option<(SpiBus, Spi)>>; 2] = [const { Mutex::new(None) }; 2];

/// The lines that several devices share. A program talks to a [`SpiDevice`] on it. Copies are the same
/// bus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpiBus {
    bus: Bus,
    clock: Pin,
    mosi: Option<Pin>,
    miso: Option<Pin>,
}

impl SpiBus {
    /// Changes nothing on the pins yet. Only one per controller, and nothing else may use the
    /// controller: a transfer on a second one, with other pins, panics. In a constant, wrong pins do
    /// not compile.
    ///
    /// # Panics
    /// If two lines are on one pin, the clock or `mosi` is on one that is only an input, or there is
    /// neither `mosi` nor `miso`.
    pub const fn new(bus: Bus, clock: Pin, mosi: Option<Pin>, miso: Option<Pin>) -> Self {
        assert!(mosi.is_some() || miso.is_some(), "a bus without data");
        assert!(
            !clock.is_input_only(),
            "a clock on a pin that is only an input"
        );
        if let Some(mosi) = mosi {
            assert!(!mosi.is_input_only(), "mosi on a pin that is only an input");
            assert!(clock.number() != mosi.number(), "two lines on one pin");
        }
        if let Some(miso) = miso {
            assert!(clock.number() != miso.number(), "two lines on one pin");
        }
        if let (Some(mosi), Some(miso)) = (mosi, miso) {
            assert!(mosi.number() != miso.number(), "two lines on one pin");
        }
        Self {
            bus,
            clock,
            mosi,
            miso,
        }
    }

    /// The pins of the clock, `mosi` and `miso`. Only for the check of their order in
    /// `auris-start-esp32`: nothing else may use the pins of a bus.
    #[doc(hidden)]
    pub const fn __lines(&self) -> (Pin, Option<Pin>, Option<Pin>) {
        (self.clock, self.mosi, self.miso)
    }
}

/// A device on a bus, with its own chip select, speed and mode. Other devices can be on the same bus,
/// also in other threads.
#[derive(Debug)]
pub struct SpiDevice {
    bus: SpiBus,
    select: Output,
    settings: Settings,
}

impl SpiDevice {
    /// `select` has to be an output that starts high.
    ///
    /// # Panics
    /// If there is no such mode, or the bus cannot have this frequency.
    #[doc(hidden)]
    #[unsafe(link_section = ".text.spi")]
    pub fn new(bus: SpiBus, select: Output, frequency_hz: u32, mode: u8) -> Self {
        Self {
            bus,
            select,
            settings: Settings::new(frequency_hz, mode)
                .expect("the board module has checked the device"),
        }
    }

    /// The device for drivers that take the `SpiDevice` trait of `embedded-hal`, in this thread.
    pub const fn in_thread<'a>(&'a mut self, cx: &'a ThreadCx) -> ThreadSpi<'a> {
        ThreadSpi { device: self, cx }
    }
}

/// A [`SpiDevice`] in one thread. A transaction waits until those of other threads are done, and
/// nothing comes in between its operations. The chip select is low from its start to its end.
///
/// The thread sleeps while others have the bus, and while 64 bytes or the rest of them take longer
/// than 20 us. A shorter piece is waited for.
pub struct ThreadSpi<'a> {
    device: &'a mut SpiDevice,
    cx: &'a ThreadCx,
}

impl ErrorType for ThreadSpi<'_> {
    type Error = Error;
}

impl embedded_hal::spi::SpiDevice for ThreadSpi<'_> {
    #[unsafe(link_section = ".text.spi")]
    fn transaction(&mut self, operations: &mut [Operation<'_, u8>]) -> Result<(), Error> {
        let SpiDevice {
            bus: wanted,
            select,
            settings,
        } = &mut *self.device;
        let SpiBus {
            bus,
            clock,
            mosi,
            miso,
        } = *wanted;
        let mut shared = SHARED[index(bus)]
            .lock(self.cx, Deadline::NEVER)
            .expect("waits as long as it takes");
        let (first, spi) = shared.get_or_insert_with(|| {
            let (source, handler): (_, fn()) = match bus {
                Bus::Two => (bus.peripheral().source(), bus_two),
                Bus::Three => (bus.peripheral().source(), bus_three),
            };
            let source = source.expect("SPI has an interrupt");
            interrupt::connect(source, Level::One, handler);
            let spi = Spi::new(bus, clock, mosi, miso);
            (*wanted, spi.expect("only this module uses the controller"))
        });
        assert!(first == wanted, "two different buses on one controller");
        // Its clock stops in sleep. A long transfer on a slow bus takes seconds.
        #[cfg(feature = "sleep")]
        let _awake = crate::awake::Awake::for_system("spi", 10_000);
        let mut sleep = Sleep { bus, cx: self.cx };
        spi.transaction(*settings, operations, select, &mut sleep)
    }
}
