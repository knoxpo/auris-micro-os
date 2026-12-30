//! Pulse capture of signals that a thread makes with the ordinary output of the same pin. The thread
//! notes the cycle of each edge, so there is a second measurement that has nothing to do with the
//! pulse input.

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use auris_chip_esp32::{
    cpu,
    pin::Pull,
    pulse::{Error, MOST_PULSES, Pulse, Receiver},
    pwm::Pwm,
    timer,
};
use auris_kernel::{Deadline, Duration, Queue, ThreadCx};
use auris_kernel_esp32::pulse::PulseInput;
use auris_runtime_esp32::println;
use embedded_hal::pwm::SetDutyCycle;

use crate::{SECOND, SIGNAL, check, wait_us, within};

/// So many levels, the first one high. The first lasts `us`, and each one 1 us more than the one
/// before.
struct Signal {
    levels: u32,
    us: u32,
}

static PLAY: Queue<Signal, 1> = Queue::new();

/// The most levels that the player makes.
const MOST: usize = 600;
/// When the player changed the pin, in cycles of the processor.
static EDGES: [AtomicU32; MOST + 1] = [const { AtomicU32::new(0) }; MOST + 1];
/// How many edges there were since the last [`play`].
static MADE: AtomicU32 = AtomicU32::new(0);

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
        make(signal);
    }
}

/// In RAM, because the first edges would wait for the flash otherwise: 14 us for a level of 10 us.
#[unsafe(link_section = ".rwtext.pulse_test.make")]
#[inline(never)]
fn make(signal: Signal) {
    let mut next = timer::now();
    let mut high = false;
    for n in 0..=signal.levels {
        high = !high;
        let at = cpu::masked(|| {
            SIGNAL.set(high);
            cpu::cycles()
        });
        EDGES[n as usize].store(at, Relaxed);
        MADE.store(n + 1, Relaxed);
        next += u64::from(signal.us + n);
        while n < signal.levels && timer::now() < next {}
    }
}

fn play(cx: &ThreadCx, levels: u32, us: u32) {
    MADE.store(0, Relaxed);
    let _ = PLAY.send(cx, Signal { levels, us }, Deadline::NOW);
}

/// All levels are there, and each is as long as the cycle counter says, to one step of an input that
/// was set up for `longest_us`, and 0.3 us for the way of an edge. That says nothing about the lengths
/// themselves, so the player also has to make them as long as wanted, or up to 3 us longer.
fn are_right(pulses: &[Pulse], levels: u32, us: u32, longest_us: u32) -> bool {
    let made = MADE.load(Relaxed);
    if pulses.len() != levels as usize || made != levels + 1 {
        println!("{} levels, and {made} edges for {levels}", pulses.len());
        return false;
    }
    let most = longest_us * 1000 / 32_767 + 13 + 300;
    pulses.iter().enumerate().all(|(n, pulse)| {
        let [from, to] = [n, n + 1].map(|n| EDGES[n].load(Relaxed));
        // 240 cycles are 1 us.
        let ns = (u64::from(to.wrapping_sub(from)) * 25 / 6) as u32;
        let wanted = (us + n as u32) * 1000;
        let made = (wanted - 1000..=wanted + 3000).contains(&ns);
        let right = pulse.high == (n % 2 == 0) && pulse.ns.abs_diff(ns) <= most;
        if !right {
            println!("level {n}: {pulse:?}, and {ns} ns by the cycle counter");
        }
        if !made {
            println!("the test is wrong: level {n} was {ns} ns long, and not {wanted}");
        }
        right && made
    })
}

fn is_right(
    cx: &ThreadCx,
    pulses: Result<&[Pulse], Error>,
    levels: u32,
    us: u32,
    longest_us: u32,
) -> bool {
    // The player has made the last edge by now, but perhaps not noted it.
    cx.sleep(Duration::from_millis(2));
    match pulses {
        Ok(pulses) => are_right(pulses, levels, us, longest_us),
        Err(error) => {
            println!("{levels} levels: {error:?}");
            false
        }
    }
}

/// A level that is a little too long, while the other input is read near its end. That puts the end
/// off, and the length has only 15 bits. It once came out as a pulse of less than 1 us.
fn too_long_beside_a_read(cx: &ThreadCx) {
    const LONGEST_US: u32 = 409;
    let after = |start: u32, cycles: u32| while cpu::cycles().wrapping_sub(start) < cycles {};
    let mut wrong = 0;
    for tenths in [4100, 4110, 4120] {
        let mut input = Receiver::new(SECOND, Pull::None, 1, LONGEST_US);
        let mut other = Receiver::new(SIGNAL, Pull::Down, 0, 2000);
        let mut pwm = Pwm::new(SECOND, 7, 3, 1000, false);
        let duty = u32::from(pwm.max_duty_cycle()) * tenths / 10_000;
        let Ok(()) = pwm.set_duty_cycle(duty as u16);
        cx.sleep(Duration::from_millis(3));
        for round in 0..400 {
            other.start();
            while !SECOND.read() {}
            while SECOND.read() {}
            input.start();
            cpu::masked(|| {
                while !SECOND.read() {}
                // At another moment each time, from 404 to 410 us after the edge.
                after(cpu::cycles(), 240 * 404 + round % 40 * 36);
                let _ = other.take(&mut []);
            });
            // The line is low now, and rises in the next period, after more than the longest level.
            wait_us(500);
            let mut found = [Pulse::default(); 4];
            let found = input.take(&mut found);
            // It is not there, or it is as long as it was.
            let whole = |pulse: &Pulse| pulse.high && pulse.ns.abs_diff(tenths * 100) < 500;
            if !found.is_ok_and(|all| all.is_empty() || all.len() == 1 && whole(&all[0])) {
                wrong += 1;
                if wrong < 4 {
                    println!("{tenths} tenths of 1 us: {found:?}");
                }
            }
        }
    }
    println!("{wrong} of 1200 levels wrong");
    check(wrong == 0, "a level that is too long never looks short");
}

pub fn run(cx: &ThreadCx) {
    static BUFFER: auris_kernel::Mutex<[Pulse; MOST]> =
        auris_kernel::Mutex::new([Pulse { high: false, ns: 0 }; MOST]);
    let mut buffer = BUFFER.lock(cx, Deadline::NOW).expect("nobody has it");
    let mut input = PulseInput::new(SIGNAL, Pull::None, 0, 98_000);
    SIGNAL.output(false);

    let mut right = true;
    for us in [10, 100, 1000, 20_000, 97_000, 98_000] {
        play(cx, 1, us);
        let pulses = input.capture(cx, &mut *buffer, within(cx, 400));
        right &= is_right(cx, pulses, 1, us, 98_000);
        // The signal ended with a low pin, so nothing is in the way of the next one.
    }
    check(right, "single pulses from 10 us to 98 ms");
    drop(input);

    let mut input = PulseInput::new(SIGNAL, Pull::None, 1, 2000);
    SIGNAL.output(false);
    let most = MOST_PULSES as u32;
    play(cx, most, 20);
    let pulses = input.capture(cx, &mut *buffer, within(cx, 500));
    let right = is_right(cx, pulses, most, 20, 2000);
    check(right, "255 levels, each of another length");
    SIGNAL.set(false);

    // With this many, the end is the first half of the last word, and the hardware reports a full
    // memory although the signal is whole.
    play(cx, most - 1, 20);
    let pulses = input.capture(cx, &mut *buffer, within(cx, 500));
    let right = is_right(cx, pulses, most - 1, 20, 2000);
    check(right, "254 levels");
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
    let right = is_right(cx, pulses, 3, 100, 30_000);
    check(right, "the next signal is whole again");
    drop(input);

    // The second start is within a level, and then only one edge comes. The receiver then hands out a
    // length of the first signal again.
    let mut input = Receiver::new(SIGNAL, Pull::None, 0, 100);
    SIGNAL.output(false);
    let mut right = true;
    for _ in 0..20 {
        cx.sleep(Duration::from_millis(1));
        input.start();
        cpu::masked(|| {
            SIGNAL.set(true);
            wait_us(20);
            SIGNAL.set(false);
        });
        cx.sleep(Duration::from_millis(1));
        let first = input.take(&mut *buffer).map(<[_]>::len);
        cpu::masked(|| {
            SIGNAL.set(true);
            wait_us(5);
            input.start();
            wait_us(50);
            SIGNAL.set(false);
        });
        cx.sleep(Duration::from_millis(1));
        let second = input.take(&mut *buffer);
        if first != Ok(1) || second != Ok(&[]) {
            println!("{first:?} levels, and then {second:?}");
            right = false;
        }
    }
    check(right, "nothing of the last signal comes again");
    drop(input);
    too_long_beside_a_read(cx);
    SIGNAL.input(Pull::None);
    SECOND.input(Pull::None);
}
