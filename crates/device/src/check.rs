//! What every driver of a class has to pass, on the computer and with a pretended part. Each function
//! panics if a rule of its trait is broken, and says which one.
//!
//! All of them take a few functions about the pretended part:
//!
//! - `new` makes a new driver with a part that works.
//! - `broken` makes the part fail with `true`, and work again with `false`.
//! - `output` says how much light really comes out of it.
//!
//! They call the driver with [`wait`], so one that waits for something else than its bus and its clock
//! fails too.
use crate::{
    Error, Quality,
    light::v1::{Brightness, Color, Dim, Light, LightValue, Lights, Rgb},
    light_sensor::v1::{ContinuousLight, Illuminance, LightSensor},
    wait,
};

/// Asserts that a call works.
#[track_caller]
fn works<T>(result: Result<T, Error>, what: &str) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("{what} has to work, and said {error:?}"),
    }
}

/// Asserts that a call fails because the part does.
#[track_caller]
fn fails<T>(result: Result<T, Error>, what: &str) {
    match result {
        Ok(_) => panic!("{what} has to be an error while the part fails"),
        Err(Error::NotStarted | Error::Unsupported) => {
            panic!("{what} has to say what is wrong with the part")
        }
        Err(_) => {}
    }
}

/// For `sensor.light.v1`. `light` says how much light falls on the pretended part from now on.
pub fn light_sensor<S: LightSensor>(
    mut new: impl FnMut() -> S,
    mut broken: impl FnMut(&mut S, bool),
    mut light: impl FnMut(&mut S, Illuminance),
) {
    let mut sensor = new();
    let limits = sensor.light_limits();
    assert!(
        limits.finest.millilux > 0 && limits.finest < limits.most && limits.usual_ms > 0,
        "the limits make no sense: {limits:?}"
    );

    let mut last = None;
    for lux in [100, 300, 200] {
        let real = lux * 1000;
        light(&mut sensor, Illuminance { millilux: real });
        let found = works(wait(sensor.measure_light()), "measure_light");
        assert!(
            found.value.millilux.abs_diff(real) <= real / 10,
            "at {lux} lx it says {found:?}, so the value is wrong or old"
        );
        assert_eq!(found.quality, Quality::Good, "at {lux} lx");
        assert!(last < Some(found.at), "each value has a later time");
        last = Some(found.at);
    }

    light(&mut sensor, Illuminance { millilux: 0 });
    let dark = works(wait(sensor.measure_light()), "measure_light in the dark");
    assert_eq!(dark.quality, Quality::AtMost, "in the dark");
    assert!(dark.value.millilux > 0, "darkness is never 0 lx");
    light(&mut sensor, Illuminance { millilux: u32::MAX });
    let bright = works(wait(sensor.measure_light()), "measure_light in the sun");
    assert_eq!(bright.quality, Quality::AtLeast, "above the range");
    assert_eq!(bright.value, limits.most, "above the range");

    broken(&mut sensor, true);
    fails(wait(sensor.measure_light()), "measure_light");
    fails(wait(sensor.measure_light()), "measure_light");
    broken(&mut sensor, false);
    works(wait(sensor.measure_light()), "measure_light after an error");
    assert_eq!(limits, sensor.light_limits(), "the limits stay the same");
}

/// For `sensor.light.continuous.v1`, together with `sensor.light.v1`. `light` is that of
/// [`light_sensor`].
pub fn continuous_light<S: LightSensor + ContinuousLight>(
    mut new: impl FnMut() -> S,
    mut broken: impl FnMut(&mut S, bool),
    mut light: impl FnMut(&mut S, Illuminance),
) {
    #[track_caller]
    fn not_started<S: ContinuousLight>(sensor: &mut S, when: &str) {
        let found = wait(sensor.next_light());
        assert_eq!(found, Err(Error::NotStarted), "next_light {when}");
    }

    let mut sensor = new();
    light(&mut sensor, Illuminance { millilux: 100_000 });
    not_started(&mut sensor, "before start_light");
    works(wait(sensor.start_light()), "start_light");
    let first = works(wait(sensor.next_light()), "next_light");
    light(&mut sensor, Illuminance { millilux: 300_000 });
    // The light can change in the middle of a measurement, so only the one after it counts.
    let second = works(wait(sensor.next_light()), "next_light");
    let third = works(wait(sensor.next_light()), "next_light");
    assert!(
        first.at < second.at && second.at < third.at,
        "each value has a later time"
    );
    assert!(
        third.value.millilux.abs_diff(300_000) <= 30_000,
        "at 300 lx it says {third:?}, so the value is wrong or old"
    );

    broken(&mut sensor, true);
    fails(wait(sensor.next_light()), "next_light");
    fails(wait(sensor.next_light()), "next_light");
    broken(&mut sensor, false);
    works(wait(sensor.next_light()), "next_light after an error");

    works(wait(sensor.measure_light()), "measure_light");
    not_started(&mut sensor, "after measure_light");
    works(wait(sensor.start_light()), "start_light");
    works(wait(sensor.stop_light()), "stop_light");
    not_started(&mut sensor, "after stop_light");

    broken(&mut sensor, true);
    fails(wait(sensor.start_light()), "start_light");
    broken(&mut sensor, false);
    works(wait(sensor.next_light()), "next_light starts it again");
    broken(&mut sensor, true);
    fails(wait(sensor.stop_light()), "stop_light");
    broken(&mut sensor, false);
    not_started(&mut sensor, "after a stop_light that failed");
    works(wait(sensor.start_light()), "start_light");
    broken(&mut sensor, true);
    fails(wait(sensor.measure_light()), "measure_light");
    broken(&mut sensor, false);
    not_started(&mut sensor, "after a measure_light that failed");
}

/// For `light.v1`. `output` is any number that is larger if more light comes out, and 0 if it is dark.
pub fn light<L: Light>(
    mut new: impl FnMut() -> L,
    mut broken: impl FnMut(&mut L, bool),
    output: impl Fn(&L) -> u32,
) {
    let mut lamp = new();
    assert_eq!(lamp.is_on(), None, "nothing is known before the first call");
    for on in [true, false, false, true, true, false] {
        works(wait(lamp.turn(on)), "turn");
        assert_eq!(lamp.is_on(), Some(on), "after turn({on})");
        assert_eq!(output(&lamp) > 0, on, "what comes out after turn({on})");
    }
    for on in [true, false] {
        broken(&mut lamp, true);
        fails(wait(lamp.turn(on)), "turn");
        assert_eq!(lamp.is_on(), None, "nothing is known after an error");
        broken(&mut lamp, false);
        assert_eq!(lamp.is_on(), None, "nobody has called it since the error");
        works(wait(lamp.turn(on)), "turn after an error");
        assert_eq!(lamp.is_on(), Some(on), "after the repair");
        assert_eq!(output(&lamp) > 0, on, "what comes out after the repair");
    }
    // The first call of all can fail too.
    let mut lamp = new();
    broken(&mut lamp, true);
    fails(wait(lamp.turn(true)), "turn");
    assert_eq!(lamp.is_on(), None, "nothing is known after an error");
}

/// For `light.dim.v1`, together with `light.v1`. `output` is that of [`light`].
pub fn dim<L: Light + Dim>(
    mut new: impl FnMut() -> L,
    mut broken: impl FnMut(&mut L, bool),
    output: impl Fn(&L) -> u32,
) {
    const SMALLEST: Brightness = Brightness(1);

    let mut lamp = new();
    let steps = lamp.brightness_steps();
    assert!(steps > 0, "it has at least one step above off");
    works(wait(lamp.turn(true)), "turn");
    let full = output(&lamp);
    works(
        wait(lamp.set_brightness(Brightness::FULL)),
        "set_brightness",
    );
    assert_eq!(output(&lamp), full, "it is full at the start");

    works(wait(lamp.set_brightness(SMALLEST)), "set_brightness");
    let smallest = output(&lamp);
    assert!(smallest > 0, "above 0 it never becomes dark");
    works(wait(lamp.set_brightness(Brightness(0))), "set_brightness");
    assert_eq!(output(&lamp), 0, "a brightness of 0 is dark");
    assert_eq!(lamp.is_on(), Some(true), "it is on with a brightness of 0");
    let mut last = 0;
    for percent in 1..=100 {
        let brightness = Brightness::percent(percent);
        works(wait(lamp.set_brightness(brightness)), "set_brightness");
        let now = output(&lamp);
        assert!(now >= last, "{percent} % is darker than less");
        last = now;
    }
    assert_eq!(last, full, "100 % is full");
    if steps > 1 {
        assert!(smallest < full, "it has {steps} steps, and shows only one");
    }

    works(wait(lamp.turn(false)), "turn");
    works(wait(lamp.set_brightness(SMALLEST)), "set_brightness");
    assert_eq!(output(&lamp), 0, "set_brightness turned it on");
    assert_eq!(lamp.is_on(), Some(false), "after set_brightness while off");
    works(wait(lamp.turn(true)), "turn");
    assert_eq!(output(&lamp), smallest, "it kept its brightness while off");

    // What was wanted before an error comes with the next call, of either kind.
    broken(&mut lamp, true);
    fails(
        wait(lamp.set_brightness(Brightness::FULL)),
        "set_brightness",
    );
    assert_eq!(lamp.is_on(), None, "nothing is known after an error");
    broken(&mut lamp, false);
    works(wait(lamp.turn(true)), "turn after an error");
    assert_eq!(output(&lamp), full, "turn repairs the brightness");
    works(wait(lamp.turn(false)), "turn");
    broken(&mut lamp, true);
    fails(wait(lamp.turn(true)), "turn");
    broken(&mut lamp, false);
    works(wait(lamp.set_brightness(SMALLEST)), "set_brightness");
    assert_eq!(output(&lamp), smallest, "set_brightness repairs the turn");
    assert_eq!(lamp.is_on(), Some(true), "after the repair");

    let mut lamp = new();
    let before = output(&lamp);
    works(wait(lamp.set_brightness(SMALLEST)), "set_brightness");
    assert_eq!(lamp.is_on(), None, "nothing is known before the first turn");
    assert_eq!(output(&lamp), before, "set_brightness sent something first");
    works(wait(lamp.turn(true)), "turn");
    assert_eq!(output(&lamp), smallest, "it kept what came before turn");
}

/// For `light.color.v1`, together with `light.v1`. `output` is what comes out of red, green and blue.
pub fn color<L: Light + Color>(
    mut new: impl FnMut() -> L,
    mut broken: impl FnMut(&mut L, bool),
    output: impl Fn(&L) -> [u32; 3],
) {
    let lit = |lamp: &L| output(lamp).map(|part| part > 0);

    let mut lamp = new();
    works(wait(lamp.turn(true)), "turn");
    let white = output(&lamp);
    assert_eq!(lit(&lamp), [true; 3], "it is white at the start");
    works(wait(lamp.set_color(Rgb::WHITE)), "set_color");
    assert_eq!(output(&lamp), white, "it is white at the start");
    for (color, parts) in [
        (Rgb::new(255, 0, 0), [true, false, false]),
        (Rgb::new(0, 255, 0), [false, true, false]),
        (Rgb::new(0, 0, 255), [false, false, true]),
        (Rgb::BLACK, [false; 3]),
        (Rgb::new(1, 1, 1), [true; 3]),
    ] {
        works(wait(lamp.set_color(color)), "set_color");
        assert_eq!(lit(&lamp), parts, "what comes out for {color:?}");
        assert_eq!(lamp.is_on(), Some(true), "after set_color");
    }

    works(wait(lamp.turn(false)), "turn");
    works(wait(lamp.set_color(Rgb::WHITE)), "set_color");
    assert_eq!(output(&lamp), [0; 3], "set_color turned it on");
    assert_eq!(lamp.is_on(), Some(false), "after set_color while off");
    broken(&mut lamp, true);
    fails(wait(lamp.turn(true)), "turn");
    fails(wait(lamp.set_color(Rgb::new(0, 255, 0))), "set_color");
    assert_eq!(lamp.is_on(), None, "nothing is known after an error");
    broken(&mut lamp, false);
    works(wait(lamp.turn(true)), "turn after an error");
    assert_eq!(output(&lamp), [0, white[1], 0], "turn repairs the colour");

    let mut lamp = new();
    let before = output(&lamp);
    works(wait(lamp.set_color(Rgb::new(255, 0, 0))), "set_color");
    assert_eq!(lamp.is_on(), None, "nothing is known before the first turn");
    assert_eq!(output(&lamp), before, "set_color sent something first");
    works(wait(lamp.turn(true)), "turn");
    assert_eq!(output(&lamp), [white[0], 0, 0], "it kept the colour");
}

/// For `light.strip.v1` and `light.bank.v1`. `output` is that of [`light`], for the light with this number.
pub fn lights<L: Lights>(
    mut new: impl FnMut() -> L,
    mut broken: impl FnMut(&mut L, bool),
    output: impl Fn(&L, usize) -> u32,
) {
    let on = [L::Value::new(Rgb::WHITE, Brightness::FULL)];
    #[track_caller]
    fn only<L: Lights>(row: &L, output: impl Fn(&L, usize) -> u32, lit: &[usize]) {
        for n in 0..row.count() {
            assert_eq!(output(row, n) > 0, lit.contains(&n), "light {n}");
        }
    }

    let mut row = new();
    let count = row.count();
    assert!(count > 0 && row.steps() > 0, "it has lights with steps");
    let last = count - 1;
    works(wait(row.write(0, &on)), "write");
    only(&row, &output, &[0]);
    works(wait(row.write(last, &on)), "write");
    only(&row, &output, &[0, last]);
    for (first, values) in [(count, &on[..]), (usize::MAX, &on), (count + 1, &[])] {
        let found = wait(row.write(first, values));
        assert_eq!(found, Err(Error::Unsupported), "a write from {first} on");
    }
    works(wait(row.write(count, &[])), "write with nothing");
    only(&row, &output, &[0, last]);
    works(wait(row.fill(on[0])), "fill");
    assert!((0..count).all(|n| output(&row, n) > 0), "fill sets all");
    works(wait(row.write(0, &[L::Value::OFF])), "write");
    assert_eq!(output(&row, 0), 0, "OFF is dark");
    works(wait(row.fill(L::Value::OFF)), "fill");
    only(&row, &output, &[]);

    broken(&mut row, true);
    fails(wait(row.write(0, &on)), "write");
    fails(wait(row.fill(L::Value::OFF)), "fill");
    fails(wait(row.write(0, &on)), "write");
    broken(&mut row, false);
    works(wait(row.write(last, &on)), "write after an error");
    only(&row, &output, &[0, last]);
}
