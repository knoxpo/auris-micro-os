//! A light on a pin, on or off. Uses no heap and no buffer. It provides `light.v1`.
#![no_std]
#![forbid(unsafe_code)]

use auris_device::{Error, light::v1::Light};
use embedded_hal::digital::OutputPin;

#[derive(Debug)]
pub struct Led<P> {
    output: P,
    active_low: bool,
    on: bool,
    /// Whether the last `set` of the program worked. `false` before the first one.
    accepted: bool,
}

impl<P: OutputPin> Led<P> {
    /// Switches it off. `active_low` if on means low.
    pub fn new(output: P, active_low: bool) -> Result<Self, P::Error> {
        let mut led = Self {
            output,
            active_low,
            on: false,
            accepted: false,
        };
        led.set(false)?;
        led.accepted = false;
        Ok(led)
    }

    pub fn set(&mut self, on: bool) -> Result<(), P::Error> {
        self.accepted = false;
        self.output.set_state((on != self.active_low).into())?;
        self.on = on;
        self.accepted = true;
        Ok(())
    }

    /// What the last [`set`](Self::set) without an error did. Nothing measures the light itself.
    pub fn is_on(&self) -> bool {
        self.on
    }
}

impl<P: OutputPin> Light for Led<P> {
    async fn turn(&mut self, on: bool) -> Result<(), Error> {
        self.set(on).map_err(Error::pin)
    }

    fn is_on(&self) -> Option<bool> {
        self.accepted.then_some(self.on)
    }
}

#[cfg(test)]
mod tests {
    use auris_device::check;
    use embedded_hal::digital::{ErrorKind, ErrorType};

    use super::*;

    /// Keeps its level. Fails on purpose if `broken`.
    #[derive(Debug)]
    struct Pin {
        high: bool,
        broken: bool,
    }
    impl ErrorType for Pin {
        type Error = ErrorKind;
    }
    impl OutputPin for Pin {
        fn set_low(&mut self) -> Result<(), ErrorKind> {
            self.set_state(false.into())
        }
        fn set_high(&mut self) -> Result<(), ErrorKind> {
            self.set_state(true.into())
        }
        fn set_state(&mut self, state: embedded_hal::digital::PinState) -> Result<(), ErrorKind> {
            if self.broken {
                return Err(ErrorKind::Other);
            }
            self.high = bool::from(state);
            Ok(())
        }
    }

    #[test]
    fn off_at_first_then_as_set() {
        for active_low in [false, true] {
            let on_at_first = Pin {
                high: !active_low,
                broken: false,
            };
            let mut led = Led::new(on_at_first, active_low).unwrap();
            assert!(!led.is_on() && led.output.high == active_low);
            for on in [true, true, false, true, false] {
                led.set(on).unwrap();
                assert!(led.is_on() == on && led.output.high == (on != active_low));
            }
        }
    }

    #[test]
    fn it_passes_the_checks_of_its_class() {
        for active_low in [false, true] {
            let new = || {
                let pin = Pin {
                    high: active_low,
                    broken: false,
                };
                Led::new(pin, active_low).unwrap()
            };
            check::light(
                new,
                |led, broken| led.output.broken = broken,
                |led| (led.output.high != active_low).into(),
            );
        }
    }

    #[test]
    fn a_pin_that_fails_is_an_error_and_changes_nothing() {
        let pin = |broken| Pin {
            high: false,
            broken,
        };
        assert_eq!(Led::new(pin(true), false).unwrap_err(), ErrorKind::Other);
        let mut led = Led::new(pin(false), false).unwrap();
        led.output.broken = true;
        assert_eq!(led.set(true), Err(ErrorKind::Other));
        assert!(!led.is_on());
    }
}
