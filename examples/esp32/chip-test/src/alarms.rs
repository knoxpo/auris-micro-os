//! Alarms that are due already, just now, or a few microseconds from now, on both timers, while
//! another interrupt gets in between at any moment. Each has to come exactly once, and not early.
//!
//! Alarms that are ages away must not come at all.
//!
//! An alarm that never comes only costs [`LIMIT`], so losing one does not stop the test.

use core::{
    arch::asm,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use auris_chip_esp32::{cpu, interrupt::Source, reg, second_timer, timer};
use auris_runtime_esp32::{
    interrupt::{self, Level},
    println,
};

use crate::{check, tick, wait_us};

const ROUNDS: u32 = 20_000;
/// How long to wait for an alarm, in microseconds.
const LIMIT: u64 = 200;
/// So many are enough to know. Then the test ends early, before the watchdog of the bootloader.
const TOO_MANY: u32 = 100;
/// The processor's own timer 1, which interrupts at level 3.
const BETWEEN: usize = 15;

static COUNT: AtomicU32 = AtomicU32::new(0);
static LATE: AtomicU32 = AtomicU32::new(0);
static DUE: AtomicU32 = AtomicU32::new(0);

fn on_second() {
    // Also ends the interrupt.
    second_timer::set_alarm(u64::MAX);
    let late = (second_timer::now() as u32).wrapping_sub(DUE.load(Relaxed));
    LATE.store(late, Relaxed);
    COUNT.fetch_add(1, Relaxed);
}

fn random(below: u32) -> u32 {
    static LAST: AtomicU32 = AtomicU32::new(1);
    let mut next = LAST.load(Relaxed);
    next ^= next << 13;
    next ^= next >> 17;
    next ^= next << 5;
    LAST.store(next, Relaxed);
    (next >> 8) % below
}

fn work(cycles: u32) {
    let from = cpu::cycles();
    while cpu::cycles().wrapping_sub(from) < cycles {}
}

/// How long the interrupt in between works, in cycles.
static WORK: AtomicU32 = AtomicU32::new(0);

fn interrupt_after(cycles: u32) {
    let at = cpu::cycles().wrapping_add(cycles);
    // SAFETY: only this module uses the timer. This also ends its interrupt.
    unsafe { asm!("wsr.ccompare1 {0}", "rsync", in(reg) at) };
}
fn on_between() {
    // Not again for seconds, unless somebody asks.
    interrupt_after(1 << 31);
    work(WORK.load(Relaxed));
}

struct Clock {
    name: &'static str,
    now: fn() -> u64,
    set: fn(u64),
    /// How many alarms came, and how late the last one was.
    seen: fn() -> (u32, u32),
}

pub fn run() {
    second_timer::start();
    interrupt::connect(Source::SECOND_TIMER, Level::One, on_second);
    interrupt::set_handler(BETWEEN, on_between);
    interrupt_after(1 << 31);
    interrupt::enable(1 << BETWEEN);
    tick::start(0);
    let first = Clock {
        name: "each alarm in the past, now or soon comes once",
        now: timer::now,
        set: tick::expect,
        seen: tick::seen,
    };
    let second = Clock {
        name: "the same with the second timer",
        now: second_timer::now,
        set: |at| {
            cpu::masked(|| {
                DUE.store(at as u32, Relaxed);
                second_timer::set_alarm(at);
            });
        },
        seen: || (COUNT.load(Relaxed), LATE.load(Relaxed)),
    };
    test(&first);
    test(&second);
    far(&first, "an alarm that is ages away does not come");
    far(&second, "the same with the second timer, ages away");
    far_in_timer();
    interrupt::disable(1 << BETWEEN);
    tick::stop();
    println!("setting an alarm takes {} cycles", cost());
}

/// From 142 years after a reset to the last moment there is, and what a comparison by wrapping
/// difference would take for the past.
const AGES: [u64; 7] = [
    1 << 52,
    1 << 55,
    1 << 62,
    i64::MAX as u64,
    (1 << 63) + (1 << 40),
    u64::MAX - 1,
    u64::MAX,
];

fn far(clock: &Clock, name: &str) {
    let mut came = 0;
    for at in AGES {
        let before = (clock.seen)().0;
        (clock.set)(at);
        wait_us(LIMIT);
        (clock.set)(u64::MAX);
        came += u32::from((clock.seen)().0 != before);
    }
    println!("of {} alarms ages away {came} came", AGES.len());
    check(came == 0, name);
}

/// What the timer itself does with such times, which `set_alarm` never gives it. The manual does
/// not say it, so this only shows it and is no test.
fn far_in_timer() {
    const CONFIG: usize = 0x3FF5_F024;
    const ALARM_LOW: usize = 0x3FF5_F034;
    const ALARM_HIGH: usize = 0x3FF5_F038;
    const ALARM: u32 = 1 << 10;
    for at in AGES {
        let before = COUNT.load(Relaxed);
        second_timer::set_alarm(u64::MAX);
        // SAFETY: only this test uses the second timer, and its alarm is off. The handler switches
        // the alarm off again, so it comes at most once.
        cpu::masked(|| unsafe {
            reg::write(ALARM_LOW, at as u32);
            reg::write(ALARM_HIGH, (at >> 32) as u32);
            reg::write(CONFIG, reg::read(CONFIG) | ALARM);
        });
        wait_us(LIMIT);
        second_timer::set_alarm(u64::MAX);
        let came = COUNT.load(Relaxed) != before;
        let what = if came { "at once" } else { "not at once" };
        println!("the timer itself raises an alarm at {at:#018x} {what}");
    }
}

/// The kernel sets an alarm in most thread switches, so this matters.
fn cost() -> u32 {
    const TIMES: u32 = 1_000;
    let far = timer::now() + 1_000_000_000;
    let cost = cpu::masked(|| {
        let from = cpu::cycles();
        for _ in 0..TIMES {
            timer::set_alarm(far);
        }
        cpu::cycles().wrapping_sub(from) / TIMES
    });
    tick::stop();
    cost
}

fn test(clock: &Clock) {
    let (mut rounds, mut lost, mut twice, mut early, mut latest) = (0, 0, 0, 0, 0);
    while rounds < ROUNDS && lost < TOO_MANY {
        rounds += 1;
        WORK.store(random(720), Relaxed);
        interrupt_after(50 + random(1_500));
        work(random(1_000));
        let before = (clock.seen)().0;
        let now = (clock.now)();
        let at = match random(16) {
            0 => 0,
            1 => now.saturating_sub(1 << 32),
            2 => now,
            _ => (now + u64::from(random(16))).saturating_sub(4),
        };
        (clock.set)(at);
        while (clock.seen)().0 == before && (clock.now)() < now + LIMIT {}
        // Long enough for a second one.
        wait_us(3);
        let (count, late) = (clock.seen)();
        match count.wrapping_sub(before) {
            0 => {
                lost += 1;
                (clock.set)(u64::MAX);
            }
            1 if (late as i32) < 0 => early += 1,
            // Nobody can be in time for one that was over.
            1 if at >= now => latest = latest.max(late),
            1 => {}
            _ => twice += 1,
        }
    }
    println!(
        "of {rounds} alarms {lost} never came, {twice} came twice, {early} came early. \
         The latest came after {latest} us"
    );
    check((lost, twice, early) == (0, 0, 0) && latest < 50, clock.name);
}
