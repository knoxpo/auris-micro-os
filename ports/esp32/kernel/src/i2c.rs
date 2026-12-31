//! Lets a thread sleep while an I2C transfer runs, so that others can use the processor, and lets
//! threads share a bus.

use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

use auris_chip_esp32::{
    i2c::{Bus, Config, ConfigError, Error, I2c, Wait, on_interrupt},
    pin::Pin,
};
use auris_kernel::{Deadline, Instant, Mutex, Semaphore, ThreadCx};
use auris_runtime_esp32::interrupt::{self, Level};

use embedded_hal::i2c::{ErrorType, Operation};

use crate::in_interrupt;

static READY: [Semaphore; 2] = [const { Semaphore::with_max(0, 1) }; 2];
static CONNECTED: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];

/// Whoever waits brings a waker of their own, and that is normally in flash. So these handlers are
/// in flash on purpose, unlike the rest of this package: then the runtime keeps them waiting while
/// flash is written.
#[unsafe(link_section = ".text.i2c_handler")]
fn bus_zero() {
    handle(Bus::Zero);
}

#[unsafe(link_section = ".text.i2c_handler")]
fn bus_one() {
    handle(Bus::One);
}

fn handle(bus: Bus) {
    // SAFETY: only the two handlers above use this, for an interrupt of level 1.
    unsafe {
        in_interrupt(|cx| {
            on_interrupt(bus);
            READY[bus as usize].release_from_isr(cx);
        })
    }
}

/// Connects the interrupt of a bus, if that has not happened yet. [`Sleep`] and async transfers
/// need it.
pub fn connect(bus: Bus) {
    if !CONNECTED[bus as usize].swap(true, Relaxed) {
        let handler = match bus {
            Bus::Zero => bus_zero,
            Bus::One => bus_one,
        };
        interrupt::connect(bus.source(), Level::One, handler);
    }
}

/// Blocks the thread until the bus interrupts. Needs [`connect`].
pub struct Sleep<'a>(pub &'a ThreadCx);

impl Wait for Sleep<'_> {
    fn wait(&mut self, bus: Bus, until: u64) {
        // If the time is over, the transfer notices that itself. A signal that is left from an
        // earlier step only makes it look once more.
        let deadline = Deadline::at(Instant::from_micros(until));
        let _ = READY[bus as usize].acquire(self.0, deadline);
    }
}

/// The controllers that a [`I2cBus`] uses. Each is set up at the first transfer.
static SHARED: [Mutex<Option<(I2cBus, I2c<()>)>>; 2] = [const { Mutex::new(None) }; 2];

/// A bus for any number of devices and threads. Copies are the same bus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct I2cBus {
    bus: Bus,
    clock: Pin,
    data: Pin,
    config: Config,
}

impl I2cBus {
    /// Changes nothing on the pins yet. The first one with a transfer keeps the controller for ever. A
    /// transfer on another one, with other pins or another speed, gives [`Error::InUse`] and sends
    /// nothing, and so does one while an [`I2c`] has the controller. In a constant, wrong pins do not
    /// compile.
    ///
    /// # Panics
    /// If both lines are on one pin, or on one that is only an input.
    pub const fn new(bus: Bus, clock: Pin, data: Pin, config: Config) -> Self {
        assert!(clock.number() != data.number(), "two lines on one pin");
        assert!(
            !clock.is_input_only() && !data.is_input_only(),
            "a bus on a pin that is only an input"
        );
        Self {
            bus,
            clock,
            data,
            config,
        }
    }

    /// The pins of the clock and of the data. Only for the check of their order in
    /// `auris-start-esp32`: nothing else may use the pins of a bus.
    #[doc(hidden)]
    pub const fn __lines(&self) -> (Pin, Pin) {
        (self.clock, self.data)
    }

    /// The bus for drivers that take the `embedded-hal` trait, in this thread.
    pub const fn in_thread<'a>(&self, cx: &'a ThreadCx) -> ThreadBus<'a> {
        ThreadBus { shared: *self, cx }
    }
}

/// A [`I2cBus`] in one thread. A transaction waits until those of other threads are done, and
/// nothing comes in between its operations. The thread sleeps meanwhile.
///
/// Between two transactions, others can use the bus. A device does not notice that, but the
/// program has to make sure that only one thread at a time talks to the same device.
pub struct ThreadBus<'a> {
    shared: I2cBus,
    cx: &'a ThreadCx,
}

impl ErrorType for ThreadBus<'_> {
    type Error = Error;
}

impl embedded_hal::i2c::I2c for ThreadBus<'_> {
    fn transaction(&mut self, address: u8, operations: &mut [Operation<'_>]) -> Result<(), Error> {
        let I2cBus {
            bus,
            clock,
            data,
            config,
        } = self.shared;
        let mut shared = SHARED[bus as usize]
            .lock(self.cx, Deadline::NEVER)
            .expect("waits as long as it takes");
        if shared.is_none() {
            match I2c::new(bus, clock, data, config, ()) {
                Ok(i2c) => *shared = Some((self.shared, i2c)),
                Err(ConfigError::InUse) => return Err(Error::InUse),
                Err(_) => panic!("the board module has checked the bus"),
            }
            connect(bus);
        }
        let Some((_, i2c)) = shared.as_mut().filter(|(first, _)| *first == self.shared) else {
            return Err(Error::InUse);
        };
        // Its clock stops in sleep. Every transfer has a time limit, which is far shorter.
        #[cfg(feature = "sleep")]
        let _awake = crate::awake::Awake::for_system("i2c", 1_000);
        i2c.transaction_with(address, operations, &mut Sleep(self.cx))
    }
}
