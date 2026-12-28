//! PWM, measured by a pulse input on the same pin.

use auris_chip_esp32::{
    pin::{self, Edge, Pull},
    pulse::{Error, Wave},
    pwm::Pwm,
};
use auris_kernel::{Duration, ThreadCx};
use auris_kernel_esp32::pulse::PulseInput;
use auris_runtime_esp32::println;
use embedded_hal::pwm::SetDutyCycle;

use crate::{SECOND, SIGNAL, check, one_wire::edges, within};

/// Whether the measured time is right to one step of the input, and 0.3 % of the period.
fn is_near(found_ns: u32, expected_ns: u64, period_ns: u64, longest_us: u32) -> bool {
    let step = u64::from(longest_us) * 1000 / 32_767 + 13;
    u64::from(found_ns).abs_diff(expected_ns) <= step + period_ns * 3 / 1000
}

/// Measures the signal, and compares it with this frequency and this part of the period, in
/// thousandths.
fn is(cx: &ThreadCx, input: &mut PulseInput, hz: u32, high: u64, longest_us: u32) -> bool {
    let wave = input.measure(cx, within(cx, 1000));
    let period = 1_000_000_000 / u64::from(hz);
    let right = wave.is_ok_and(|Wave { high_ns, low_ns }| {
        is_near(high_ns, period * high / 1000, period, longest_us)
            && is_near(low_ns, period * (1000 - high) / 1000, period, longest_us)
    });
    if !right {
        println!("{hz} Hz, {high} of 1000 high: {wave:?}");
    }
    right
}

/// The pin stays at this level: no edge in 25 ms, however short.
fn is_steady(cx: &ThreadCx, high: bool) -> bool {
    // A period that has begun ends first.
    cx.sleep(Duration::from_millis(3));
    SIGNAL.watch(Some(Edge::Both));
    let before = edges();
    cx.sleep(Duration::from_millis(25));
    let right = edges() == before && SIGNAL.read() == high;
    SIGNAL.watch(None);
    if !right {
        println!("{} edges, now {}", edges() - before, SIGNAL.read());
    }
    right
}

fn set(pwm: &mut Pwm, thousandths: u32) {
    let duty = u32::from(pwm.max_duty_cycle()) * thousandths / 1000;
    let Ok(()) = pwm.set_duty_cycle(duty as u16);
}

pub fn run(cx: &ThreadCx) {
    for (hz, name) in [
        (50, "PWM at 50 Hz"),
        (1000, "PWM at 1 kHz"),
        (25_000, "PWM at 25 kHz"),
        (40_000, "PWM at 40 kHz"),
    ] {
        let longest_us = 1_100_000 / hz;
        // The input first, because it makes the pin an input. The PWM leaves that on.
        let mut input = PulseInput::new(SIGNAL, Pull::None, 0, longest_us);
        let mut pwm = Pwm::new(SIGNAL, 7, 3, hz, false);
        let mut right = true;
        for part in [250, 500, 900] {
            set(&mut pwm, part);
            // The old duty has to be gone, also at 50 Hz.
            cx.sleep(Duration::from_millis(25));
            right &= is(cx, &mut input, hz, part.into(), longest_us);
        }
        check(right, name);
    }

    let mut input = PulseInput::new(SIGNAL, Pull::None, 0, 2000);
    let mut pwm = Pwm::new(SIGNAL, 0, 0, 1000, false);
    check(is_steady(cx, false), "PWM is off at first");
    set(&mut pwm, 1000);
    check(is_steady(cx, true), "the full duty has no edge");
    let silent = input.measure(cx, within(cx, 50));
    check(silent == Err(Error::TimedOut), "a steady level is no wave");
    set(&mut pwm, 0);
    check(is_steady(cx, false), "the duty 0 has no edge");
    // The smallest one is one step of 30 ns. The watched pin sees it, the pulse input does not.
    let Ok(()) = pwm.set_duty_cycle(1);
    check(!is_steady(cx, false), "the duty 1 has edges");

    // Ten changes within less than a period.
    for part in [100, 200, 300, 400, 500, 600, 700, 800, 900, 350] {
        set(&mut pwm, part);
    }
    cx.sleep(Duration::from_millis(3));
    let last = is(cx, &mut input, 1000, 350, 2000);
    check(last, "the last of many duties counts");

    // On the same timer. Its start must not disturb the first.
    let mut listener = PulseInput::new(SECOND, Pull::None, 1, 2000);
    let mut other = Pwm::new(SECOND, 1, 0, 1000, true);
    set(&mut other, 200);
    cx.sleep(Duration::from_millis(3));
    let both = is(cx, &mut input, 1000, 350, 2000) && is(cx, &mut listener, 1000, 800, 2000);
    check(both, "two outputs on one timer, one of them active low");
    drop(other);
    cx.sleep(Duration::from_millis(1));
    let still = SECOND.read() && is(cx, &mut input, 1000, 350, 2000);
    check(still, "an active low output is high after its drop");

    // The first thing that a panic does.
    pin::outputs_off();
    check(is_steady(cx, false), "a panic switches PWM off");
    drop(pwm);
    let mut pwm = Pwm::new(SIGNAL, 0, 0, 2000, false);
    set(&mut pwm, 500);
    cx.sleep(Duration::from_millis(3));
    let again = is(cx, &mut input, 2000, 500, 2000);
    check(again, "a free timer takes another frequency");
    drop(pwm);
    check(is_steady(cx, false), "PWM is off after a drop");
}
