//! One program for any light, with unlike drivers behind it, as a program writes it: only with `auris`.
use std::cell::Cell;

use auris::{
    device::{
        Error,
        light::v1::{Brightness, Dim, Light},
        wait,
    },
    embedded_hal::{digital, pwm},
};

/// The program. It gives back what it knew about the light after each step.
fn signal(mut lamp: impl Light) -> Result<Vec<Option<bool>>, Error> {
    let mut known = vec![lamp.is_on()];
    for on in [true, false, true] {
        wait(lamp.turn(on))?;
        known.push(lamp.is_on());
    }
    Ok(known)
}

/// Another one, which needs a brightness too.
fn dusk(mut lamp: impl Light + Dim) -> Result<(), Error> {
    wait(lamp.set_brightness(Brightness::percent(10)))?;
    wait(lamp.turn(true))
}

/// A pin, or a PWM output with 1000 steps. It writes down every level that it gets.
#[derive(Default)]
struct Wire {
    levels: Cell<Vec<u16>>,
    broken: Cell<bool>,
}

impl Wire {
    fn gets(&self, level: u16) -> Result<(), ()> {
        if self.broken.get() {
            return Err(());
        }
        let mut levels = self.levels.take();
        levels.push(level);
        self.levels.set(levels);
        Ok(())
    }
}

struct Pin<'a>(&'a Wire);
impl digital::ErrorType for Pin<'_> {
    type Error = digital::ErrorKind;
}
impl digital::OutputPin for Pin<'_> {
    fn set_low(&mut self) -> Result<(), digital::ErrorKind> {
        self.0.gets(0).map_err(|()| digital::ErrorKind::Other)
    }
    fn set_high(&mut self) -> Result<(), digital::ErrorKind> {
        self.0.gets(1).map_err(|()| digital::ErrorKind::Other)
    }
}
impl pwm::ErrorType for Pin<'_> {
    type Error = pwm::ErrorKind;
}
impl pwm::SetDutyCycle for Pin<'_> {
    fn max_duty_cycle(&self) -> u16 {
        1000
    }
    fn set_duty_cycle(&mut self, duty: u16) -> Result<(), pwm::ErrorKind> {
        self.0.gets(duty).map_err(|()| pwm::ErrorKind::Other)
    }
}

fn on_a_pin(wire: &Wire) -> auris_gpio_led::Led<Pin<'_>> {
    auris_gpio_led::Led::new(Pin(wire), false).unwrap()
}

fn on_a_pwm_output(wire: &Wire) -> auris_pwm_led::PwmLed<Pin<'_>, ()> {
    use auris_pwm_led::{Bind, Options, PwmLed};
    PwmLed::new(Bind { output: Pin(wire) }, (), Options {})
}

const KNOWN: [Option<bool>; 4] = [None, Some(true), Some(false), Some(true)];

#[test]
fn the_same_program_runs_with_a_light_on_a_pin_and_with_one_on_a_pwm_output() {
    let wire = Wire::default();
    assert_eq!(signal(on_a_pin(&wire)).unwrap(), KNOWN);
    // The first one is from the start of the driver.
    assert_eq!(wire.levels.take(), [0, 1, 0, 1]);

    let wire = Wire::default();
    let indicator = auris_mock_indicator::Indicator::new(Pin(&wire), false).unwrap();
    assert_eq!(signal(indicator).unwrap(), KNOWN);
    // It also goes off when the program ends.
    assert_eq!(wire.levels.take(), [0, 1, 0, 1, 0]);

    let wire = Wire::default();
    assert_eq!(signal(on_a_pwm_output(&wire)).unwrap(), KNOWN);
    assert_eq!(wire.levels.take(), [1000, 0, 1000]);
}

#[test]
fn a_light_can_be_lent_to_one_program_after_the_other() {
    let wire = Wire::default();
    let mut lamp = on_a_pwm_output(&wire);
    dusk(&mut lamp).unwrap();
    assert_eq!(wire.levels.take(), [99]);
    // It keeps its brightness, and what is known about it.
    assert_eq!(signal(&mut lamp).unwrap()[0], Some(true));
    assert_eq!(wire.levels.take(), [99, 0, 99]);
}

#[test]
fn every_light_reports_a_failure_in_the_same_way() {
    let wires = [Wire::default(), Wire::default()];
    let (pin, output) = (on_a_pin(&wires[0]), on_a_pwm_output(&wires[1]));
    for wire in &wires {
        wire.broken.set(true);
    }
    assert_eq!(signal(pin), Err(Error::Bus));
    assert_eq!(signal(output), Err(Error::Bus));
}

#[cfg(feature = "async")]
#[test]
fn an_async_task_uses_the_same_drivers() {
    async fn blink(mut lamp: impl Light) -> Result<(), Error> {
        lamp.turn(true).await?;
        lamp.turn(false).await
    }
    let wire = Wire::default();
    auris::embassy_futures::block_on(async {
        blink(on_a_pin(&wire)).await?;
        blink(on_a_pwm_output(&wire)).await
    })
    .unwrap();
    assert_eq!(wire.levels.take(), [0, 1, 0, 1000, 0]);
}

/// The pretended devices, for the tests of a program.
#[cfg(feature = "simulated")]
#[test]
fn a_program_runs_with_a_pretended_light() {
    use auris::device::simulated::SimulatedLight;
    let mut lamp = SimulatedLight::new();
    dusk(&mut lamp).unwrap();
    assert_eq!(lamp.shows().red, 25);
    lamp.fail(Some(Error::NoAnswer));
    assert_eq!(signal(&mut lamp), Err(Error::NoAnswer));
    assert_eq!(Light::is_on(&lamp), None);
}
