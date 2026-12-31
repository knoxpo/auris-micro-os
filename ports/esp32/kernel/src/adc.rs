//! Lets threads share the ADC.

use auris_chip_esp32::{
    adc::{Adc, Attenuation, OutOfRange, channel},
    pin::{Pin, Pull},
    random::{self, AdcNoise, NoNoise},
};
use auris_kernel::{Deadline, Mutex, ThreadCx};

/// Gets the ADC at the first reading, and keeps it.
static SHARED: Mutex<Option<Adc>> = Mutex::new(None);

/// Why there is no voltage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnalogError {
    /// The noise source of the random numbers has the ADC.
    InUse,
    /// The ADC did not answer.
    NoResult,
    /// Close to 0 V, below what the ADC can tell.
    TooLow,
    /// Above about 2.2 V, where readings are no longer proportional to the voltage.
    TooHigh,
}

/// A pin that measures voltages. There is no digital input or output on it.
#[derive(Debug)]
pub struct AnalogPin(Pin);

impl AnalogPin {
    /// Changes nothing on the pin yet. In a constant, a wrong pin does not compile.
    ///
    /// # Panics
    /// If the pin is not on ADC1.
    pub const fn new(pin: Pin) -> Self {
        assert!(channel(pin.number()).is_some(), "the pin is not on ADC1");
        Self(pin)
    }

    /// Measures the voltage on the pin once, from 0.15 to about 2.2 V. Takes some 10 microseconds,
    /// after those of other threads. The pin has no pull.
    ///
    /// How exact this is has not been measured yet. If the factory has not stored how this chip
    /// measures, it can be 10 % off.
    pub fn millivolts(&mut self, cx: &ThreadCx) -> Result<u16, AnalogError> {
        let mut shared = SHARED
            .lock(cx, Deadline::NEVER)
            .expect("waits as long as it takes");
        if shared.is_none() {
            *shared = Adc::new();
        }
        let adc = shared.as_mut().ok_or(AnalogError::InUse)?;
        let input = adc.input(self.0, Pull::None).expect("checked in `new`");
        let reading = adc
            .read(&input, Attenuation::Db11)
            .map_err(|_| AnalogError::NoResult)?;
        adc.calibration()
            .millivolts(reading, Attenuation::Db11)
            .map_err(|error| match error {
                OutOfRange::Low => AnalogError::TooLow,
                OutOfRange::High => AnalogError::TooHigh,
            })
    }
}

/// Fills `bytes` with random numbers, or with zeros if it fails. If no noise source is on, it borrows the ADC
/// for as long as it takes: about 64 microseconds for each 4 bytes. A thread that reads a voltage meanwhile
/// waits, and gets its reading after that.
///
/// It fails if something else has the ADC: an [`Adc`] of the program's own, or the radio while it starts.
pub fn random(cx: &ThreadCx, bytes: &mut [u8]) -> Result<(), NoNoise> {
    // The radio is one, or somebody else has set up the ADC for this.
    if random::fill(bytes).is_ok() {
        return Ok(());
    }
    let mut shared = SHARED
        .lock(cx, Deadline::NEVER)
        .expect("waits as long as it takes");
    // It gets its power here if nobody has read a voltage yet. That can disturb pins 36 and 39 (chip fault
    // 3.11), and `Adc` drops the edges that this causes. After that, the noise source changes no power.
    if shared.is_none() {
        *shared = Adc::new();
    }
    // The next reading sets it up again.
    *shared = None;
    // SAFETY: Auris has no other driver for ADC2 and I2S0, and the runtime has set the clock.
    let noise = unsafe { AdcNoise::start() };
    let filled = random::fill(bytes);
    drop(noise);
    filled
}
