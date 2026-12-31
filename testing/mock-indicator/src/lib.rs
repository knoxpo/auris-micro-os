//! Only for tests: a light that stands for a pump or a valve. It is no part of the `auris` package, and a
//! board file cannot name it. Nothing here makes it safe to connect a motor, a pump or a valve.
//!
//! Unlike a status light, it goes off when the program drops it. A thread that ends with
//! `ThreadCx::exit` drops nothing, so switch it off before that. It provides `light.v1`.
#![no_std]
#![forbid(unsafe_code)]

use auris_device::{Error, light::v1::Light};
use auris_gpio_led::Led;
use embedded_hal::digital::OutputPin;

#[derive(Debug)]
pub struct Indicator<P: OutputPin>(Led<P>);

impl<P: OutputPin> Indicator<P> {
    /// Switches it off. `active_low` if on means low.
    pub fn new(output: P, active_low: bool) -> Result<Self, P::Error> {
        Led::new(output, active_low).map(Self)
    }

    pub fn set(&mut self, on: bool) -> Result<(), P::Error> {
        self.0.set(on)
    }

    /// What the last [`set`](Self::set) without an error did.
    pub fn is_on(&self) -> bool {
        self.0.is_on()
    }
}

impl<P: OutputPin> Light for Indicator<P> {
    async fn turn(&mut self, on: bool) -> Result<(), Error> {
        self.0.turn(on).await
    }

    fn is_on(&self) -> Option<bool> {
        Light::is_on(&self.0)
    }
}

impl<P: OutputPin> Drop for Indicator<P> {
    fn drop(&mut self) {
        // Nobody is left to hear about an error.
        let _ = self.0.set(false);
    }
}

#[cfg(test)]
mod tests {
    use core::cell::Cell;

    use auris_device::check;
    use embedded_hal::digital::{ErrorKind, ErrorType};

    use super::*;

    /// Its level, and whether it fails.
    struct Pin<'a>(&'a Cell<bool>, &'a Cell<bool>);
    impl ErrorType for Pin<'_> {
        type Error = ErrorKind;
    }
    impl Pin<'_> {
        fn drive(&self, high: bool) -> Result<(), ErrorKind> {
            if self.1.get() {
                return Err(ErrorKind::Other);
            }
            self.0.set(high);
            Ok(())
        }
    }
    impl OutputPin for Pin<'_> {
        fn set_low(&mut self) -> Result<(), ErrorKind> {
            self.drive(false)
        }
        fn set_high(&mut self) -> Result<(), ErrorKind> {
            self.drive(true)
        }
    }

    #[test]
    fn off_at_first_and_when_dropped() {
        let works = Cell::new(false);
        for active_low in [false, true] {
            let level = Cell::new(!active_low);
            let mut pump = Indicator::new(Pin(&level, &works), active_low).unwrap();
            assert!(!pump.is_on() && level.get() == active_low);
            pump.set(true).unwrap();
            assert!(pump.is_on() && level.get() != active_low);
            drop(pump);
            assert_eq!(level.get(), active_low);
        }
    }

    #[test]
    fn it_passes_the_checks_of_its_class() {
        let (level, fails) = (Cell::new(false), Cell::new(false));
        let new = || {
            fails.set(false);
            Indicator::new(Pin(&level, &fails), false).unwrap()
        };
        check::light(new, |_, broken| fails.set(broken), |_| level.get().into());
    }
}
