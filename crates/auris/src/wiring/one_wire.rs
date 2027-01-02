//! The types of the board module for 1-Wire buses and the sensors on them.

use auris_ds18b20::Ds18b20;
use auris_start_esp32::{io::one_wire::OneWireBus, wiring::Pin};

pub use auris_ds18b20::{Error as TemperatureError, Temperature};
pub use auris_one_wire::{
    Address as OneWireAddress, Bus as OneWireTrait, Error as OneWireError, Search as OneWireSearch,
};
pub use auris_start_esp32::io::one_wire::ThreadOneWire;

use super::{Reading, Sleep, ThreadClock};
use crate::{
    ThreadCx,
    device::{
        self,
        temperature::v1::{self, TemperatureLimits},
    },
};

/// A 1-Wire bus, for any number of devices and threads. Copies are the same bus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OneWire(OneWireBus);

impl OneWire {
    /// The bus for this thread alone, until the program drops what it gets. Other threads wait for it
    /// here, for as long as that takes. Use it with the trait [`OneWireTrait`], and with
    /// [`OneWireSearch`] for the addresses of the devices.
    ///
    /// # Panics
    /// If this thread has the bus already.
    pub fn in_thread<'a>(&self, cx: &'a ThreadCx) -> ThreadOneWire<'a> {
        self.0.in_thread(cx)
    }
}

/// `number` is that of the chip.
///
/// # Panics
/// If there is no such bus, or if the pin is only an input.
pub const fn __one_wire(number: u8, pin: Pin) -> OneWire {
    OneWire(OneWireBus::new(number, pin))
}

/// The temperature sensor DS18B20. It needs its own power line.
#[derive(Debug)]
pub struct TemperatureSensor {
    bus: OneWire,
}

impl TemperatureSensor {
    #[doc(hidden)]
    pub const fn new(bus: OneWire) -> Self {
        Self { bus }
    }

    /// For a program that takes any temperature sensor, with the trait `TemperatureSensor` of
    /// `auris::device`. As with [`measure`](Self::measure), it has to be the only device on its bus. The bus
    /// is free for others between two measurements, and each measurement waits until no other thread has it.
    ///
    /// What it gives keeps the sensor until it is dropped, also if nothing uses it any more. To call
    /// `measure` in the same function, pass it on directly or `drop` it first.
    ///
    /// # Panics
    /// A measurement does, if this thread has the bus itself at that moment, from [`OneWire::in_thread`].
    pub fn in_thread<'a>(&'a mut self, cx: &'a ThreadCx) -> impl v1::TemperatureSensor + use<'a> {
        InThread { bus: self.bus, cx }
    }

    /// Measures once, if this is the only device on its bus. The thread sleeps for up to 750 ms, or a
    /// second if the sensor stops halfway, and other threads cannot use the bus meanwhile. Without a
    /// sensor it fails at once, and one that comes back works at the next call.
    pub fn measure(&mut self, cx: &ThreadCx) -> Result<Reading<Temperature>, TemperatureError> {
        self.read(cx, Ds18b20::new(self.bus.in_thread(cx)))
    }

    /// The same for the sensor with this address, if there are several devices on the bus.
    pub fn measure_at(
        &mut self,
        cx: &ThreadCx,
        address: OneWireAddress,
    ) -> Result<Reading<Temperature>, TemperatureError> {
        self.read(cx, Ds18b20::with_address(self.bus.in_thread(cx), address))
    }

    fn read(
        &self,
        cx: &ThreadCx,
        mut sensor: Ds18b20<ThreadOneWire<'_>>,
    ) -> Result<Reading<Temperature>, TemperatureError> {
        let value = sensor.measure(&mut Sleep(cx))?;
        Ok(Reading {
            value,
            at: cx.now(),
        })
    }
}

/// Takes the bus only while it measures, because nobody else can use it meanwhile.
struct InThread<'a> {
    bus: OneWire,
    cx: &'a ThreadCx,
}

impl v1::TemperatureSensor for InThread<'_> {
    fn temperature_limits(&self) -> TemperatureLimits {
        auris_ds18b20::LIMITS
    }

    async fn measure_temperature(
        &mut self,
    ) -> Result<device::Reading<v1::Temperature>, device::Error> {
        let sensor = Ds18b20::new(self.bus.in_thread(self.cx));
        let mut sensor = sensor.with_clock(ThreadClock::new(self.cx));
        sensor.measure_temperature().await
    }
}
