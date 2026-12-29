use auris_actuator_core::{Drive, Error, Result, Reversible, Stepper, capabilities};
use embedded_hal::digital::{InputPin, OutputPin};

/// STEP, DIR and optional active-low enable. The scheduler owns pulse timing.
/// HIGH_FAULT selects the fault polarity. MODE gives the largest pin-selected
/// subdivision (0 for devices without three binary select pins).
pub struct StepDir<O: OutputPin, I: InputPin, const HIGH_FAULT: bool, const MODE: u8> {
    step: O,
    direction: O,
    enable: Option<O>,
    fault: Option<I>,
    mode_pins: Option<[O; 3]>,
    reverse: bool,
    high: bool,
    running: bool,
}

impl<O: OutputPin, I: InputPin, const HIGH_FAULT: bool, const MODE: u8>
    StepDir<O, I, HIGH_FAULT, MODE>
{
    /// Pins must start with STEP and DIR low, and enable high.
    pub const fn new(step: O, direction: O, enable: Option<O>, fault: Option<I>) -> Self {
        Self {
            step,
            direction,
            enable,
            fault,
            mode_pins: None,
            reverse: false,
            high: false,
            running: false,
        }
    }
}

macro_rules! mode_pins {
    ($max:literal, $sixteenth:literal) => {
        impl<O: OutputPin, I: InputPin> StepDir<O, I, false, $max> {
            /// Pins in MS1, MS2, MS3 order (MODE0, MODE1, MODE2 for DRV8825).
            pub fn with_mode_pins(mut self, pins: [O; 3]) -> Self {
                self.mode_pins = Some(pins);
                self
            }
            /// Change pin selection only while stopped. Recalibrate any absolute
            /// or volumetric units as these are expressed in STEP edges.
            pub fn set_microsteps(&mut self, subdivision: u8) -> Result<()> {
                if self.running {
                    return Err(Error::Busy);
                }
                let bits: u8 = match subdivision {
                    1 => 0,
                    2 => 1,
                    4 => 2,
                    8 => 3,
                    16 => $sixteenth,
                    32 if $max == 32 => 5,
                    _ => return Err(Error::InvalidValue),
                };
                let pins = self.mode_pins.as_mut().ok_or(Error::Unsupported)?;
                for (index, pin) in pins.iter_mut().enumerate() {
                    pin.set_state((bits & (1 << index) != 0).into())
                        .map_err(|_| Error::Io)?;
                }
                Ok(())
            }
        }
    };
}

mode_pins!(16, 7);
mode_pins!(32, 4);

impl<O: OutputPin, I: InputPin, const H: bool, const M: u8> Drive for StepDir<O, I, H, M> {
    capabilities!(Stepper, Reversible);

    fn check_fault(&mut self) -> Result<()> {
        super::check(&mut self.fault, H)
    }
    fn start(&mut self) -> Result<()> {
        self.check_fault()?;
        if self.running {
            return Ok(());
        }
        self.step.set_low().map_err(|_| Error::Io)?;
        self.direction
            .set_state(self.reverse.into())
            .map_err(|_| Error::Io)?;
        if let Some(enable) = &mut self.enable {
            enable.set_low().map_err(|_| Error::Io)?;
        }
        self.running = true;
        Ok(())
    }
    fn stop(&mut self) -> Result<()> {
        self.running = false;
        self.high = false;
        let disabled = match self.enable.as_mut() {
            Some(enable) => enable.set_high().map_err(|_| Error::Io),
            None => Ok(()),
        };
        disabled.and(self.step.set_low().map_err(|_| Error::Io))
    }
}

impl<O: OutputPin, I: InputPin, const H: bool, const M: u8> Reversible for StepDir<O, I, H, M> {
    fn reverse(&mut self) -> Result<()> {
        if self.high {
            return Err(Error::Busy);
        }
        self.direction
            .set_state((!self.reverse).into())
            .map_err(|_| Error::Io)?;
        self.reverse = !self.reverse;
        Ok(())
    }
}

impl<O: OutputPin, I: InputPin, const H: bool, const M: u8> Stepper for StepDir<O, I, H, M> {
    fn pulse(&mut self, high: bool) -> Result<()> {
        if !self.running {
            return Err(Error::NotRunning);
        }
        if high {
            self.check_fault()?;
        }
        self.step.set_state(high.into()).map_err(|_| Error::Io)?;
        self.high = high;
        Ok(())
    }
}
impl<O: OutputPin, I: InputPin, const H: bool, const M: u8> Drop for StepDir<O, I, H, M> {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
impl<O: OutputPin, I: InputPin, const H: bool, const M: u8> auris_actuator_core::Variable
    for StepDir<O, I, H, M>
{
}
