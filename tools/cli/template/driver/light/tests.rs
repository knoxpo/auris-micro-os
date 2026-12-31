//! With a pretended pin, on your computer.

use auris_device::check;
use embedded_hal::digital::{ErrorKind, ErrorType};

use super::*;

/// Keeps its level, and fails if `broken`.
struct Pin {
    high: bool,
    broken: bool,
}

impl ErrorType for Pin {
    type Error = ErrorKind;
}

impl OutputPin for Pin {
    fn set_low(&mut self) -> Result<(), ErrorKind> {
        self.set(false)
    }

    fn set_high(&mut self) -> Result<(), ErrorKind> {
        self.set(true)
    }
}

impl Pin {
    fn set(&mut self, high: bool) -> Result<(), ErrorKind> {
        if self.broken {
            return Err(ErrorKind::Other);
        }
        self.high = high;
        Ok(())
    }
}

/// The rules that every light has to keep.
#[test]
fn it_passes_the_checks_of_its_kind() {
    for inverted in [false, true] {
        let output = || Pin {
            high: inverted,
            broken: false,
        };
        check::light(
            || {type}::new(Bind { output: output() }, (), Options { inverted }),
            |light, broken| light.output.broken = broken,
            |light| (light.output.high != inverted).into(),
        );
    }
}
