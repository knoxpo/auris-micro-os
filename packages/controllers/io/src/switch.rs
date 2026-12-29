use auris_actuator_core::{Drive, Error, Result};
use embedded_hal::digital::OutputPin;

/// A switched output. Timing, deadlines and fault latching belong to the SDK.
pub struct Switch<O: OutputPin> {
    output: O,
    active_low: bool,
}

impl<O: OutputPin> Switch<O> {
    pub const fn new(output: O, active_low: bool) -> Self {
        Self { output, active_low }
    }
}
impl<O: OutputPin> Drive for Switch<O> {
    fn start(&mut self) -> Result<()> {
        self.output
            .set_state((!self.active_low).into())
            .map_err(|_| Error::Io)
    }
    fn stop(&mut self) -> Result<()> {
        self.output
            .set_state(self.active_low.into())
            .map_err(|_| Error::Io)
    }
}
impl<O: OutputPin> Drop for Switch<O> {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
