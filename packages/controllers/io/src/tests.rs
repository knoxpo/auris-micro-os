//! Run with all features to exercise each signal profile in isolation.
extern crate std;
use super::*;
use auris_actuator_core::{Brake, Drive, Error, Reversible, Speed, Stepper};
use core::cell::{Cell, RefCell};
use embedded_hal::{
    digital::{self, InputPin, OutputPin},
    pwm::{self, SetDutyCycle},
};
use std::vec::Vec;

#[derive(Default)]
struct Pins {
    events: RefCell<Vec<(u8, u16)>>,
    fault: Cell<bool>,
    broken: Cell<Option<u8>>,
}

#[derive(Clone, Copy)]
struct Pin<'a>(&'a Pins, u8);

impl Pin<'_> {
    fn record(&self, value: u16) -> bool {
        self.0.events.borrow_mut().push((self.1, value));
        self.0.broken.get() != Some(self.1)
    }
}
impl Pins {
    fn pin(&self, n: u8) -> Pin<'_> {
        Pin(self, n)
    }
    fn expect(&self, events: &[(u8, u16)]) {
        assert_eq!(self.events.borrow().as_slice(), events);
        self.events.borrow_mut().clear();
    }
}
impl digital::ErrorType for Pin<'_> {
    type Error = digital::ErrorKind;
}
impl OutputPin for Pin<'_> {
    fn set_low(&mut self) -> Result<(), Self::Error> {
        self.record(0).then_some(()).ok_or(Self::Error::Other)
    }
    fn set_high(&mut self) -> Result<(), Self::Error> {
        self.record(1).then_some(()).ok_or(Self::Error::Other)
    }
}
impl InputPin for Pin<'_> {
    fn is_high(&mut self) -> Result<bool, Self::Error> {
        if self.0.broken.get() == Some(self.1) {
            return Err(Self::Error::Other);
        }
        Ok(self.0.fault.get())
    }
    fn is_low(&mut self) -> Result<bool, Self::Error> {
        self.is_high().map(|v| !v)
    }
}
impl pwm::ErrorType for Pin<'_> {
    type Error = pwm::ErrorKind;
}
impl SetDutyCycle for Pin<'_> {
    fn max_duty_cycle(&self) -> u16 {
        20000
    }
    fn set_duty_cycle(&mut self, duty: u16) -> Result<(), Self::Error> {
        self.record(duty).then_some(()).ok_or(Self::Error::Other)
    }
}

#[test]
fn switched_outputs_honor_polarity_and_drop() {
    for low in [false, true] {
        let p = Pins::default();
        let mut switch = Switch::new(p.pin(0), low);
        p.expect(&[]);
        switch.start().unwrap();
        switch.stop().unwrap();
        switch.start().unwrap();
        drop(switch);
        let off = u16::from(low);
        p.expect(&[(0, 1 - off), (0, off), (0, 1 - off), (0, off)]);
    }
}

#[test]
fn step_pulses_require_enable_and_never_move_direction_during_high() {
    let p = Pins::default();
    p.fault.set(true);
    let mut step =
        StepDir::<_, _, false, 16>::new(p.pin(0), p.pin(1), Some(p.pin(2)), Some(p.pin(3)));
    assert_eq!(step.pulse(true), Err(Error::NotRunning));
    assert_eq!(step.set_microsteps(4), Err(Error::Unsupported));
    let mut step = step.with_mode_pins([p.pin(4), p.pin(5), p.pin(6)]);
    step.set_microsteps(16).unwrap();
    p.expect(&[(4, 1), (5, 1), (6, 1)]);
    assert_eq!(step.set_microsteps(32), Err(Error::InvalidValue));
    step.start().unwrap();
    p.expect(&[(0, 0), (1, 0), (2, 0)]);
    assert_eq!(step.set_microsteps(2), Err(Error::Busy));
    step.pulse(true).unwrap();
    assert_eq!(step.reverse(), Err(Error::Busy));
    step.pulse(false).unwrap();
    step.reverse().unwrap();
    p.fault.set(false);
    assert_eq!(step.pulse(true), Err(Error::Fault));
    step.stop().unwrap();
    p.expect(&[(0, 1), (0, 0), (1, 1), (2, 1), (0, 0)]);
    assert_eq!(step.start(), Err(Error::Fault));
    p.expect(&[]);
}

#[test]
fn drv8825_pin_modes_and_active_high_diagnostic_input() {
    let p = Pins::default();
    let mut step = StepDir::<_, Pin<'_>, false, 32>::new(p.pin(0), p.pin(1), None, None)
        .with_mode_pins([p.pin(2), p.pin(3), p.pin(4)]);
    for (n, ms) in [1, 2, 4, 8, 16, 32].into_iter().enumerate() {
        step.set_microsteps(ms).unwrap();
        let code = n as u16;
        p.expect(&[(2, code & 1), (3, (code >> 1) & 1), (4, (code >> 2) & 1)]);
    }
    let mut tmc = StepDir::<_, _, true, 0>::new(p.pin(5), p.pin(6), None, Some(p.pin(7)));
    p.fault.set(true);
    assert_eq!(tmc.start(), Err(Error::Fault));
    p.broken.set(Some(7));
    assert_eq!(tmc.start(), Err(Error::Io));
    p.expect(&[]);
}

#[test]
fn bridge_disables_before_reversal_and_checks_nfault() {
    let p = Pins::default();
    p.fault.set(true);
    let mut bridge =
        Bridge::<_, _, _, false>::new(p.pin(0), p.pin(1), p.pin(2), None, Some(p.pin(3)));
    bridge.set_speed(25).unwrap();
    p.expect(&[]);
    bridge.start().unwrap();
    p.expect(&[(2, 0), (0, 1), (1, 0), (2, 5000)]);
    bridge.reverse().unwrap();
    p.expect(&[(2, 0), (0, 0), (1, 1), (2, 5000)]);
    assert_eq!(bridge.set_speed(101), Err(Error::InvalidValue));
    bridge.brake().unwrap();
    p.expect(&[(2, 0), (0, 1), (1, 1), (2, 20000)]);
    bridge.stop().unwrap();
    p.expect(&[(2, 0), (0, 0), (1, 0)]);
    p.fault.set(false);
    assert_eq!(bridge.start(), Err(Error::Fault));
    p.expect(&[]);
}

#[test]
fn standby_and_best_effort_shutdown_even_if_disable_fails() {
    let p = Pins::default();
    let mut bridge =
        Bridge::<_, _, Pin<'_>, true>::new(p.pin(0), p.pin(1), p.pin(2), Some(p.pin(3)), None);
    bridge.set_speed(50).unwrap();
    bridge.start().unwrap();
    p.expect(&[(2, 0), (0, 1), (1, 0), (3, 1), (2, 10000)]);
    p.broken.set(Some(2));
    assert_eq!(bridge.stop(), Err(Error::Io));
    p.expect(&[(2, 0), (3, 0), (0, 0), (1, 0)]);
    p.broken.set(None);
    let mut fixed = Bridge::<_, _, Pin<'_>, true>::new(p.pin(0), p.pin(1), p.pin(2), None, None);
    fixed.stop().unwrap();
    p.expect(&[(2, 0), (0, 0), (1, 0), (2, 20000)]);
}

#[test]
fn pulse_widths_are_calibrated_and_rounded() {
    let p = Pins::default();
    let mut pulses = Pulse::new(p.pin(0), 50);
    pulses.apply(-90, 90, false).unwrap();
    pulses.apply(0, 90, false).unwrap();
    pulses.apply(90, 90, false).unwrap();
    p.expect(&[(0, 1000), (0, 1500), (0, 2000)]);
    assert_eq!(pulses.apply(-1, 100, true), Err(Error::InvalidValue));
    assert_eq!(
        pulses.calibrate(1000, 1500, 20000),
        Err(Error::InvalidValue)
    );
    pulses.calibrate(901, 1450, 2100).unwrap();
    pulses.apply(50, 100, true).unwrap();
    drop(pulses);
    p.expect(&[(0, 1501), (0, 0)]);
}
