//! Pretended devices, to test a program on the computer. Each has every ability of its class. They show
//! how a program behaves, and nothing about a real part.
use crate::{
    Error, Quality, Reading, Time,
    light::v1::{Brightness, Color, Dim, Light, LightValue, Lights, Rgb, Wanted},
    light_sensor::v1::{ContinuousLight, Illuminance, LightLimits, LightSensor},
};

/// What a pretended light sensor says to one measurement.
pub type LightAnswer = Result<(Illuminance, Quality), Error>;

const FINEST: Illuminance = Illuminance { millilux: 10 };
const MOST: Illuminance = Illuminance {
    millilux: 100_000_000,
};

/// Gives one prepared answer after the other, also errors. Each measurement takes 100 ms of its own time.
#[derive(Clone, Debug)]
pub struct SimulatedLightSensor<'a> {
    answers: &'a [LightAnswer],
    last: LightAnswer,
    error: Option<Error>,
    started: bool,
    now: Time,
}

impl<'a> SimulatedLightSensor<'a> {
    /// From 0.01 to 100,000 lx.
    pub const LIMITS: LightLimits = LightLimits::new(FINEST, MOST, 100);

    /// After these answers, the last one comes for good. With none, nobody answers.
    pub const fn new(answers: &'a [LightAnswer]) -> Self {
        Self {
            answers,
            last: Err(Error::NoAnswer),
            error: None,
            started: false,
            now: Time(0),
        }
    }

    /// Drops the answers that are left. From now on it measures this much light, as a real part would:
    /// with `AtMost` in the dark and `AtLeast` above its range.
    pub fn sees(&mut self, light: Illuminance) {
        let LightLimits { finest, most, .. } = Self::LIMITS;
        let quality = if light <= finest {
            Quality::AtMost
        } else if light >= most {
            Quality::AtLeast
        } else {
            Quality::Good
        };
        self.answers = &[];
        self.last = Ok((light.clamp(finest, most), quality));
    }

    /// Fails each call with this error, until it gets `None`. No answer is lost meanwhile.
    pub fn fail(&mut self, error: Option<Error>) {
        self.error = error;
    }

    fn works(&self) -> Result<(), Error> {
        self.error.map_or(Ok(()), Err)
    }

    fn answer(&mut self) -> Result<Reading<Illuminance>, Error> {
        self.works()?;
        self.now.0 += u64::from(Self::LIMITS.usual_ms) * 1000;
        if let [next, rest @ ..] = self.answers {
            self.last = *next;
            self.answers = rest;
        }
        let (value, quality) = self.last?;
        Ok(Reading::new(value, self.now, quality))
    }
}

impl LightSensor for SimulatedLightSensor<'_> {
    fn light_limits(&self) -> LightLimits {
        Self::LIMITS
    }

    async fn measure_light(&mut self) -> Result<Reading<Illuminance>, Error> {
        self.started = false;
        self.answer()
    }
}

impl ContinuousLight for SimulatedLightSensor<'_> {
    async fn start_light(&mut self) -> Result<(), Error> {
        self.started = true;
        self.works()
    }

    async fn next_light(&mut self) -> Result<Reading<Illuminance>, Error> {
        if !self.started {
            return Err(Error::NotStarted);
        }
        self.answer()
    }

    async fn stop_light(&mut self) -> Result<(), Error> {
        self.started = false;
        self.works()
    }
}

/// Keeps what it was told. It is dark at first.
#[derive(Clone, Debug)]
pub struct SimulatedLight {
    wanted: Wanted,
    shows: Rgb,
    error: Option<Error>,
}

impl SimulatedLight {
    pub const fn new() -> Self {
        Self {
            wanted: Wanted::NEW,
            shows: Rgb::BLACK,
            error: None,
        }
    }

    /// Fails with this error, until it gets `None`. Meanwhile the light stays as it is. What comes before
    /// the first `turn` does not reach a light, so that never fails.
    pub fn fail(&mut self, error: Option<Error>) {
        self.error = error;
    }

    /// What comes out of it: its colour with its brightness, and black if it is off.
    pub const fn shows(&self) -> Rgb {
        self.shows
    }

    fn show(&mut self) -> Result<(), Error> {
        let Some(on) = self.wanted.send() else {
            return Ok(());
        };
        if let Some(error) = self.error {
            return Err(error);
        }
        self.shows = if on {
            LightValue::new(self.wanted.color, self.wanted.brightness)
        } else {
            Rgb::BLACK
        };
        self.wanted.accepted();
        Ok(())
    }
}

impl Default for SimulatedLight {
    fn default() -> Self {
        Self::new()
    }
}

impl Light for SimulatedLight {
    async fn turn(&mut self, on: bool) -> Result<(), Error> {
        self.wanted.turn(on);
        self.show()
    }

    fn is_on(&self) -> Option<bool> {
        self.wanted.is_on()
    }
}

impl Dim for SimulatedLight {
    async fn set_brightness(&mut self, to: Brightness) -> Result<(), Error> {
        self.wanted.brightness = to;
        self.show()
    }

    fn brightness_steps(&self) -> u16 {
        u8::MAX.into()
    }
}

impl Color for SimulatedLight {
    async fn set_color(&mut self, to: Rgb) -> Result<(), Error> {
        self.wanted.color = to;
        self.show()
    }
}

/// A strip of `N` lights with the value `Rgb`, or a bank with `Brightness`. All are off at first.
#[derive(Clone, Debug)]
pub struct SimulatedLights<V, const N: usize> {
    wanted: [V; N],
    shows: [V; N],
    error: Option<Error>,
}

impl<V: LightValue, const N: usize> SimulatedLights<V, N> {
    pub const fn new() -> Self {
        Self {
            wanted: [V::OFF; N],
            shows: [V::OFF; N],
            error: None,
        }
    }

    /// Fails each call with this error, until it gets `None`. Meanwhile the lights stay as they are.
    pub fn fail(&mut self, error: Option<Error>) {
        self.error = error;
    }

    /// What comes out of each.
    pub const fn shows(&self) -> &[V; N] {
        &self.shows
    }

    fn show(&mut self) -> Result<(), Error> {
        if let Some(error) = self.error {
            return Err(error);
        }
        self.shows = self.wanted;
        Ok(())
    }
}

impl<V: LightValue, const N: usize> Default for SimulatedLights<V, N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<V: LightValue, const N: usize> Lights for SimulatedLights<V, N> {
    type Value = V;

    fn count(&self) -> usize {
        N
    }

    fn steps(&self) -> u16 {
        u8::MAX.into()
    }

    async fn write(&mut self, first: usize, values: &[V]) -> Result<(), Error> {
        let end = first.checked_add(values.len()).ok_or(Error::Unsupported)?;
        let lights = self.wanted.get_mut(first..end).ok_or(Error::Unsupported)?;
        lights.copy_from_slice(values);
        self.show()
    }

    async fn fill(&mut self, value: V) -> Result<(), Error> {
        self.wanted = [value; N];
        self.show()
    }
}
