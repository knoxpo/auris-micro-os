//! Lets a thread sleep while a 1-Wire bus sends and receives, and lets threads share a bus.
//!
//! What names its section is in flash, unlike the rest of this package: no thread runs while flash is
//! written.

use auris_chip_esp32::{
    one_wire::{BUSES, OneWire},
    pin::Pin,
    pulse::INPUTS,
};
use auris_kernel::{Deadline, Instant, Mutex, MutexGuard, ThreadCx};
use auris_one_wire::{Bus, Error};

use crate::rmt;

/// The hardware that each [`OneWireBus`] uses. Set up at the first use.
static SHARED: [Mutex<Option<(Pin, OneWire)>>; BUSES as usize] =
    [const { Mutex::new(None) }; BUSES as usize];

/// A bus for any number of devices and threads. Copies are the same bus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OneWireBus {
    number: u8,
    pin: Pin,
}

impl OneWireBus {
    /// Changes nothing on the pin yet. Only one pin for each number: a second one panics when it is
    /// used. In a constant, a wrong pin does not compile.
    ///
    /// # Panics
    /// If there is no such bus, or if the pin is only an input.
    pub const fn new(number: u8, pin: Pin) -> Self {
        assert!(number < BUSES, "the chip has no such 1-Wire bus");
        assert!(!pin.is_input_only(), "a bus on a pin that is only an input");
        Self { number, pin }
    }

    /// The bus for this thread alone, until this is dropped. Other threads wait for it here as long as
    /// it takes, because a command on 1-Wire only makes sense together with the reset before it.
    ///
    /// # Panics
    /// If this thread has the bus already.
    pub fn in_thread<'a>(&self, cx: &'a ThreadCx) -> ThreadOneWire<'a> {
        let mut shared = SHARED[usize::from(self.number)]
            .lock(cx, Deadline::NEVER)
            .expect("waits as long as it takes");
        let (pin, _) = shared.get_or_insert_with(|| {
            let bus = OneWire::new(self.number, self.pin);
            rmt::connect();
            (self.pin, bus)
        });
        assert!(*pin == self.pin, "one 1-Wire bus on two pins");
        ThreadOneWire {
            shared,
            receiver: usize::from(INPUTS + self.number),
            cx,
        }
    }
}

/// A [`OneWireBus`] while one thread has it. The thread sleeps while the hardware works.
pub struct ThreadOneWire<'a> {
    shared: MutexGuard<'static, Option<(Pin, OneWire)>>,
    /// Its place in `rmt::RECEIVERS`, behind the pulse inputs.
    receiver: usize,
    cx: &'a ThreadCx,
}

impl ThreadOneWire<'_> {
    /// The bus, and what waits for it.
    fn parts(&mut self) -> (&mut OneWire, impl FnMut(u64)) {
        let (cx, receiver) = (self.cx, self.receiver);
        let wait = move |until| {
            rmt::wait(cx, receiver, Deadline::at(Instant::from_micros(until)));
        };
        let (_, bus) = self.shared.as_mut().expect("`in_thread` has set it up");
        (bus, wait)
    }
}

impl Bus for ThreadOneWire<'_> {
    #[unsafe(link_section = ".text.one_wire")]
    fn reset(&mut self) -> Result<(), Error> {
        // The clock of the RMT stops in sleep. This takes a few milliseconds at most.
        #[cfg(feature = "sleep")]
        let _awake = crate::awake::Awake::for_system("1-wire", 1_000);
        let (bus, wait) = self.parts();
        bus.reset(wait)
    }

    #[unsafe(link_section = ".text.one_wire")]
    fn exchange(&mut self, bits: u8, count: u8) -> Result<u8, Error> {
        // The clock of the RMT stops in sleep. This takes a few milliseconds at most.
        #[cfg(feature = "sleep")]
        let _awake = crate::awake::Awake::for_system("1-wire", 1_000);
        let (bus, wait) = self.parts();
        bus.exchange(bits, count, wait)
    }
}
