//! The types of the board module for 1-Wire buses and the sensors on them.

use auris_ds18b20::Ds18b20;
use auris_start_esp32::{io::one_wire::OneWireBus, wiring::Pin};

pub use auris_ds18b20::{Error as TemperatureError, Temperature};
pub use auris_one_wire::{
    Address as OneWireAddress, Bus as OneWireTrait, Error as OneWireError, Search as OneWireSearch,
};
pub use auris_start_esp32::io::one_wire::ThreadOneWire;

use super::{Reading, Sleep};
use crate::ThreadCx;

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
