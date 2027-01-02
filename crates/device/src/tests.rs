extern crate std;

use core::{cell::Cell, convert::Infallible, future::poll_fn};
use std::{format, panic, string::String, vec, vec::Vec};

use embedded_hal::i2c::{ErrorKind, NoAcknowledgeSource, Operation};

use super::{
    climate::v1::{Climate, ClimateLimits, ClimateSensor},
    distance::v1::{Distance, DistanceLimits, DistanceSensor},
    humidity::v1::{Humidity, HumidityLimits, HumiditySensor},
    light::v1::{AsOne, Brightness, Color, Dim, Light, LightValue, Lights, Rgb, Wanted},
    light_sensor::v1::{ContinuousLight, Illuminance, LightLimits, LightSensor},
    simulated::{
        SimulatedClimateSensor, SimulatedDistanceSensor, SimulatedLight, SimulatedLightSensor,
        SimulatedLights,
    },
    temperature::v1::{Temperature, TemperatureLimits, TemperatureSensor},
    *,
};

const fn lux(lux: u32) -> Illuminance {
    Illuminance {
        millilux: lux * 1000,
    }
}

/// What a check says about a device that breaks a rule. Empty if it finds nothing.
fn complaint(check: impl FnOnce()) -> String {
    let Err(message) = panic::catch_unwind(panic::AssertUnwindSafe(check)) else {
        return String::new();
    };
    match message.downcast::<String>() {
        Ok(text) => *text,
        Err(message) => (*message.downcast::<&str>().unwrap()).into(),
    }
}

#[track_caller]
fn finds(check: impl FnOnce(), expected: &str) {
    let found = complaint(check);
    assert!(found.contains(expected), "{expected:?} is not in {found:?}");
}

/// Waits once for something that is neither a bus nor a clock.
async fn something_else() {
    let mut asked = false;
    poll_fn(|_| {
        if core::mem::replace(&mut asked, true) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
}

// Single lights.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LampFault {
    None,
    KnownAtStart,
    OldStateAfterError,
    HidesErrors,
    StaysBroken,
    StaysDark,
    HalfAtStart,
    SmallestIsDark,
    ZeroIsLit,
    OnlyFull,
    BrightnessTurnsItOn,
    DarkIsOff,
    SendsBeforeTurn,
    ForgetsWhatFailed,
    BlueAtStart,
    RedAndGreenSwapped,
    WaitsForSomethingElse,
}

struct Lamp {
    fault: LampFault,
    wanted: Wanted,
    parts: [u32; 3],
    broken: bool,
    failed: bool,
    turned: bool,
}

impl Lamp {
    fn new(fault: LampFault) -> Self {
        let mut wanted = Wanted::NEW;
        match fault {
            LampFault::KnownAtStart => {
                wanted.turn(false);
                wanted.accepted();
            }
            LampFault::HalfAtStart => wanted.brightness = Brightness::percent(50),
            LampFault::BlueAtStart => wanted.color = Rgb::new(0, 0, 255),
            LampFault::SendsBeforeTurn => wanted.turn(true),
            _ => {}
        }
        Self {
            fault,
            wanted,
            parts: [0; 3],
            broken: false,
            failed: false,
            turned: false,
        }
    }

    async fn show(&mut self, before: Wanted) -> Result<(), Error> {
        use LampFault::*;
        if self.fault == WaitsForSomethingElse {
            something_else().await;
        }
        let is_on = self.wanted.is_on();
        let Some(mut on) = self.wanted.send() else {
            return Ok(());
        };
        if self.broken || (self.fault == StaysBroken && self.failed) {
            self.failed = true;
            match self.fault {
                HidesErrors => return Ok(()),
                OldStateAfterError if is_on.is_some() => self.wanted.accepted(),
                ForgetsWhatFailed => {
                    self.wanted = before;
                    self.wanted.send();
                }
                _ => {}
            }
            return Err(Error::NoAnswer);
        }
        on &= self.fault != StaysDark;
        let mut level = self.wanted.brightness;
        match self.fault {
            SmallestIsDark if level < Brightness(256) => level = Brightness(0),
            ZeroIsLit if on => level = level.max(Brightness(1)),
            _ => {}
        }
        if self.fault == OnlyFull && level > Brightness(0) {
            level = Brightness::FULL;
        }
        let Rgb { red, green, blue } = self.wanted.color;
        self.parts = [red, green, blue].map(|part| match on {
            true => level.of_color(part).0.into(),
            false => 0,
        });
        if self.fault == RedAndGreenSwapped {
            self.parts.swap(0, 1);
        }
        self.wanted.accepted();
        Ok(())
    }
}

impl Light for Lamp {
    async fn turn(&mut self, on: bool) -> Result<(), Error> {
        let before = self.wanted;
        self.wanted.turn(on);
        self.turned = true;
        self.show(before).await
    }

    fn is_on(&self) -> Option<bool> {
        if self.fault == LampFault::SendsBeforeTurn && !self.turned {
            return None;
        }
        let dark = self.fault == LampFault::DarkIsOff && self.parts == [0; 3];
        self.wanted.is_on().map(|on| on && !dark)
    }
}

impl Dim for Lamp {
    async fn set_brightness(&mut self, to: Brightness) -> Result<(), Error> {
        let before = self.wanted;
        self.wanted.brightness = to;
        if self.fault == LampFault::BrightnessTurnsItOn {
            self.wanted.turn(true);
        }
        self.show(before).await
    }

    fn brightness_steps(&self) -> u16 {
        u16::MAX
    }
}

impl Color for Lamp {
    async fn set_color(&mut self, to: Rgb) -> Result<(), Error> {
        let before = self.wanted;
        self.wanted.color = to;
        self.show(before).await
    }
}

fn check_light(fault: LampFault) {
    let output = |lamp: &Lamp| lamp.parts.iter().sum();
    check::light(
        || Lamp::new(fault),
        |lamp, broken| lamp.broken = broken,
        output,
    );
}

fn check_dim(fault: LampFault) {
    let output = |lamp: &Lamp| lamp.parts.iter().sum();
    check::dim(
        || Lamp::new(fault),
        |lamp, broken| lamp.broken = broken,
        output,
    );
}

fn check_color(fault: LampFault) {
    let broken = |lamp: &mut Lamp, broken| lamp.broken = broken;
    check::color(|| Lamp::new(fault), broken, |lamp| lamp.parts);
}

#[test]
fn the_checks_for_lights_accept_a_right_one_and_find_each_fault() {
    use LampFault::*;
    check_light(None);
    check_dim(None);
    check_color(None);
    for (check, fault, expected) in [
        (
            check_light as fn(_),
            KnownAtStart,
            "nothing is known before",
        ),
        (
            check_light,
            OldStateAfterError,
            "nothing is known after an error",
        ),
        (check_light, HidesErrors, "turn has to be an error"),
        (check_light, StaysBroken, "turn after an error has to work"),
        (check_light, StaysDark, "what comes out after turn(true)"),
        (
            check_light,
            WaitsForSomethingElse,
            "something else than its bus",
        ),
        (check_dim, HalfAtStart, "it is full at the start"),
        (check_dim, SmallestIsDark, "above 0 it never becomes dark"),
        (check_dim, ZeroIsLit, "a brightness of 0 is dark"),
        (check_dim, OnlyFull, "steps, and shows only one"),
        (
            check_dim,
            BrightnessTurnsItOn,
            "set_brightness turned it on",
        ),
        (check_dim, DarkIsOff, "it is on with a brightness of 0"),
        (
            check_dim,
            SendsBeforeTurn,
            "set_brightness sent something first",
        ),
        (check_dim, ForgetsWhatFailed, "turn repairs the brightness"),
        (
            check_dim,
            OldStateAfterError,
            "nothing is known after an error",
        ),
        (check_color, BlueAtStart, "it is white at the start"),
        (
            check_color,
            RedAndGreenSwapped,
            "what comes out for Rgb { red: 255",
        ),
        (
            check_color,
            SendsBeforeTurn,
            "set_color sent something first",
        ),
        (check_color, ForgetsWhatFailed, "turn repairs the colour"),
    ] {
        finds(|| check(fault), expected);
    }
}

// Rows of lights.

#[derive(Clone, Copy, PartialEq, Eq)]
enum RowFault {
    None,
    PutsOthersOut,
    SendsOnlyTheChange,
    TakesAnyPlace,
    StartsAtOne,
}

/// The part stays outside, so that a driver of it can be inside something else.
struct Bank<'a> {
    fault: RowFault,
    wanted: [Brightness; 3],
    shows: &'a Cell<[Brightness; 3]>,
    broken: &'a Cell<bool>,
    slow: bool,
}

impl<'a> Bank<'a> {
    fn new(shows: &'a Cell<[Brightness; 3]>, broken: &'a Cell<bool>) -> Self {
        shows.set([Brightness(0); 3]);
        broken.set(false);
        Self {
            fault: RowFault::None,
            wanted: [Brightness(0); 3],
            shows,
            broken,
            slow: false,
        }
    }
}

impl Lights for Bank<'_> {
    type Value = Brightness;

    fn count(&self) -> usize {
        3
    }

    fn steps(&self) -> u16 {
        4095
    }

    async fn write(&mut self, first: usize, values: &[Brightness]) -> Result<(), Error> {
        let first = first.saturating_add((self.fault == RowFault::StartsAtOne).into());
        if self.fault == RowFault::PutsOthersOut {
            self.wanted = [Brightness(0); 3];
        }
        let end = first.saturating_add(values.len());
        match self.wanted.get_mut(first..end) {
            Some(lights) => lights.copy_from_slice(values),
            Option::None if self.fault == RowFault::TakesAnyPlace => {}
            Option::None => return Err(Error::Unsupported),
        }
        if self.slow {
            something_else().await;
        }
        if self.broken.get() {
            return Err(Error::Bus);
        }
        let mut shows = self.wanted;
        if self.fault == RowFault::SendsOnlyTheChange {
            shows = self.shows.get();
            shows[first..end].copy_from_slice(values);
        }
        self.shows.set(shows);
        Ok(())
    }

    async fn fill(&mut self, value: Brightness) -> Result<(), Error> {
        self.write(0, &[value; 3]).await
    }
}

#[test]
fn the_check_for_rows_accepts_a_right_one_and_finds_each_fault() {
    let (shows, broken) = (Cell::new([Brightness(0); 3]), Cell::new(false));
    let run = |fault| {
        check::lights(
            || Bank {
                fault,
                ..Bank::new(&shows, &broken)
            },
            |_, now| broken.set(now),
            |_, n| shows.get()[n].0.into(),
        );
    };
    run(RowFault::None);
    for (fault, expected) in [
        (RowFault::PutsOthersOut, "light 0"),
        (RowFault::SendsOnlyTheChange, "light 0"),
        (RowFault::TakesAnyPlace, "a write from 3 on"),
        (RowFault::StartsAtOne, "light 0"),
    ] {
        finds(|| run(fault), expected);
    }
}

#[test]
fn a_bank_as_one_light_passes_the_checks_of_a_light() {
    let (shows, broken) = (Cell::new([Brightness(0); 3]), Cell::new(false));
    let new = || AsOne::new(Bank::new(&shows, &broken));
    let output = |_: &_| shows.get().iter().map(|light| u32::from(light.0)).sum();
    check::light(new, |_, now| broken.set(now), output);
    check::dim(new, |_, now| broken.set(now), output);
    let mut lamp = new();
    assert_eq!(lamp.brightness_steps(), 4095);
    wait(lamp.set_brightness(Brightness(7))).unwrap();
    wait(lamp.turn(true)).unwrap();
    assert_eq!(shows.get(), [Brightness(7); 3]);
}

#[test]
fn a_strip_as_one_light_has_a_colour() {
    /// A strip whose lights a test can see while a driver has it.
    struct Strip<'a>(SimulatedLights<Rgb, 2>, &'a Cell<[Rgb; 2]>, &'a Cell<bool>);
    impl Lights for Strip<'_> {
        type Value = Rgb;
        fn count(&self) -> usize {
            self.0.count()
        }
        fn steps(&self) -> u16 {
            self.0.steps()
        }
        async fn write(&mut self, first: usize, values: &[Rgb]) -> Result<(), Error> {
            self.0.fail(self.2.get().then_some(Error::NoAnswer));
            self.0.write(first, values).await?;
            self.1.set(*self.0.shows());
            Ok(())
        }
        async fn fill(&mut self, value: Rgb) -> Result<(), Error> {
            self.write(0, &[value; 2]).await
        }
    }
    let (shows, broken) = (Cell::new([Rgb::BLACK; 2]), Cell::new(false));
    let new = || {
        shows.set([Rgb::BLACK; 2]);
        broken.set(false);
        AsOne::new(Strip(SimulatedLights::new(), &shows, &broken))
    };
    let parts = |_: &_| {
        let [one, two] = shows.get();
        assert_eq!(one, two);
        [one.red, one.green, one.blue].map(u32::from)
    };
    check::color(new, |_, now| broken.set(now), parts);
    let sum = |lamp: &_| parts(lamp).iter().sum();
    check::light(new, |_, now| broken.set(now), sum);
    check::dim(new, |_, now| broken.set(now), sum);
}

/// A task can drop a call, for example after a time limit.
#[test]
fn a_call_that_was_dropped_halfway_leaves_nothing_known_and_the_next_one_repairs_it() {
    let (shows, broken) = (Cell::new([Brightness(0); 3]), Cell::new(false));
    let mut bank = Bank::new(&shows, &broken);
    bank.slow = true;
    let mut lamp = AsOne::new(bank);
    wait(lamp.set_brightness(Brightness(9))).unwrap();
    {
        let mut call = pin!(lamp.turn(true));
        let mut cx = Context::from_waker(Waker::noop());
        assert_eq!(call.as_mut().poll(&mut cx), Poll::Pending);
    }
    assert_eq!((lamp.is_on(), shows.get()), (None, [Brightness(0); 3]));
    let mut call = pin!(lamp.set_brightness(Brightness(8)));
    let mut cx = Context::from_waker(Waker::noop());
    assert_eq!(call.as_mut().poll(&mut cx), Poll::Pending);
    assert_eq!(call.as_mut().poll(&mut cx), Poll::Ready(Ok(())));
    assert_eq!(shows.get(), [Brightness(8); 3]);
}

// Light sensors.

#[derive(Clone, Copy, PartialEq, Eq)]
enum SensorFault {
    None,
    OldValue,
    ZeroInTheDark,
    GoodInTheDark,
    GoodAboveItsRange,
    ErrorAsZero,
    SameTime,
    StartsByItself,
    MeasureDoesNotEndIt,
    StopDoesNotEndIt,
    FailedStopDoesNotEndIt,
    GivesUpAfterAnError,
    WaitsForSomethingElse,
}

struct Eye {
    fault: SensorFault,
    part: SimulatedLightSensor<'static>,
    old: Option<Reading<Illuminance>>,
    started: bool,
    broken: bool,
}

impl Eye {
    fn new(fault: SensorFault) -> Self {
        Self {
            fault,
            part: SimulatedLightSensor::new(&[]),
            old: None,
            started: false,
            broken: false,
        }
    }

    async fn measure(&mut self) -> Result<Reading<Illuminance>, Error> {
        use SensorFault::*;
        if self.fault == WaitsForSomethingElse {
            something_else().await;
        }
        let new = wait(self.part.measure_light());
        if new.is_err() && self.fault == ErrorAsZero {
            return Ok(Reading::new(lux(0), Time(0), Quality::Good));
        }
        let new = new?;
        let mut found = new;
        match self.fault {
            OldValue => {
                found.value = self.old.unwrap_or(new).value;
                self.old = Some(new);
            }
            ZeroInTheDark if new.quality == Quality::AtMost => found.value = lux(0),
            GoodInTheDark if new.quality == Quality::AtMost => found.quality = Quality::Good,
            GoodAboveItsRange if new.quality == Quality::AtLeast => found.quality = Quality::Good,
            SameTime => found.at = Time(1),
            _ => {}
        }
        Ok(found)
    }
}

impl LightSensor for Eye {
    fn light_limits(&self) -> LightLimits {
        self.part.light_limits()
    }

    async fn measure_light(&mut self) -> Result<Reading<Illuminance>, Error> {
        self.started &= self.fault == SensorFault::MeasureDoesNotEndIt;
        self.measure().await
    }
}

impl ContinuousLight for Eye {
    async fn start_light(&mut self) -> Result<(), Error> {
        self.started = true;
        if self.broken {
            Err(Error::NoAnswer)
        } else {
            Ok(())
        }
    }

    async fn next_light(&mut self) -> Result<Reading<Illuminance>, Error> {
        if !self.started && self.fault != SensorFault::StartsByItself {
            return Err(Error::NotStarted);
        }
        let found = self.measure().await;
        if found.is_err() && self.fault == SensorFault::GivesUpAfterAnError {
            self.started = false;
        }
        found
    }

    async fn stop_light(&mut self) -> Result<(), Error> {
        self.started = self.fault == SensorFault::StopDoesNotEndIt
            || (self.broken && self.fault == SensorFault::FailedStopDoesNotEndIt);
        if self.broken {
            Err(Error::NoAnswer)
        } else {
            Ok(())
        }
    }
}

fn eye_broken(eye: &mut Eye, broken: bool) {
    eye.broken = broken;
    eye.part.fail(broken.then_some(Error::NoAnswer));
}

fn check_sensor(fault: SensorFault) {
    let light = |eye: &mut Eye, light| eye.part.sees(light);
    check::light_sensor(|| Eye::new(fault), eye_broken, light);
}

fn check_continuous(fault: SensorFault) {
    let light = |eye: &mut Eye, light| eye.part.sees(light);
    check::continuous_light(|| Eye::new(fault), eye_broken, light);
}

#[test]
fn the_checks_for_light_sensors_accept_a_right_one_and_find_each_fault() {
    use SensorFault::*;
    check_sensor(None);
    check_continuous(None);
    for (check, fault, expected) in [
        (check_sensor as fn(_), OldValue, "the value is wrong or old"),
        (check_sensor, ZeroInTheDark, "darkness is never 0 lx"),
        (check_sensor, GoodInTheDark, "in the dark"),
        (check_sensor, GoodAboveItsRange, "above the range"),
        (
            check_sensor,
            ErrorAsZero,
            "measure_light has to be an error",
        ),
        (check_sensor, SameTime, "each value has a later time"),
        (
            check_sensor,
            WaitsForSomethingElse,
            "something else than its bus",
        ),
        (check_continuous, SameTime, "each value has a later time"),
        (
            check_continuous,
            ErrorAsZero,
            "next_light has to be an error",
        ),
        (check_continuous, StartsByItself, "before start_light"),
        (check_continuous, MeasureDoesNotEndIt, "after measure_light"),
        (check_continuous, StopDoesNotEndIt, "after stop_light"),
        (
            check_continuous,
            FailedStopDoesNotEndIt,
            "after a stop_light that failed",
        ),
        (
            check_continuous,
            GivesUpAfterAnError,
            "next_light has to say what is wrong",
        ),
    ] {
        finds(|| check(fault), expected);
    }
}

// Sensors that measure once.

#[derive(Clone, Copy, PartialEq)]
enum Fault {
    None,
    OldValue,
    OldAfterAnError,
    NoMinus,
    OldHumidity,
    NoEnds,
    HumidityWithEnds,
    ErrorAsValue,
    SameTime,
    NothingAsNumber,
    TwoMoments,
    LimitsTurned,
    WaitsForSomethingElse,
}

/// Measures with the pretended part `P`, and makes one mistake. `T` is what one measurement gives.
struct Probe<P, T> {
    fault: Fault,
    part: P,
    old: Option<T>,
    failed: bool,
}

impl<P, T: Copy> Probe<P, T> {
    const fn new(fault: Fault, part: P) -> Self {
        Self {
            fault,
            part,
            old: None,
            failed: false,
        }
    }

    /// What is the same for both kinds.
    async fn measure(
        &mut self,
        measure: impl FnOnce(&mut P) -> Result<T, Error>,
    ) -> Result<T, Error> {
        if self.fault == Fault::WaitsForSomethingElse {
            something_else().await;
        }
        let new = measure(&mut self.part);
        let failed = core::mem::replace(&mut self.failed, matches!(new, Err(Error::NoAnswer)));
        if let (Fault::ErrorAsValue, Err(Error::NoAnswer), Some(old)) = (self.fault, &new, self.old)
        {
            return Ok(old);
        }
        let new = new?;
        let old = self.old.replace(new).unwrap_or(new);
        let is_old = match self.fault {
            Fault::OldValue => true,
            Fault::OldAfterAnError => failed,
            _ => false,
        };
        Ok(if is_old { old } else { new })
    }
}

type Weather = Probe<SimulatedClimateSensor<'static>, Climate>;

impl ClimateSensor for Weather {
    fn climate_limits(&self) -> ClimateLimits {
        let mut limits = self.part.climate_limits();
        if self.fault == Fault::LimitsTurned {
            let (t, h) = (&mut limits.temperature, &mut limits.humidity);
            (t.least, t.most) = (t.most, t.least);
            (h.least, h.most) = (h.most, h.least);
        }
        limits
    }

    async fn measure_climate(&mut self) -> Result<Climate, Error> {
        let old = self.old;
        let measure = |part: &mut SimulatedClimateSensor| wait(part.measure_climate());
        let mut found = self.measure(measure).await?;
        let Climate {
            temperature: t,
            humidity: h,
        } = &mut found;
        match self.fault {
            Fault::NoMinus => t.value.millicelsius = t.value.millicelsius.abs(),
            Fault::OldHumidity => h.value = old.map_or(h.value, |old| old.humidity.value),
            Fault::NoEnds => t.quality = Quality::Good,
            Fault::HumidityWithEnds if h.value.millipercent == 0 => h.quality = Quality::AtMost,
            Fault::SameTime => (t.at, h.at) = (Time(1), Time(1)),
            Fault::TwoMoments => h.at.0 += 1,
            _ => {}
        }
        Ok(found)
    }
}

impl TemperatureSensor for Weather {
    fn temperature_limits(&self) -> TemperatureLimits {
        self.climate_limits().temperature
    }

    async fn measure_temperature(&mut self) -> Result<Reading<Temperature>, Error> {
        Ok(self.measure_climate().await?.temperature)
    }
}

impl HumiditySensor for Weather {
    fn humidity_limits(&self) -> HumidityLimits {
        self.climate_limits().humidity
    }

    async fn measure_humidity(&mut self) -> Result<Reading<Humidity>, Error> {
        Ok(self.measure_climate().await?.humidity)
    }
}

type Ruler = Probe<SimulatedDistanceSensor<'static>, Reading<Distance>>;

impl DistanceSensor for Ruler {
    fn distance_limits(&self) -> DistanceLimits {
        let mut limits = self.part.distance_limits();
        if self.fault == Fault::LimitsTurned {
            (limits.least, limits.most) = (limits.most, limits.least);
        }
        limits
    }

    async fn measure_distance(&mut self) -> Result<Reading<Distance>, Error> {
        let measure = |part: &mut SimulatedDistanceSensor| wait(part.measure_distance());
        let mut found = self.measure(measure).await;
        if self.fault == Fault::NothingAsNumber && matches!(found, Err(Error::NoValue(_))) {
            found = Ok(Reading::new(
                Distance { millimeters: 0 },
                Time(1),
                Quality::Good,
            ));
        }
        let mut found = found?;
        if self.fault == Fault::SameTime {
            found.at = Time(1);
        }
        Ok(found)
    }
}

const WARM: Temperature = Temperature {
    millicelsius: 21_000,
};
const HUMID: Humidity = Humidity {
    millipercent: 40_000,
};

fn weather(fault: Fault) -> Weather {
    Probe::new(fault, SimulatedClimateSensor::new(&[]))
}

fn weather_broken(weather: &mut Weather, broken: bool) {
    weather.part.fail(broken.then_some(Error::NoAnswer));
}

fn check_temperature(fault: Fault) {
    let warm = |weather: &mut Weather, warm| weather.part.feels(warm, HUMID);
    check::temperature_sensor(|| weather(fault), weather_broken, warm);
}

fn check_humidity(fault: Fault) {
    let humid = |weather: &mut Weather, humid| weather.part.feels(WARM, humid);
    check::humidity_sensor(|| weather(fault), weather_broken, humid);
}

fn check_climate(fault: Fault) {
    let climate = |weather: &mut Weather, warm, humid| weather.part.feels(warm, humid);
    check::climate_sensor(|| weather(fault), weather_broken, climate);
}

fn check_distance(fault: Fault) {
    let new = || Ruler::new(fault, SimulatedDistanceSensor::new(&[]));
    let broken = |ruler: &mut Ruler, now: bool| ruler.part.fail(now.then_some(Error::NoAnswer));
    check::distance_sensor(new, broken, |ruler, distance| ruler.part.sees(distance));
}

#[test]
fn the_checks_for_other_sensors_accept_a_right_one_and_find_each_fault() {
    use Fault::*;
    let old = "the value is wrong or old";
    let all = [
        check_temperature as fn(_),
        check_humidity,
        check_climate,
        check_distance,
    ];
    for check in all {
        check(None);
        for (fault, expected) in [
            (OldValue, old),
            (OldAfterAnError, old),
            (ErrorAsValue, "has to be an error"),
            (SameTime, "each value has a later time"),
            (LimitsTurned, "the limits make no sense"),
            (WaitsForSomethingElse, "something else than its bus"),
        ] {
            finds(|| check(fault), expected);
        }
    }
    for (check, fault, expected) in [
        (check_temperature as fn(_), NoMinus, old),
        (check_temperature, NoEnds, "the quality with"),
        (check_humidity, HumidityWithEnds, "the quality with"),
        (check_climate, NoMinus, old),
        (check_climate, NoEnds, "the quality with"),
        (check_climate, HumidityWithEnds, "the quality with"),
        (check_climate, OldHumidity, old),
        (check_climate, TwoMoments, "of the same moment"),
        (check_distance, NothingAsNumber, "it has to be NoValue"),
    ] {
        finds(|| check(fault), expected);
    }
}

/// Parts with a small range, such as one that measures only from 0 to 50 degrees.
#[test]
fn the_checks_take_their_values_from_the_range_of_the_part() {
    struct Small(Result<(i32, Quality), Error>, u64);
    impl TemperatureSensor for Small {
        fn temperature_limits(&self) -> TemperatureLimits {
            let [least, most] = [0, 50_000].map(|millicelsius| Temperature { millicelsius });
            TemperatureLimits::new(2000, least, most, 1)
        }
        async fn measure_temperature(&mut self) -> Result<Reading<Temperature>, Error> {
            self.1 += 1;
            let (millicelsius, quality) = self.0?;
            Ok(Reading::new(
                Temperature { millicelsius },
                Time(self.1),
                quality,
            ))
        }
    }
    let real = Cell::new(0);
    let broken = Cell::new(false);
    let update = |small: &mut Small| {
        small.0 = match real.get() {
            _ if broken.get() => Err(Error::NoAnswer),
            0 => Ok((0, Quality::AtMost)),
            50_000 => Ok((50_000, Quality::AtLeast)),
            inside => Ok((inside / 2000 * 2000, Quality::Good)),
        };
    };
    check::temperature_sensor(
        || Small(Err(Error::NoAnswer), 0),
        |small, now| {
            broken.set(now);
            update(small);
        },
        |small, warm| {
            real.set(warm.millicelsius);
            update(small);
        },
    );
}

#[test]
fn the_pretended_sensors_know_their_ends_and_can_be_lent() {
    fn warmth(mut sensor: impl TemperatureSensor + HumiditySensor + ClimateSensor) -> Quality {
        assert!(wait(sensor.measure_humidity()).unwrap().value <= sensor.humidity_limits().most);
        let both = wait(sensor.measure_climate()).unwrap();
        let found = wait(sensor.measure_temperature()).unwrap();
        assert_eq!(both.temperature.value, found.value);
        let limits = sensor.climate_limits();
        assert_eq!(limits.temperature, sensor.temperature_limits());
        found.quality
    }
    let mut weather = SimulatedClimateSensor::new(&[]);
    for (millicelsius, expected) in [
        (i32::MIN, Quality::AtMost),
        (20_000, Quality::Good),
        (i32::MAX, Quality::AtLeast),
    ] {
        let humid = Humidity {
            millipercent: u32::MAX,
        };
        weather.feels(Temperature { millicelsius }, humid);
        assert_eq!(warmth(&mut weather), expected);
    }

    // Each value keeps the quality that the test prepared.
    let answers = [Ok(((WARM, Quality::Good), (HUMID, Quality::Uncertain)))];
    let mut weather = SimulatedClimateSensor::new(&answers);
    let found = wait(weather.measure_humidity()).unwrap();
    assert_eq!(found.quality, Quality::Uncertain);
    let found = wait(weather.measure_temperature()).unwrap();
    assert_eq!(found.quality, Quality::Good);

    fn far(mut sensor: impl DistanceSensor) -> Result<u32, Error> {
        assert_eq!(sensor.distance_limits(), SimulatedDistanceSensor::LIMITS);
        wait(sensor.measure_distance()).map(|found| found.value.millimeters)
    }
    let mut ruler = SimulatedDistanceSensor::new(&[]);
    assert_eq!(far(&mut ruler), Err(Error::NoAnswer));
    for (distance, expected) in [
        (None, Err(Error::NoValue(Reason::WeakSignal))),
        (Some(29), Err(Error::NoValue(Reason::TooClose))),
        (Some(30), Ok(30)),
        (Some(4000), Ok(4000)),
        (Some(4001), Err(Error::NoValue(Reason::TooFar))),
    ] {
        ruler.sees(distance.map(|millimeters| Distance { millimeters }));
        assert_eq!(far(&mut ruler), expected);
    }
}

// The pretended devices.

#[test]
fn the_pretended_devices_pass_the_checks_and_can_be_lent() {
    let broken = |sensor: &mut SimulatedLightSensor, now: bool| {
        sensor.fail(now.then_some(Error::Timeout));
    };
    let new = || SimulatedLightSensor::new(&[]);
    check::light_sensor(new, broken, SimulatedLightSensor::sees);
    check::continuous_light(new, broken, SimulatedLightSensor::sees);

    let broken = |lamp: &mut SimulatedLight, now: bool| lamp.fail(now.then_some(Error::Bus));
    let parts = |lamp: &SimulatedLight| {
        let Rgb { red, green, blue } = lamp.shows();
        [red, green, blue].map(u32::from)
    };
    let sum = |lamp: &_| parts(lamp).iter().sum();
    check::light(SimulatedLight::new, broken, sum);
    check::dim(SimulatedLight::new, broken, sum);
    check::color(SimulatedLight::new, broken, parts);

    check::lights(
        SimulatedLights::<Rgb, 5>::new,
        |row, now| row.fail(now.then_some(Error::Bus)),
        |row, n| row.shows()[n].red.into(),
    );
    check::lights(
        SimulatedLights::<Brightness, 1>::new,
        |row, now| row.fail(now.then_some(Error::Bus)),
        |row, n| row.shows()[n].0.into(),
    );

    fn uses(
        mut lamp: impl Light + Dim + Color,
        mut row: impl Lights<Value = Rgb>,
        mut eye: impl LightSensor + ContinuousLight,
    ) -> Reading<Illuminance> {
        wait(lamp.set_brightness(Brightness::FULL)).unwrap();
        wait(lamp.set_color(Rgb::new(1, 2, 3))).unwrap();
        wait(lamp.turn(true)).unwrap();
        assert_eq!((lamp.is_on(), lamp.brightness_steps()), (Some(true), 255));
        assert_eq!((row.count(), row.steps()), (2, 255));
        wait(row.fill(Rgb::WHITE)).unwrap();
        wait(row.write(1, &[Rgb::BLACK])).unwrap();
        assert_eq!(eye.light_limits(), SimulatedLightSensor::LIMITS);
        let _ = wait(eye.measure_light());
        wait(eye.start_light()).unwrap();
        let found = wait(eye.next_light()).unwrap();
        wait(eye.stop_light()).unwrap();
        found
    }
    let mut lamp = SimulatedLight::default();
    let mut row = SimulatedLights::default();
    let mut eye = new();
    eye.sees(lux(20));
    for time in [200_000, 400_000] {
        let found = uses(&mut lamp, &mut row, &mut eye);
        assert_eq!(found, Reading::new(lux(20), Time(time), Quality::Good));
    }
    assert_eq!(lamp.shows(), Rgb::new(1, 2, 3));
    assert_eq!(row.shows(), &[Rgb::WHITE, Rgb::BLACK]);
}

#[test]
fn a_pretended_sensor_gives_its_answers_in_order_and_loses_none() {
    let answers = [
        Ok((lux(5), Quality::Good)),
        Err(Error::Damaged),
        Ok((lux(6), Quality::Uncertain)),
    ];
    let mut eye = SimulatedLightSensor::new(&answers);
    let mut ask = |error| {
        eye.fail(error);
        let found = wait(eye.measure_light());
        found.map(|found| (found.value, found.quality))
    };
    assert_eq!(ask(None), answers[0]);
    assert_eq!(ask(Some(Error::Timeout)), Err(Error::Timeout));
    assert_eq!(ask(None), answers[1]);
    assert_eq!(ask(None), answers[2]);
    assert_eq!(ask(None), answers[2]);
    let mut nobody = SimulatedLightSensor::new(&[]);
    assert_eq!(wait(nobody.measure_light()), Err(Error::NoAnswer));
}

// The shared parts.

#[test]
fn brightness_and_colour_become_steps() {
    for steps in [1, 100, 255, 1024, u16::MAX] {
        assert_eq!(Brightness(0).step_of(steps), 0);
        assert_eq!(Brightness(1).step_of(steps), 1);
        assert_eq!(Brightness::FULL.step_of(steps), steps);
        let all: Vec<u16> = (0..=u16::MAX)
            .map(|n| Brightness(n).step_of(steps))
            .collect();
        assert!(all.is_sorted() && all[1..].iter().all(|&step| step > 0));
    }
    // A part without any step stays off.
    assert_eq!(Brightness::FULL.step_of(0), 0);
    assert_eq!(Brightness::percent(50).step_of(1000), 499);
    assert_eq!(Brightness::percent(0), Brightness(0));
    assert_eq!(Brightness::percent(200), Brightness::FULL);
    assert_eq!(Brightness::FULL.of_color(255), Brightness::FULL);
    assert_eq!(Brightness(1).of_color(1), Brightness(1));
    assert_eq!(Brightness(1).of_color(0), Brightness(0));
    assert_eq!(Brightness(0).of_color(255), Brightness(0));
    let half = <Rgb as LightValue>::new(Rgb::new(255, 100, 0), Brightness::percent(50));
    assert_eq!(half, Rgb::new(127, 49, 0));
    let dark = <Rgb as LightValue>::new(Rgb::new(255, 100, 0), Brightness(1));
    assert_eq!(dark, Rgb::new(1, 1, 0));
}

#[test]
fn an_error_of_a_bus_becomes_one_that_a_program_knows() {
    use NoAcknowledgeSource::{Address, Data, Unknown};
    for (kind, expected) in [
        (ErrorKind::NoAcknowledge(Address), Error::NoAnswer),
        (ErrorKind::NoAcknowledge(Unknown), Error::NoAnswer),
        (ErrorKind::NoAcknowledge(Data), Error::Bus),
        (ErrorKind::ArbitrationLoss, Error::Bus),
        (ErrorKind::Other, Error::Bus),
    ] {
        assert_eq!(Error::i2c(kind), expected);
    }
    assert_eq!(Error::spi(spi::ErrorKind::Overrun), Error::Bus);
    assert_eq!(Error::pin(digital::ErrorKind::Other), Error::Bus);
    assert_eq!(Error::pwm(pwm::ErrorKind::Other), Error::Bus);
}

/// A bus and a clock as a thread has them. They write down what they are told.
#[derive(Default)]
struct Blocking(Vec<String>);

impl i2c::ErrorType for Blocking {
    type Error = ErrorKind;
}
impl i2c::I2c for Blocking {
    fn transaction(&mut self, address: u8, parts: &mut [Operation]) -> Result<(), ErrorKind> {
        self.0.push(format!("i2c {address} {parts:?}"));
        if address == 9 {
            Err(ErrorKind::Bus)
        } else {
            Ok(())
        }
    }
}
impl spi::ErrorType for Blocking {
    type Error = Infallible;
}
impl spi::SpiDevice for Blocking {
    fn transaction(&mut self, parts: &mut [spi::Operation<u8>]) -> Result<(), Infallible> {
        self.0.push(format!("spi {parts:?}"));
        Ok(())
    }
}
impl embedded_hal::delay::DelayNs for Blocking {
    fn delay_ns(&mut self, ns: u32) {
        self.0.push(format!("{ns} ns"));
    }
}
impl Clock for Blocking {
    fn now(&self) -> Time {
        Time(42)
    }
}

#[test]
fn what_a_thread_has_fits_an_async_driver() {
    use embedded_hal_async::{delay::DelayNs, i2c::I2c, spi::SpiDevice};
    let mut both = InThread(Blocking::default());
    assert_eq!(wait(I2c::write(&mut both, 8, &[1, 2])), Ok(()));
    assert_eq!(wait(I2c::write(&mut both, 9, &[3])), Err(ErrorKind::Bus));
    assert_eq!(wait(SpiDevice::write(&mut both, &[4])), Ok(()));
    wait(both.delay_ns(5));
    assert_eq!(both.now(), Time(42));
    let said = vec![
        "i2c 8 [Write([1, 2])]",
        "i2c 9 [Write([3])]",
        "spi [Write([4])]",
        "5 ns",
    ];
    assert_eq!(both.0.0, said);
}
