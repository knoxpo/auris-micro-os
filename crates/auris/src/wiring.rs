//! What the fields of the board module are: buses, and devices with the driver that the board file
//! names. The drivers know no chip and no kernel, so this connects them to both.
//!
//! A program cannot make a device itself, and cannot reach the pin of one.

use core::convert::Infallible;

use auris_adc_voltage::Scale;
use auris_vl53l0x::Vl53l0x;
use embedded_hal::delay::DelayNs;

pub use auris_adc_voltage::Voltage;
pub use auris_gpio_button::Event as ButtonEvent;
pub use auris_start_esp32::wiring::{
    AnalogError, AnalogPin, I2cBus, I2cError, Input, Output, Pull, ThreadBus,
};
/// Only for the code that `board!` makes. They take any pin by its number, unchecked against the
/// board file.
#[doc(hidden)]
pub use auris_start_esp32::wiring::{i2c_bus as __i2c_bus, pin as __pin};
pub use auris_vl53l0x::{Distance, Reason as NoDistance};

use crate::{Deadline, Duration, Instant, ThreadCx, TimedOut, device::light};

/// What a sensor measured, and when it was done. How old it may be is for the program to say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading<T> {
    pub value: T,
    pub at: Instant,
}

/// A device on a bus, for a driver that the program brings. Other devices can be on the same bus,
/// also in other threads:
///
/// ```ignore
/// let mut i2c = board.clock.bus.in_thread(&cx);
/// i2c.write(board.clock.address, &[0])?;
/// ```
#[derive(Debug)]
pub struct I2cDevice {
    pub bus: I2cBus,
    pub address: u8,
}

impl I2cDevice {
    #[doc(hidden)]
    pub const fn new(bus: I2cBus, address: u8) -> Self {
        Self { bus, address }
    }
}

/// Reports when it is pressed, held for long, and let go. A button that is held at the start does
/// nothing until it was let go once.
#[derive(Debug)]
pub struct Button {
    driver: auris_gpio_button::Button<Input>,
    /// Wakes the chip from deep sleep, if `auris.toml` has `[services.sleep]`.
    pub wake: bool,
    /// May use the one edge interrupt of its group of pins. Nothing does that yet.
    pub edge_interrupt: bool,
    /// To find it among those that woke the chip.
    #[cfg(feature = "sleep")]
    pub(crate) pin: u8,
}

impl Button {
    /// Short enough for the bouncing of a contact.
    pub const POLL: Duration = Duration::from_millis(5);

    #[doc(hidden)]
    pub fn new(
        input: Input,
        active_low: bool,
        debounce_ms: u32,
        long_press_ms: u32,
        wake: bool,
        edge_interrupt: bool,
    ) -> Self {
        Self {
            #[cfg(feature = "sleep")]
            pin: input.number(),
            driver: auris_gpio_button::Button::new(input, active_low, debounce_ms, long_press_ms),
            wake,
            edge_interrupt,
        }
    }

    /// Looks at the button without waiting. For a thread that watches several, or does other work:
    /// call it every [`POLL`](Self::POLL). It cannot see a press that comes and goes between two
    /// calls.
    pub fn poll(&mut self, cx: &ThreadCx) -> Option<ButtonEvent> {
        let event = sure(self.driver.poll(cx.now().as_micros()));
        // Pressed or held, it is in use.
        #[cfg(feature = "sleep")]
        if !self.driver.is_at_rest() {
            crate::sleep::used_by(self.pin);
        }
        event
    }

    /// Sleeps until something happens, and looks at the button every [`POLL`](Self::POLL). With light sleep,
    /// it does not look while the button is at rest: the pin wakes the device.
    pub fn next(&mut self, cx: &ThreadCx, deadline: Deadline) -> Result<ButtonEvent, TimedOut> {
        loop {
            if let Some(event) = self.poll(cx) {
                return Ok(event);
            }
            if deadline <= Deadline::at(cx.now()) {
                return Err(TimedOut);
            }
            // In light sleep, a pin wakes the device, and nobody has to look until then.
            #[cfg(feature = "light-sleep")]
            if self.driver.is_at_rest() && crate::sleep::is_light() {
                let pressed = !self.driver.is_active_low();
                let _ = auris_start_esp32::light::wait_for_level(
                    cx,
                    __pin(self.pin),
                    pressed,
                    deadline,
                );
                continue;
            }
            cx.sleep(Self::POLL);
        }
    }

    /// As of the last look, without the bouncing.
    pub fn is_pressed(&self) -> bool {
        self.driver.is_pressed()
    }
}

/// It is off at first, and after a panic. While the chip resets, only a resistor on the board can
/// keep it off.
#[derive(Debug)]
pub struct Light(auris_gpio_led::Led<Output>);

impl Light {
    #[doc(hidden)]
    pub fn new(output: Output, active_low: bool) -> Self {
        Self(sure(auris_gpio_led::Led::new(output, active_low)))
    }

    pub fn set(&mut self, on: bool) {
        sure(self.0.set(on));
    }

    pub fn is_on(&self) -> bool {
        self.0.is_on()
    }

    /// For a program that takes any light, with the trait `Light` of `auris::device`.
    pub fn in_thread(&mut self, _cx: &ThreadCx) -> impl light::v1::Light {
        self
    }
}

impl light::v1::Light for Light {
    async fn turn(&mut self, on: bool) -> Result<(), crate::device::Error> {
        self.0.turn(on).await
    }

    fn is_on(&self) -> Option<bool> {
        light::v1::Light::is_on(&self.0)
    }
}

/// A light that stands for a pump or a valve. Only for a light: nothing here makes it safe to
/// connect a real one. As [`Light`], and it is also off once the program drops it.
#[derive(Debug)]
pub struct Indicator(auris_mock_indicator::Indicator<Output>);

impl Indicator {
    #[doc(hidden)]
    pub fn new(output: Output, active_low: bool) -> Self {
        let driver = auris_mock_indicator::Indicator::new(output, active_low);
        Self(sure(driver))
    }

    pub fn set(&mut self, on: bool) {
        sure(self.0.set(on));
    }

    pub fn is_on(&self) -> bool {
        self.0.is_on()
    }

    /// For a program that takes any light, with the trait `Light` of `auris::device`.
    pub fn in_thread(&mut self, _cx: &ThreadCx) -> impl light::v1::Light {
        self
    }
}

impl light::v1::Light for Indicator {
    async fn turn(&mut self, on: bool) -> Result<(), crate::device::Error> {
        self.0.turn(on).await
    }

    fn is_on(&self) -> Option<bool> {
        light::v1::Light::is_on(&self.0)
    }
}

/// Why there is no distance.
pub type DistanceError = auris_vl53l0x::Error<I2cError>;

/// Measures how far away something is. Other devices can be on the same bus.
#[derive(Debug)]
pub struct DistanceSensor {
    bus: I2cBus,
}

impl DistanceSensor {
    #[doc(hidden)]
    pub const fn new(bus: I2cBus, address: u8) -> Self {
        assert!(address == auris_vl53l0x::ADDRESS);
        Self { bus }
    }

    /// Measures once. The thread sleeps for about 40 ms, or half a second if the sensor stops
    /// halfway, and as long as other threads use the bus. Without a sensor it fails at once, and
    /// one that comes back works at the next call.
    pub fn measure(&mut self, cx: &ThreadCx) -> Result<Reading<Distance>, DistanceError> {
        let value = Vl53l0x::new(self.bus.in_thread(cx)).measure(&mut Sleep(cx))?;
        Ok(Reading {
            value,
            at: cx.now(),
        })
    }
}

/// A voltage, such as that of a battery, on the pin itself or behind two resistors.
#[derive(Debug)]
pub struct VoltageInput {
    pin: AnalogPin,
    scale: Scale,
}

impl VoltageInput {
    /// With 0 for both resistors, there are none.
    #[doc(hidden)]
    pub const fn new(
        pin: AnalogPin,
        upper_ohms: u32,
        lower_ohms: u32,
        calibration: Option<[auris_adc_voltage::Point; 2]>,
    ) -> Self {
        let lower_ohms = if upper_ohms == 0 { 1 } else { lower_ohms };
        Self {
            pin,
            scale: Scale::new(upper_ohms, lower_ohms, calibration),
        }
    }

    /// Reads the pin 16 times and takes the average. If one of them fails, there is no voltage: for
    /// example, the pin has to be between 0.15 and about 2.2 V.
    pub fn measure(&mut self, cx: &ThreadCx) -> Result<Reading<Voltage>, AnalogError> {
        let value = self.scale.measure(|| self.pin.millivolts(cx))?;
        Ok(Reading {
            value,
            at: cx.now(),
        })
    }
}

/// The board module passes these by position, and nothing here runs on this computer. So the
/// compiler checks that they arrive at their place.
const _: () = {
    const fn millivolts(input: VoltageInput) -> u32 {
        // 1000 mV on the pin.
        input
            .scale
            .voltage(1000 * auris_adc_voltage::READINGS as u64)
            .millivolts
    }
    const PIN: AnalogPin = AnalogPin::new(__pin(34));
    assert!(millivolts(VoltageInput::new(PIN, 0, 0, None)) == 1000);
    assert!(millivolts(VoltageInput::new(PIN, 200_000, 100_000, None)) == 3000);
    let points = Some([(2000, 2100), (4000, 4300)]);
    assert!(millivolts(VoltageInput::new(PIN, 200_000, 100_000, points)) == 3200);
};

/// Pins of the chip do not fail.
fn sure<T>(result: Result<T, Infallible>) -> T {
    let Ok(value) = result;
    value
}

/// Lets other threads run while a driver waits.
struct Sleep<'a>(&'a ThreadCx);

impl DelayNs for Sleep<'_> {
    fn delay_ns(&mut self, ns: u32) {
        let us = u64::from(ns.div_ceil(1000));
        self.0.sleep(Duration::from_micros(us));
    }
}

// One file for each. What such a driver has for programs is public there and named here.
mod low_output;
mod one_wire;
mod outside;
mod pulse;
mod pwm;
mod spi;
mod uart;

#[doc(hidden)]
pub use low_output::__LowOutput;
#[doc(hidden)]
pub use one_wire::__one_wire;
pub use one_wire::{
    OneWire, OneWireAddress, OneWireError, OneWireSearch, OneWireTrait, Temperature,
    TemperatureError, TemperatureSensor, ThreadOneWire,
};
pub use outside::ThreadClock;
#[cfg(feature = "async")]
pub use outside::{TaskBus, TaskClock};
pub use pulse::{Pulse, PulseError, PulseInput, Wave};
pub use pwm::PwmOutput;
#[doc(hidden)]
pub use spi::__spi_bus;
pub use spi::{SpiBus, SpiDevice, SpiError, ThreadSpi};
#[doc(hidden)]
pub use uart::__uart;
pub use uart::{LostInput, Parity, ThreadUart, Uart, UartError};
