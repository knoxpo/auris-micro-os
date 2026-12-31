//! With a pretended output, on your computer.

use auris_device::check;
use embedded_hal::pwm::{ErrorKind, ErrorType};

use super::*;

/// Keeps its duty, and fails if `broken`.
struct Output {
    most: u16,
    duty: u16,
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
        Ok(())
    }
}

type Driver = {type}<Output, ()>;

/// The rules that every light with a brightness has to keep, with few and with many steps.
#[test]
fn it_passes_the_checks_of_its_kinds() {
    for most in [1, 2, 100, u16::MAX] {
        let new = || {
            let output = Output {
                most,
                duty: 0,
                broken: false,
            };
            Driver::new(Bind { output }, (), Options {})
        };
        let broken = |light: &mut Driver, now| light.output.broken = now;
        let output = |light: &Driver| light.output.duty.into();
        check::light(new, broken, output);
        check::dim(new, broken, output);
    }
}
