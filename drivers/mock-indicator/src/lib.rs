//! A light that stands for a pump or a valve on a test bench. It is only for a light: nothing here
//! makes it safe to connect a motor, a pump or a valve. Uses no heap and no buffer.
//!
//! Unlike a status light, it goes off when the program drops it. A thread that ends with
//! `ThreadCx::exit` drops nothing, so switch it off before that.
#![no_std]
#![forbid(unsafe_code)]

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

impl<P: OutputPin> Drop for Indicator<P> {
    fn drop(&mut self) {
        // Nobody is left to hear about an error.
        let _ = self.0.set(false);
    }
}

#[cfg(test)]
mod tests {
    use core::{cell::Cell, convert::Infallible};

    use embedded_hal::digital::ErrorType;

    use super::*;

    struct Pin<'a>(&'a Cell<bool>);
    impl ErrorType for Pin<'_> {
        type Error = Infallible;
    }
    impl OutputPin for Pin<'_> {
        fn set_low(&mut self) -> Result<(), Infallible> {
            self.0.set(false);
            Ok(())
        }
        fn set_high(&mut self) -> Result<(), Infallible> {
            self.0.set(true);
            Ok(())
        }
    }

    #[test]
    fn off_at_first_and_when_dropped() {
        for active_low in [false, true] {
            let level = Cell::new(!active_low);
            let Ok(mut pump) = Indicator::new(Pin(&level), active_low);
            assert!(!pump.is_on() && level.get() == active_low);
            let Ok(()) = pump.set(true);
            assert!(pump.is_on() && level.get() != active_low);
            drop(pump);
            assert_eq!(level.get(), active_low);
        }
    }
}
