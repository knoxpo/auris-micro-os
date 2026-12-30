//! Light sleep in the idle time: deadlines, the clock, wake locks, interrupts, pins, the supervisor and the
//! shell.
//!
//! `scripts/light_sleep_test.sh` runs it, asks its shell, and on a board compares its clock with that of the
//! computer. In the emulator, waiting takes the place of sleep, and the clock stands still as in sleep.
#![no_std]
#![no_main]

use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

use auris::{
    CheckIn, Deadline, Duration, Semaphore, Supervisor, ThreadCx,
    embedded_hal::pwm::SetDutyCycle,
    println,
    shell::{self, Access},
    sleep::{self, StaysAwake},
    wiring::ButtonEvent,
};
use auris_chip_esp32::{
    cpu,
    interrupt::Source,
    pin::{Edge, Pin, Pull},
    pwm::Pwm,
    reset::{self, Reset},
    second_timer, sleep as chip, timer,
    uart::{Config, Parity, Port},
};
use auris_kernel_esp32::{in_interrupt, uart::Uart};
use auris_runtime_esp32::interrupt::{self, Level};
use auris_start_esp32::{
    light::{asleep, wait_for_level},
    sleep::{count, locks as each_lock},
};

auris::board!();

const PRETENDED: bool = cfg!(feature = "pretended-sleep");
/// Nothing is connected to them.
const FREE: [Pin; 2] = [Pin::new(16).unwrap(), Pin::new(17).unwrap()];
/// The pin of the button in the board file.
const BUTTON: Pin = Pin::new(18).unwrap();
/// A deadline may be this late. In the emulator nothing takes time to wake, so there it shows mistakes in the
/// rules. For a chip it is a guess until one has shown more.
const LATE_US: u64 = if PRETENDED { 100 } else { 2_000 };

static HEART: CheckIn = CheckIn::new("heart", Duration::from_millis(500));
static SUPERVISOR: Supervisor = Supervisor::new(&[&HEART]);

#[auris::thread(priority = 6, stack = 2048)]
fn heart(cx: ThreadCx) -> ! {
    loop {
        if !HANGS.load(Relaxed) {
            HEART.check_in(&cx);
        }
        cx.sleep(Duration::from_millis(200));
    }
}

#[auris::thread(priority = 2, stack = shell::STACK)]
fn console(cx: ThreadCx) -> ! {
    const ACCESS: Access = Access::new("light-sleep-test", &[]);
    shell::over_cable(cx, &ACCESS, shell::commands![wait])
}

/// Takes longer than a command should
#[auris::command]
fn wait(cx: &ThreadCx, _out: &mut shell::Out) -> shell::Result {
    cx.sleep(Duration::from_millis(40_000));
    println!("the command ends");
    Ok(())
}

static HANGS: AtomicBool = AtomicBool::new(false);

/// One start for each mistake. Light sleep must not hide it from the supervisor, nor from its watchdog.
fn hang(cx: &ThreadCx) -> ! {
    let why = reset::reason();
    println!("     hang test, {why:?}");
    if why == Reset::RtcWatchdog {
        println!("hang tests done");
        loop {
            cx.sleep(Duration::from_millis(1_000));
        }
    }
    cx.sleep(Duration::from_millis(5_000));
    println!("     {} sleeps, and now it hangs", asleep().times);
    if why == Reset::Software {
        cx.sleep(Duration::from_millis(1_000));
        cpu::masked(|| {
            loop {
                core::hint::spin_loop();
            }
        });
    }
    HANGS.store(true, Relaxed);
    loop {
        cx.sleep(Duration::from_millis(1_000));
    }
}

static FAILED: AtomicBool = AtomicBool::new(false);

fn check(passed: bool, name: &str) {
    println!("{} {name}", if passed { "pass" } else { "FAIL" });
    if !passed {
        FAILED.store(true, Relaxed);
    }
}

/// Microseconds that `ticks` of the slow clock take, by a count of its own.
fn micros(ticks: u64) -> u64 {
    count().expect("the slow clock runs").micros(ticks)
}

/// A count that is over leaves its number and its ready bit behind. The next one must not take those for its own.
fn counts() {
    let [whole, half, again] = [1024, 512, 1024].map(|ticks| chip::count(ticks).unwrap_or(0));
    println!("     1024 ticks are {whole} and {again} cycles of the crystal, and 512 are {half}");
    let agree = |a: u32, b: u32| a != 0 && a.abs_diff(b) < a / 50;
    check(
        agree(whole, half * 2) && agree(again, half * 2),
        "half as many ticks take half as long, so each count is a new one",
    );
}

/// Many waits of different lengths. None may end early, none late, and the clock has to agree with the one
/// that goes on in sleep.
fn deadlines(cx: &ThreadCx) {
    let before = asleep();
    let (ticks, start) = (chip::ticks(), timer::now());
    let (mut early, mut latest) = (0, 0);
    let mut random = 0x2545_F491u32;
    for _ in 0..60 {
        random ^= random << 13;
        random ^= random >> 17;
        random ^= random << 5;
        let length = u64::from(1_000 + random % 250_000);
        let until = timer::now() + length;
        cx.sleep(Duration::from_micros(length));
        let now = timer::now();
        early += u32::from(now < until);
        latest = latest.max(now.saturating_sub(until));
    }
    let (ticks, took) = (chip::ticks() - ticks, timer::now() - start);
    let now = asleep();
    let slept = now.slept - before.slept;
    println!(
        "     {} sleeps, {} ms of {} ms, at most {latest} us late, {} us before a deadline",
        now.times - before.times,
        slept / 1000,
        took / 1000,
        now.margin.micros()
    );
    check(early == 0, "no wait ended early");
    check(latest < LATE_US, "no wait ended too late");
    check(slept * 10 > took * 7, "it slept most of the time");
    let expected = micros(ticks);
    let off = took.abs_diff(expected) * 1_000_000 / expected;
    println!("     {took} us by the clock, {expected} us by the slow one, {off} in a million off");
    // The slow clock of a real chip runs faster while it cools down in its first sleeps: 5,270 in a million within
    // these 7 seconds. The computer compares over a longer time.
    check(
        off < if PRETENDED { 500 } else { 10_000 },
        "the clock agrees with the slow one",
    );
}

fn locks(cx: &ThreadCx) {
    sleep::wake_in(Duration::from_millis(1_000));
    // The console and the heart may be awake in between, but nothing sleeps while a lock is held.
    let first = sleep::stay_awake("first", Duration::from_millis(60_000));
    let second = sleep::stay_awake("second", Duration::from_millis(100));
    let before = asleep().times;
    cx.sleep(Duration::from_millis(400));
    drop(second);
    cx.sleep(Duration::from_millis(400));
    check(asleep().times == before, "no sleep while a lock is held");
    let why = sleep::deep(cx).unwrap_err();
    println!("     {why:?}");
    check(
        why == StaysAwake::Lock("first"),
        "no deep sleep either, and it says the name",
    );
    drop(first);
    cx.sleep(Duration::from_millis(400));
    check(asleep().times > before, "it sleeps after the last lock");
}

/// Light sleep would lose what a UART receives, and stop a PWM output in the middle of a period.
fn drivers(cx: &ThreadCx) {
    let sleeps = || {
        let before = asleep().times;
        cx.sleep(Duration::from_millis(400));
        asleep().times > before
    };
    let is_named = |wanted| {
        let mut found = false;
        each_lock(&mut |name, _, _| found |= name == wanted);
        found
    };
    let config = const { Config::new(9600, Parity::None, 1) };
    let port = Uart::new(Port::One, None, Some(FREE[0]), config).expect("nobody else has it");
    let named = is_named("uart");
    check(named && !sleeps(), "no sleep while a UART receives");
    drop(port);
    check(!is_named("uart") && sleeps(), "it sleeps without the UART");
    let port = Uart::new(Port::One, Some(FREE[0]), None, config).expect("it was given back");
    check(
        !is_named("uart") && sleeps(),
        "it sleeps beside a UART that only sends, and has nothing to send",
    );
    drop(port);

    let mut pwm = Pwm::new(FREE[1], 0, 0, 1_000, false);
    check(
        !is_named("pwm") && sleeps(),
        "it sleeps beside a PWM output that is off",
    );
    let _ = pwm.set_duty_cycle_percent(50);
    let named = is_named("pwm");
    check(named && !sleeps(), "no sleep while a PWM output is on");
    drop(pwm);
    check(
        !is_named("pwm") && sleeps(),
        "it sleeps without the PWM output",
    );

    if PRETENDED {
        println!("skip a pin that watches for edges: the emulator has no interrupts of pins");
        return;
    }
    FREE[1].watch(Some(Edge::Both));
    let named = is_named("edges");
    check(named && !sleeps(), "no sleep while a pin watches for edges");
    FREE[1].watch(None);
    check(
        !is_named("edges") && sleeps(),
        "it sleeps without the edges",
    );
}

static ARRIVED: Semaphore = Semaphore::new(0);

fn on_alarm() {
    second_timer::set_alarm(u64::MAX);
    // SAFETY: this is the handler of an interrupt of level 1.
    let _ = unsafe { in_interrupt(|cx| ARRIVED.release_from_isr(cx)) };
}

/// An interrupt that comes in the middle of a sleep. On a chip, this timer stands still in sleep, and only a
/// pin can do it.
fn interrupts(cx: &ThreadCx) {
    if !PRETENDED {
        println!("skip an interrupt of another timer: it stands still in light sleep");
        return;
    }
    second_timer::start();
    interrupt::connect(Source::SECOND_TIMER, Level::One, on_alarm);
    let before = asleep().by_pins;
    let mut most = 0;
    for turn in 1..=20 {
        let due = second_timer::now() + turn * 7_301;
        second_timer::set_alarm(due);
        let limit = Deadline::at(cx.now() + Duration::from_millis(1_000));
        let came = ARRIVED.acquire(cx, limit).is_ok();
        let late = second_timer::now().saturating_sub(due);
        most = most.max(if came { late } else { u64::MAX });
    }
    println!("     at most {most} us until the thread went on");
    check(most < LATE_US, "an interrupt ends a sleep at once");
    check(asleep().by_pins > before, "and it was asleep then");
}

/// Changes the resistor of the pin, as somebody who presses the button.
static PRESS: Semaphore = Semaphore::new(0);
#[auris::thread(priority = 4, stack = 2048)]
fn finger(cx: ThreadCx) -> ! {
    loop {
        let _ = PRESS.acquire(&cx, Deadline::NEVER);
        cx.sleep(Duration::from_millis(150));
        BUTTON.set_pull(Pull::Down);
        cx.sleep(Duration::from_millis(150));
        BUTTON.set_pull(Pull::Up);
    }
}

fn pins(cx: &ThreadCx, board: &mut board::Board) {
    let within = |ms| Deadline::at(cx.now() + Duration::from_millis(ms));
    let level = BUTTON.read();
    let start = timer::now();
    let there = wait_for_level(cx, BUTTON, level, within(100)).is_ok();
    let took = timer::now() - start;
    let sleeps = asleep().times;
    let other = wait_for_level(cx, BUTTON, !level, within(100)).is_err();
    if PRETENDED && !there {
        println!("skip a pin with a level: the emulator has no interrupts of pins");
    } else {
        check(
            there && took < 2_000,
            "a level that is there already ends the wait at once",
        );
    }
    check(other, "a level that does not come ends with the deadline");
    check(asleep().times > sleeps, "and the device sleeps meanwhile");
    if PRETENDED {
        println!("skip a button: the emulator has no resistors at pins");
        return;
    }
    // Until it was free for long enough.
    let _ = board.button.next(cx, within(200));
    let sleeps = asleep().times;
    PRESS.release(cx);
    let pressed = board.button.next(cx, within(1_000));
    let released = board.button.next(cx, within(1_000));
    println!("     {pressed:?}, {released:?}");
    check(
        pressed == Ok(ButtonEvent::Pressed) && released == Ok(ButtonEvent::Released),
        "a button is pressed and released",
    );
    check(asleep().times > sleeps, "and the device sleeps before");
}

#[auris::main(priority = 5, stack = 8192, threads = [heart, console, finger], supervisor = SUPERVISOR)]
fn test(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    board.stays.set(true);
    if cfg!(feature = "hang") {
        hang(&cx);
    }
    println!("     light sleep test, {} us after the start", timer::now());
    counts();
    deadlines(&cx);
    locks(&cx);
    drivers(&cx);
    interrupts(&cx);
    pins(&cx, &mut board);
    check(board.stays.is_on(), "the light is on all the time");
    println!(
        "light sleep tests done, {}",
        if FAILED.load(Relaxed) {
            "FAILED"
        } else {
            "all passed"
        }
    );
    let every = Duration::from_millis(if cfg!(feature = "night") {
        60_000
    } else {
        5_000
    });
    let mut next = cx.now();
    loop {
        next += every;
        cx.sleep_until(next);
        let now = asleep();
        println!(
            "clock {} us, {} sleeps, {} by pins, {} ms, at most {} us late, slow clock {}",
            timer::now(),
            now.times,
            now.by_pins,
            now.slept / 1000,
            now.latest,
            chip::ticks()
        );
    }
}
