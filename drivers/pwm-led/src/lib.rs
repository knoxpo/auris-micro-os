//! A light on a PWM output: on or off, with a brightness. Uses no heap and no buffer.
//!
//! It provides `light.v1` and `light.dim.v1`. A light that is on while its pin is low needs an output that
//! is turned around, because the driver does not know the pin.
#![no_std]
#![forbid(unsafe_code)]

use core::marker::PhantomData;

use auris_device::{
    Error,
    light::v1::{Brightness, Dim, Light, Wanted},
};
use embedded_hal::pwm::SetDutyCycle;

/// What it is connected to.
#[derive(Debug)]
pub struct Bind<P> {
    /// Its light is the brighter the longer the output is on.
    pub output: P,
}

/// It has none.
#[derive(Clone, Copy, Debug)]
pub struct Options {}

/// A light on the PWM output `P`. `T` is the clock that every driver gets, and this one needs none.
#[derive(Debug)]
pub struct PwmLed<P, T> {
    output: P,
    wanted: Wanted,
    clock: PhantomData<T>,
}

impl<P: SetDutyCycle, T> PwmLed<P, T> {
    /// Leaves the output as it is.
    pub fn new(bind: Bind<P>, _clock: T, _options: Options) -> Self {
        Self {
            output: bind.output,
            wanted: Wanted::NEW,
            clock: PhantomData,
        }
    }

    fn show(&mut self) -> Result<(), Error> {
        let Some(on) = self.wanted.send() else {
            return Ok(());
        };
        let duty = if on {
            self.wanted.brightness.step_of(self.output.max_duty_cycle())
        } else {
            0
        };
        self.output.set_duty_cycle(duty).map_err(Error::pwm)?;
        self.wanted.accepted();
        Ok(())
    }
}

impl<P: SetDutyCycle, T> Light for PwmLed<P, T> {
    async fn turn(&mut self, on: bool) -> Result<(), Error> {
        self.wanted.turn(on);
        self.show()
    }

    fn is_on(&self) -> Option<bool> {
        self.wanted.is_on()
    }
}

impl<P: SetDutyCycle, T> Dim for PwmLed<P, T> {
    async fn set_brightness(&mut self, to: Brightness) -> Result<(), Error> {
        self.wanted.brightness = to;
        self.show()
    }

    fn brightness_steps(&self) -> u16 {
        self.output.max_duty_cycle()
    }
}

#[cfg(test)]
mod tests {
    use auris_device::{check, wait};
    use embedded_hal::pwm::{ErrorKind, ErrorType};

    use super::*;

    /// Keeps its duty, and how often it was set. Fails on purpose if `broken`.
    struct Output {
        most: u16,
        duty: u16,
        calls: u32,
        broken: bool,
    }
    impl ErrorType for Output {
        type Error = ErrorKind;
    }
    impl SetDutyCycle for Output {
        fn max_duty_cycle(&self) -> u16 {
            self.most
        }
        fn set_duty_cycle(&mut self, duty: u16) -> Result<(), ErrorKind> {
            if self.broken {
                return Err(ErrorKind::Other);
            }
            assert!(duty <= self.most);
            self.duty = duty;
            self.calls += 1;
            Ok(())
        }
    }

    /// The output is as it was left before a restart.
    fn led(most: u16, duty: u16) -> PwmLed<Output, ()> {
        let output = Output {
            most,
            duty,
            calls: 0,
            broken: false,
        };
        PwmLed::new(Bind { output }, (), Options {})
    }

    #[test]
    fn it_passes_the_checks_of_its_classes_with_few_and_many_steps() {
        for most in [1, 2, 100, 1024, u16::MAX] {
            for duty in [0, most] {
                let new = || led(most, duty);
                let broken = |led: &mut PwmLed<Output, ()>, now| led.output.broken = now;
                let output = |led: &PwmLed<Output, ()>| led.output.duty.into();
                check::light(new, broken, output);
                check::dim(new, broken, output);
            }
        }
    }

    #[test]
    fn a_brightness_is_a_share_of_the_period() {
        let mut led = led(1000, 7);
        assert_eq!(led.brightness_steps(), 1000);
        wait(led.set_brightness(Brightness::percent(25))).unwrap();
        assert_eq!((led.output.duty, led.output.calls), (7, 0));
        wait(led.turn(true)).unwrap();
        assert_eq!((led.output.duty, led.output.calls), (249, 1));
        wait(led.turn(false)).unwrap();
        assert_eq!((led.output.duty, led.output.calls), (0, 2));
        wait(led.set_brightness(Brightness::FULL)).unwrap();
        assert_eq!((led.output.duty, led.output.calls), (0, 3));
        wait(led.turn(true)).unwrap();
        assert_eq!((led.output.duty, led.output.calls), (1000, 4));
    }
}
