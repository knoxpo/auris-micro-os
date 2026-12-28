//! Pulse capture of signals that a thread makes with the ordinary output of the same pin.

use auris_chip_esp32::{
    cpu,
    pin::Pull,
    pulse::{Error, MOST_PULSES, Pulse},
    pwm::Pwm,
    timer,
};
use auris_kernel::{Deadline, Duration, Queue, ThreadCx};
use auris_kernel_esp32::pulse::PulseInput;
use auris_runtime_esp32::println;
use embedded_hal::pwm::SetDutyCycle;

use crate::{SIGNAL, check, wait_us, within};

/// So many levels, the first one high. The first lasts `us`, and each one 1 us more than the one
/// before.
struct Signal {
    levels: u32,
    us: u32,
}

static PLAY: Queue<Signal, 1> = Queue::new();

pub fn player(cx: ThreadCx) -> ! {
    loop {
        let Ok(signal) = PLAY.receive(&cx, Deadline::NEVER) else {
            continue;
        };
        // The receiver listens by now, because its thread is more urgent and sleeps.
        wait_us(1000);
        if signal.levels == 0 {
            // Far below 1 us.
            cpu::masked(|| {
                SIGNAL.set(true);
                SIGNAL.set(false);
            });
            continue;
        }
        let mut next = timer::now();
        let mut high = false;
        for n in 0..signal.levels {
            high = !high;
            SIGNAL.set(high);
            next += u64::from(signal.us + n);
            while timer::now() < next {}
        }
        SIGNAL.set(!high);
    }
}

fn play(cx: &ThreadCx, levels: u32, us: u32) {
    let _ = PLAY.send(cx, Signal { levels, us }, Deadline::NOW);
}

/// Each level is as long as it was made, to 3 us: the timer that makes it has steps of 1 us, and
/// the loop needs some time.
fn are_right(pulses: &[Pulse], us: u32) -> bool {
    pulses.iter().enumerate().all(|(n, pulse)| {
        let right = pulse.high == (n % 2 == 0) && pulse.us().abs_diff(us + n as u32) <= 3;
        if !right {
            println!("level {n}: {pulse:?}");
        }
        right
    })
}

pub fn run(cx: &ThreadCx) {
    static BUFFER: auris_kernel::Mutex<[Pulse; 600]> =
        auris_kernel::Mutex::new([Pulse { high: false, ns: 0 }; 600]);
    let mut buffer = BUFFER.lock(cx, Deadline::NOW).expect("nobody has it");
    let mut input = PulseInput::new(SIGNAL, Pull::None, 0, 98_000);
    SIGNAL.output(false);

    let mut right = true;
    for us in [10, 100, 1000, 20_000, 97_000] {
        play(cx, 1, us);
        let pulses = input.capture(cx, &mut *buffer, within(cx, 400));
        right &= pulses.is_ok_and(|p| p.len() == 1 && are_right(p, us));
        // The signal ended with a low pin, so nothing is in the way of the next one.
    }
    check(right, "single pulses from 10 us to 97 ms");
    drop(input);

    let mut input = PulseInput::new(SIGNAL, Pull::None, 1, 2000);
    SIGNAL.output(false);
    let most = MOST_PULSES as u32;
    play(cx, most, 20);
    let pulses = input.capture(cx, &mut *buffer, within(cx, 500));
    let right = pulses.is_ok_and(|p| p.len() == MOST_PULSES && are_right(p, 20));
    check(right, "255 levels, each of another length");
    SIGNAL.set(false);

    let mut right = true;
    for levels in [most + 1, most + 2, 511, 512, 600] {
        play(cx, levels, 20);
        let pulses = input.capture(cx, &mut *buffer, within(cx, 500));
        println!("{levels} levels: {:?}", pulses.map(<[_]>::len));
        right &= pulses == Err(Error::TooLong);
        // It may be over before the thread that makes it is.
        cx.sleep(Duration::from_millis(250));
        SIGNAL.set(false);
    }
    check(right, "lost levels are reported");

    play(cx, 5, 50);
    let small = input.capture(cx, &mut buffer[..4], within(cx, 500));
    check(small == Err(Error::TooLong), "a buffer that is too small");
    cx.sleep(Duration::from_millis(5));
    SIGNAL.set(false);

    play(cx, 0, 0);
    let start = cx.now();
    let noise = input.capture(cx, &mut *buffer, within(cx, 50));
    let took = (cx.now() - start).as_micros();
    check(
        noise == Err(Error::TimedOut) && (50_000..60_000).contains(&took),
        "a pulse far below 1 us is ignored, and the wait has an end",
    );

    // Every 20 ms, and the longest level is shorter than the input waits for.
    drop(input);
    let mut input = PulseInput::new(SIGNAL, Pull::None, 0, 30_000);
    let mut pwm = Pwm::new(SIGNAL, 0, 0, 50, false);
    let Ok(()) = pwm.set_duty_cycle_percent(50);
    let endless = input.capture(cx, &mut *buffer, within(cx, 200));
    check(endless == Err(Error::TimedOut), "a signal without an end");
    drop(pwm);

    SIGNAL.output(false);
    play(cx, 3, 100);
    let pulses = input.capture(cx, &mut *buffer, within(cx, 500));
    let right = pulses.is_ok_and(|p| p.len() == 3 && are_right(p, 100));
    check(right, "the next signal is whole again");
    drop(input);
    SIGNAL.input(Pull::None);
}
