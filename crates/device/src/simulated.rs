//! Pretended devices, to test a program on the computer. Each has every ability of its class. They show
//! how a program behaves, and nothing about a real part.
use crate::{
    Error, Quality, Reading, Reason, Time,
    climate::v1::{Climate, ClimateLimits, ClimateSensor},
    distance::v1::{Distance, DistanceLimits, DistanceSensor},
    humidity::v1::{Humidity, HumidityLimits, HumiditySensor},
    light::v1::{Brightness, Color, Dim, Light, LightValue, Lights, Rgb, Wanted},
    light_sensor::v1::{ContinuousLight, Illuminance, LightLimits, LightSensor},
    temperature::v1::{Temperature, TemperatureLimits, TemperatureSensor},
};

/// The prepared answers of a sensor, and its own time.
#[derive(Clone, Debug)]
struct Answers<'a, T> {
    left: &'a [Result<T, Error>],
    last: Result<T, Error>,
    error: Option<Error>,
    now: Time,
}

impl<'a, T: Copy> Answers<'a, T> {
    const fn new(answers: &'a [Result<T, Error>]) -> Self {
        Self {
            left: answers,
            last: Err(Error::NoAnswer),
            error: None,
            now: Time(0),
        }
    }

    fn only(&mut self, answer: Result<T, Error>) {
        self.left = &[];
        self.last = answer;
    }

    fn works(&self) -> Result<(), Error> {
        self.error.map_or(Ok(()), Err)
    }

    fn next(&mut self, takes_ms: u32) -> Result<(T, Time), Error> {
        self.works()?;
        self.now.0 += u64::from(takes_ms) * 1000;
        if let [next, rest @ ..] = self.left {
            self.last = *next;
            self.left = rest;
        }
        Ok((self.last?, self.now))
    }
}

impl<T: Copy> Answers<'_, (T, Quality)> {
    fn reading(&mut self, takes_ms: u32) -> Result<Reading<T>, Error> {
        let ((value, quality), at) = self.next(takes_ms)?;
        Ok(Reading::new(value, at, quality))
    }
}

/// What a pretended light sensor says to one measurement.
pub type LightAnswer = Result<(Illuminance, Quality), Error>;

const FINEST: Illuminance = Illuminance { millilux: 10 };
const MOST: Illuminance = Illuminance {
    millilux: 100_000_000,
};

/// Gives one prepared answer after the other, also errors. Each measurement takes 100 ms of its own time.
#[derive(Clone, Debug)]
pub struct SimulatedLightSensor<'a> {
    answers: Answers<'a, (Illuminance, Quality)>,
    started: bool,
}

impl<'a> SimulatedLightSensor<'a> {
    /// From 0.01 to 100,000 lx.
    pub const LIMITS: LightLimits = LightLimits::new(FINEST, MOST, 100);

    /// After these answers, the last one comes for good. With none, nobody answers.
    pub const fn new(answers: &'a [LightAnswer]) -> Self {
        Self {
            answers: Answers::new(answers),
            started: false,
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
        self.answers.only(Ok((light.clamp(finest, most), quality)));
    }

    /// Fails each call with this error, until it gets `None`. No answer is lost meanwhile.
    pub fn fail(&mut self, error: Option<Error>) {
        self.answers.error = error;
    }

    fn answer(&mut self) -> Result<Reading<Illuminance>, Error> {
        self.answers.reading(Self::LIMITS.usual_ms)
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
        self.answers.works()
    }

    async fn next_light(&mut self) -> Result<Reading<Illuminance>, Error> {
        if !self.started {
            return Err(Error::NotStarted);
        }
        self.answer()
    }

    async fn stop_light(&mut self) -> Result<(), Error> {
        self.started = false;
        self.answers.works()
    }
}

/// What a pretended climate sensor says to one measurement.
/// It gets its time from the sensor.
pub type ClimateAnswer = Result<((Temperature, Quality), (Humidity, Quality)), Error>;

/// Measures temperature and humidity, each alone or both at once. So it is also the pretended temperature
/// sensor and humidity sensor. It gives one prepared answer after the other, also errors. Each measurement
/// takes 20 ms of its own time.
#[derive(Clone, Debug)]
pub struct SimulatedClimateSensor<'a>(Answers<'a, ((Temperature, Quality), (Humidity, Quality))>);

impl<'a> SimulatedClimateSensor<'a> {
    /// From -40 to 125 degrees, and from 0 to 100 %.
    pub const LIMITS: ClimateLimits = ClimateLimits::new(
        TemperatureLimits::new(
            10,
            Temperature {
                millicelsius: -40_000,
            },
            Temperature {
                millicelsius: 125_000,
            },
            20,
        ),
        HumidityLimits::new(
            10,
            Humidity { millipercent: 0 },
            Humidity {
                millipercent: 100_000,
            },
            20,
        ),
        20,
    );

    /// After these answers, the last one comes for good. With none, nobody answers.
    pub const fn new(answers: &'a [ClimateAnswer]) -> Self {
        Self(Answers::new(answers))
    }

    /// Drops the answers that are left. From now on it measures this climate, as a real part would: with
    /// `AtMost` and `AtLeast` at the ends of its temperatures.
    pub fn feels(&mut self, temperature: Temperature, humidity: Humidity) {
        let ClimateLimits {
            temperature: t,
            humidity: h,
            ..
        } = Self::LIMITS;
        let quality = if temperature <= t.least {
            Quality::AtMost
        } else if temperature >= t.most {
            Quality::AtLeast
        } else {
            Quality::Good
        };
        self.0.only(Ok((
            (temperature.clamp(t.least, t.most), quality),
            (humidity.clamp(h.least, h.most), Quality::Good),
        )));
    }

    /// Fails each call with this error, until it gets `None`. No answer is lost meanwhile.
    pub fn fail(&mut self, error: Option<Error>) {
        self.0.error = error;
    }
}

impl ClimateSensor for SimulatedClimateSensor<'_> {
    fn climate_limits(&self) -> ClimateLimits {
        Self::LIMITS
    }

    async fn measure_climate(&mut self) -> Result<Climate, Error> {
        let (((temperature, its), (humidity, other)), at) = self.0.next(Self::LIMITS.usual_ms)?;
        Ok(Climate {
            temperature: Reading::new(temperature, at, its),
            humidity: Reading::new(humidity, at, other),
        })
    }
}

impl TemperatureSensor for SimulatedClimateSensor<'_> {
    fn temperature_limits(&self) -> TemperatureLimits {
        Self::LIMITS.temperature
    }

    async fn measure_temperature(&mut self) -> Result<Reading<Temperature>, Error> {
        Ok(self.measure_climate().await?.temperature)
    }
}

impl HumiditySensor for SimulatedClimateSensor<'_> {
    fn humidity_limits(&self) -> HumidityLimits {
        Self::LIMITS.humidity
    }

    async fn measure_humidity(&mut self) -> Result<Reading<Humidity>, Error> {
        Ok(self.measure_climate().await?.humidity)
    }
}

/// What a pretended distance sensor says to one measurement.
pub type DistanceAnswer = Result<(Distance, Quality), Error>;

/// Gives one prepared answer after the other, also errors. Each measurement takes 40 ms of its own time.
#[derive(Clone, Debug)]
pub struct SimulatedDistanceSensor<'a>(Answers<'a, (Distance, Quality)>);

impl<'a> SimulatedDistanceSensor<'a> {
    /// From 30 mm to 4 m.
    pub const LIMITS: DistanceLimits = DistanceLimits::new(
        1,
        Distance { millimeters: 30 },
        Distance { millimeters: 4000 },
        40,
    );

    /// After these answers, the last one comes for good. With none, nobody answers.
    pub const fn new(answers: &'a [DistanceAnswer]) -> Self {
        Self(Answers::new(answers))
    }

    /// Drops the answers that are left. From now on something is as far away as this, or nothing is there.
    pub fn sees(&mut self, distance: Option<Distance>) {
        let DistanceLimits { least, most, .. } = Self::LIMITS;
        self.0.only(match distance {
            None => Err(Error::NoValue(Reason::WeakSignal)),
            Some(distance) if distance < least => Err(Error::NoValue(Reason::TooClose)),
            Some(distance) if distance > most => Err(Error::NoValue(Reason::TooFar)),
            Some(distance) => Ok((distance, Quality::Good)),
        });
    }

    /// Fails each call with this error, until it gets `None`. No answer is lost meanwhile.
    pub fn fail(&mut self, error: Option<Error>) {
        self.0.error = error;
    }
}

impl DistanceSensor for SimulatedDistanceSensor<'_> {
    fn distance_limits(&self) -> DistanceLimits {
        Self::LIMITS
    }

    async fn measure_distance(&mut self) -> Result<Reading<Distance>, Error> {
        self.0.reading(Self::LIMITS.usual_ms)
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
