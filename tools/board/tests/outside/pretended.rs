//! What the board module needs of `auris`, for the computer: the wiring writes down what it is told, and
//! `device` also has a version 2 of the light sensor, which does not exist yet. So the modules of
//! `auris-board` are compiled here and run.
#![allow(dead_code)]

use std::cell::RefCell;

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn log(line: String) {
    LOG.with_borrow_mut(|log| log.push(line));
}

/// What happened on the wires since the last call.
pub fn happened() -> Vec<String> {
    LOG.take()
}

pub struct ThreadCx;

#[macro_export]
macro_rules! __if_async {
    ($($code:tt)*) => { $($code)* };
}

/// The stand-in has no shell.
#[macro_export]
macro_rules! __if_shell {
    ($($code:tt)*) => {};
}

// The real one.
#[path = "../../../../crates/auris/src/wiring/low_output.rs"]
mod low_output;
use wiring::Output;

pub mod wiring {
    pub use super::low_output::__LowOutput;
    use std::convert::Infallible;

    use embedded_hal::{delay::DelayNs, digital, i2c, pwm};

    use super::{ThreadCx, log};
    use crate::device::{
        Clock, Error, Time,
        bit_output::{BitFormat, BitOutput},
    };

    #[derive(Debug)]
    pub enum Pull {
        None,
        Up,
        Down,
    }

    pub const fn __pin(number: u8) -> u8 {
        number
    }

    pub const fn __i2c_bus(number: u8, _sda: u8, _scl: u8, _frequency_hz: u32) -> I2cBus {
        I2cBus(number)
    }

    #[derive(Clone, Copy, Debug)]
    pub struct I2cBus(u8);

    impl I2cBus {
        pub fn in_thread<'a>(&self, cx: &'a ThreadCx) -> ThreadBus<'a> {
            ThreadBus(self.0, cx)
        }
    }

    pub struct ThreadBus<'a>(u8, &'a ThreadCx);

    impl i2c::ErrorType for ThreadBus<'_> {
        type Error = i2c::ErrorKind;
    }

    /// Everything that is read is 1.
    impl i2c::I2c for ThreadBus<'_> {
        fn transaction(
            &mut self,
            address: u8,
            operations: &mut [i2c::Operation<'_>],
        ) -> Result<(), i2c::ErrorKind> {
            for operation in operations {
                match operation {
                    i2c::Operation::Read(bytes) => bytes.fill(1),
                    i2c::Operation::Write(bytes) => {
                        log(format!("i2c{} {address:#04x} {bytes:?}", self.0));
                    }
                }
            }
            Ok(())
        }
    }

    pub struct TaskBus(I2cBus);

    impl TaskBus {
        pub const fn __new(bus: I2cBus) -> Self {
            Self(bus)
        }
    }

    impl i2c::ErrorType for TaskBus {
        type Error = i2c::ErrorKind;
    }

    impl embedded_hal_async::i2c::I2c for TaskBus {
        async fn transaction(
            &mut self,
            address: u8,
            operations: &mut [i2c::Operation<'_>],
        ) -> Result<(), i2c::ErrorKind> {
            log("in a task".into());
            i2c::I2c::transaction(&mut self.0.in_thread(&ThreadCx), address, operations)
        }
    }

    pub struct ThreadClock<'a>(&'a ThreadCx);

    impl<'a> ThreadClock<'a> {
        pub const fn new(cx: &'a ThreadCx) -> Self {
            Self(cx)
        }
    }

    impl DelayNs for ThreadClock<'_> {
        fn delay_ns(&mut self, ns: u32) {
            log(format!("waits {} ms", ns / 1_000_000));
        }
    }

    impl Clock for ThreadClock<'_> {
        fn now(&self) -> Time {
            Time(7)
        }
    }

    pub struct TaskClock(());

    impl TaskClock {
        pub const fn __new() -> Self {
            Self(())
        }
    }

    impl embedded_hal_async::delay::DelayNs for TaskClock {
        async fn delay_ns(&mut self, ns: u32) {
            log(format!("waits {} ms in a task", ns / 1_000_000));
        }
    }

    impl Clock for TaskClock {
        fn now(&self) -> Time {
            Time(8)
        }
    }

    #[derive(Debug)]
    pub struct Input(u8);

    impl Input {
        pub fn new(pin: u8, pull: Pull) -> Self {
            log(format!("GPIO{pin} is an input with {pull:?}"));
            Self(pin)
        }
    }

    impl digital::ErrorType for Input {
        type Error = Infallible;
    }

    impl digital::InputPin for Input {
        fn is_high(&mut self) -> Result<bool, Infallible> {
            Ok(true)
        }
        fn is_low(&mut self) -> Result<bool, Infallible> {
            Ok(false)
        }
    }

    #[derive(Debug)]
    pub struct Output(u8);

    impl Output {
        pub fn new(pin: u8, high: bool) -> Self {
            log(format!("GPIO{pin} starts at {}", u8::from(high)));
            Self(pin)
        }
    }

    impl digital::ErrorType for Output {
        type Error = Infallible;
    }

    impl digital::OutputPin for Output {
        fn set_low(&mut self) -> Result<(), Infallible> {
            log(format!("GPIO{} is 0", self.0));
            Ok(())
        }
        fn set_high(&mut self) -> Result<(), Infallible> {
            log(format!("GPIO{} is 1", self.0));
            Ok(())
        }
    }

    #[derive(Debug)]
    pub struct PwmOutput(u8);

    impl PwmOutput {
        pub fn new(pin: u8, output: u8, timer: u8, frequency_hz: u32, active_low: bool) -> Self {
            log(format!(
                "GPIO{pin} is PWM output {output} with timer {timer}, {frequency_hz} Hz, {active_low}"
            ));
            Self(pin)
        }
    }

    impl pwm::ErrorType for PwmOutput {
        type Error = Infallible;
    }

    impl pwm::SetDutyCycle for PwmOutput {
        fn max_duty_cycle(&self) -> u16 {
            1000
        }
        fn set_duty_cycle(&mut self, duty: u16) -> Result<(), Infallible> {
            log(format!("GPIO{} is on for {duty}", self.0));
            Ok(())
        }
    }

    #[derive(Debug)]
    pub struct BitPulses(u8);

    impl BitPulses {
        pub fn new(pin: u8) -> Self {
            log(format!("GPIO{pin} is for bits"));
            Self(pin)
        }
        pub fn in_thread<'a>(&'a mut self, _cx: &'a ThreadCx) -> ThreadBits<'a> {
            ThreadBits(self)
        }
    }

    pub struct ThreadBits<'a>(&'a mut BitPulses);

    impl BitOutput for ThreadBits<'_> {
        async fn send_bits(&mut self, bytes: &[u8], format: &BitFormat) -> Result<(), Error> {
            let (pin, rest_us) = (self.0.0, format.rest_us);
            log(format!("GPIO{pin} sends {bytes:?}, rests {rest_us} us"));
            Ok(())
        }
    }

    pub struct TaskBits<'a>(&'a mut BitPulses);

    impl<'a> TaskBits<'a> {
        pub const fn __new(pulses: &'a mut BitPulses) -> Self {
            Self(pulses)
        }
    }

    impl BitOutput for TaskBits<'_> {
        async fn send_bits(&mut self, bytes: &[u8], format: &BitFormat) -> Result<(), Error> {
            log("in a task".into());
            self.0.in_thread(&ThreadCx).send_bits(bytes, format).await
        }
    }
}

pub mod device {
    #![allow(async_fn_in_trait)]

    pub use auris_device::*;

    pub mod light_sensor {
        pub use auris_device::light_sensor::v1;

        /// Made up, for the rules about versions.
        pub mod v2 {
            use super::v1::{self, ContinuousLight, Illuminance, LightLimits};
            use crate::device::{Error, Reading};

            pub trait LightSensor {
                async fn measure_light_twice(&mut self) -> Result<[Illuminance; 2], Error>;
            }

            /// Makes a sensor of version 2 from one of version 1, and passes on the rest.
            pub struct FromV1<T>(pub T);

            impl<T: v1::LightSensor> LightSensor for FromV1<T> {
                async fn measure_light_twice(&mut self) -> Result<[Illuminance; 2], Error> {
                    let first = self.0.measure_light().await?.value;
                    Ok([first, self.0.measure_light().await?.value])
                }
            }

            impl<T: v1::LightSensor> v1::LightSensor for FromV1<T> {
                fn light_limits(&self) -> LightLimits {
                    self.0.light_limits()
                }
                async fn measure_light(&mut self) -> Result<Reading<Illuminance>, Error> {
                    self.0.measure_light().await
                }
            }

            impl<T: ContinuousLight> ContinuousLight for FromV1<T> {
                async fn start_light(&mut self) -> Result<(), Error> {
                    self.0.start_light().await
                }
                async fn next_light(&mut self) -> Result<Reading<Illuminance>, Error> {
                    self.0.next_light().await
                }
                async fn stop_light(&mut self) -> Result<(), Error> {
                    self.0.stop_light().await
                }
            }
        }
    }
}
