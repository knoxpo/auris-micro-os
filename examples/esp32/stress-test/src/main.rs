//! Stress test: 31 threads do random but repeatable work with everything the kernel has, and a
//! second timer checks that nobody is overdue. `scripts/stress.sh` runs it and judges the result.
//!
//! After a reset by its pin, the board waits a moment for `run <seconds> <seed> <fault>`. Without
//! that it runs for a minute. Every 10 seconds it prints a line with totals since the start, so a
//! lost line loses nothing. Any other reset means that the last run failed, and then the board
//! only says why, again and again.
#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]

mod faults;
mod watch;
mod work;

use core::{
    arch::asm,
    fmt::Write,
    panic::PanicInfo,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use auris_chip_esp32::{
    interrupt::Source,
    reset::{self, Reset},
    serial, timer, watchdog,
};
use auris_crash::Text;
use auris_kernel::*;
use auris_runtime_esp32::{
    interrupt::{self, Level},
    println,
};

use watch::{Doing, Kind, Me, Random, fail, raise_to};
use work::{CONTROL, STATUS, TASKS};

auris_runtime_esp32::entry!(main);

/// The lower half of the clock starts again at zero 20 seconds after the start.
const START: u64 = (1 << 32) - 20_000_000;
const STATUS_EVERY: u32 = 10_000_000;
/// The least that must be left of every stack, in bytes.
const LEAST_FREE: u32 = 512;
const BUILD: &str = match option_env!("AURIS_BUILD_ID") {
    Some(id) => id,
    None => "unknown",
};

static SECONDS: AtomicU32 = AtomicU32::new(60);
/// The least that was left of any thread's stack so far, and of the stack for handlers.
static THREAD_FREE: AtomicU32 = AtomicU32::new(u32::MAX);
static HANDLER_FREE: AtomicU32 = AtomicU32::new(u32::MAX);
/// The sum of the choices in the first epochs, which only depends on the seed.
static FIRST_CHOICES: AtomicU32 = AtomicU32::new(0);
const FIRST_EPOCHS: u32 = 8;
static END: Semaphore = Semaphore::new(0);

/// The message of a panic, for the next start. This memory keeps its content through a reset.
#[unsafe(link_section = ".rtc_slow.stress")]
static mut LAST_WORDS: [u8; 160] = [0; 160];

fn set_last_words(words: &Text<160>) {
    // SAFETY: only called before the kernel starts, or by a panic, when nothing else runs.
    unsafe { (&raw mut LAST_WORDS).write_volatile(*words.bytes()) };
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    // SAFETY: masks everything, for good. A second panic in here ends in the watchdog.
    unsafe { asm!("rsil {0}, 5", out(reg) _) };
    let mut words = Text::EMPTY;
    let _ = write!(words, "{}", info.message());
    set_last_words(&words);
    auris_runtime_esp32::on_panic(info)
}

/// Prints a line that ends in a checksum over all of it.
fn say(line: &Text<512>) {
    let sum = line.as_str().bytes().fold(0x811C_9DC5u32, |sum, byte| {
        (sum ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    println!("{} sum={sum:08x}", line.as_str());
}

fn totals(line: &mut Text<512>, number: u32, up: Duration) {
    let sum = |n: &[AtomicU32]| n.iter().map(|n| n.load(Relaxed)).sum::<u32>();
    let ticks = watch::TICKS.load(Relaxed).max(1);
    let _ = write!(
        line,
        " build={BUILD} seed={} line={number} up={} epoch={} waits={} timeouts={} interrupts={} \
         merged={} starts={} urgent={} masked={} peer={} free={} handlerfree={} window={} \
         idle={} first={:08x}",
        work::SEED.load(Relaxed),
        up.as_micros() / 1000,
        work::EPOCH.load(Relaxed),
        TASKS.iter().map(|t| t.waits.load(Relaxed)).sum::<u32>(),
        work::TIMEOUTS.load(Relaxed),
        sum(&work::RAISED),
        work::MERGED.load(Relaxed),
        work::STARTS.load(Relaxed),
        TASKS[0].worst.load(Relaxed),
        watch::LATEST_TICK.load(Relaxed),
        watch::LONGEST_PEER.load(Relaxed),
        THREAD_FREE.load(Relaxed),
        HANDLER_FREE.load(Relaxed),
        LONGEST_WINDOW.load(Relaxed),
        u64::from(watch::IDLE_TICKS.load(Relaxed)) * 100 / u64::from(ticks),
        FIRST_CHOICES.load(Relaxed),
    );
}
static LONGEST_WINDOW: AtomicU32 = AtomicU32::new(0);

fn me(cx: &ThreadCx, task: usize) -> Me<'_> {
    Me {
        cx,
        task: &TASKS[task],
        epoch: 0,
        random: Random::new(0, 0, 0),
        choices: 0,
    }
}

/// Runs one epoch after the other until the time is up.
fn control(cx: &ThreadCx) -> ! {
    let mut me = me(cx, CONTROL);
    let idle = (0..MAX_THREADS).find(|&i| info(i).is_some_and(|t| t.name == "idle"));
    watch::IDLE.store(idle.unwrap() as u32, Relaxed);
    let end = Instant::from_micros(START)
        + Duration::from_millis(u64::from(SECONDS.load(Relaxed)) * 1000);
    let mut ended = false;
    // It goes on after the end, because whoever waits for the next epoch would be overdue.
    loop {
        work::epoch(&mut me);
        if me.epoch == FIRST_EPOCHS {
            FIRST_CHOICES.store(work::CHOICES.load(Relaxed), Relaxed);
        }
        check_stacks(cx);
        if cx.now() >= end && !ended {
            ended = true;
            END.release(cx);
        }
    }
}

fn check_stacks(cx: &ThreadCx) {
    for thread in (0..MAX_THREADS).filter_map(info) {
        let free = (thread.stack_size - thread.stack_used) as u32;
        THREAD_FREE.fetch_min(free, Relaxed);
        if free < LEAST_FREE {
            fail(Kind::Stack, thread.name, (), free, LEAST_FREE);
        }
    }
    let free = work::CHILD_FREE.load(Relaxed);
    THREAD_FREE.fetch_min(free, Relaxed);
    if free < LEAST_FREE {
        fail(Kind::Stack, "child", (), free, LEAST_FREE);
    }
    let free = interrupt::stack_unused() as u32;
    HANDLER_FREE.fetch_min(free, Relaxed);
    if free < LEAST_FREE {
        fail(Kind::Stack, "handlers", (), free, LEAST_FREE);
    }
    raise_to(&LONGEST_WINDOW, longest_flash_window(cx).as_micros() as u32);
}

fn status(cx: &ThreadCx) -> ! {
    let me = me(cx, STATUS);
    let start = Instant::from_micros(START);
    let mut number = 0;
    let mut ended = None;
    loop {
        let every = if ended.is_some() {
            STATUS_EVERY / 2
        } else {
            STATUS_EVERY
        };
        let end = me.timed(Doing::Epoch, every, |d| END.acquire(cx, d).ok());
        number += 1;
        // Before the line, because nobody listens after the final one. It takes 70 ms, so the time
        // comes after it.
        if number % 6 == 0 || end.is_some() {
            for task in &TASKS {
                let worst = task.worst.load(Relaxed);
                // Some threads only wait for others, which has a limit of its own.
                if worst > 0 {
                    println!("worst {}: {worst} of {} us", task.name, task.limit);
                }
            }
        }
        let now = cx.now();
        if end.is_some() {
            ended = Some(now);
        }
        let mut line = Text::EMPTY;
        let _ = line.write_str(match (ended, faults::WANTED.load(Relaxed)) {
            (None, _) => "status",
            (Some(_), 0) => "result pass",
            (Some(_), _) => "result FAIL why=\"the fault was not noticed\"",
        });
        totals(&mut line, number, ended.unwrap_or(now) - start);
        say(&line);
    }
}

extern "C" fn thread(number: usize) -> ! {
    // SAFETY: the entry function of a thread.
    let cx = unsafe { ThreadCx::new() };
    match number {
        CONTROL => control(&cx),
        STATUS => status(&cx),
        _ => work::worker(&cx, number),
    }
}

fn wait_us(us: u64) {
    let end = timer::now() + us;
    while timer::now() < end {}
}

/// Reads `run <seconds> <seed> <fault>`. Nothing within 3 seconds means a minute without a fault.
fn command() -> [u32; 3] {
    interrupt::connect(Source::SERIAL, Level::One, serial::on_interrupt);
    serial::start();
    println!("stress ready, build={BUILD}");
    let mut line = Text::<64>::EMPTY;
    let end = timer::now() + 3_000_000;
    while timer::now() < end {
        match serial::read() {
            Some(b'\n') => {
                let mut numbers = line.as_str().split(' ').skip(1).map(str::parse);
                let mut next = || numbers.next()?.ok();
                if let (Some(a), Some(b), Some(c)) = (next(), next(), next()) {
                    return [a, b, c];
                }
                line = Text::EMPTY;
            }
            Some(byte) => {
                let _ = line.write_char(byte.into());
            }
            None => {}
        }
    }
    [60, 1, 0]
}

/// Says why the last run failed, until somebody presses the reset button.
fn explain(reason: Reset) -> ! {
    watchdog::stop();
    // SAFETY: any content is valid, and nothing else runs.
    let words = Text::<160>::from_bytes(&unsafe { (&raw const LAST_WORDS).read_volatile() });
    loop {
        let mut line = Text::EMPTY;
        let _ = write!(line, "result FAIL why=\"{}\"", words.as_str());
        let _ = write!(line, " build={BUILD} reset={reason:?}");
        say(&line);
        wait_us(5_000_000);
    }
}

fn main() -> ! {
    let reason = reset::reason();
    if reason != Reset::PowerOn {
        explain(reason);
    }
    set_last_words(&Text::new("no message"));
    let [seconds, seed, fault] = command();
    let fault = fault.min(faults::COUNT);
    println!("stress start, build={BUILD} seconds={seconds} seed={seed} fault={fault}");
    SECONDS.store(seconds, Relaxed);
    work::SEED.store(seed, Relaxed);
    faults::WANTED.store(fault, Relaxed);

    static STACKS: [Stack<2560>; TASKS.len()] = [const { Stack::new() }; TASKS.len()];
    for (number, (task, stack)) in TASKS.iter().zip(&STACKS).enumerate() {
        // SAFETY: each stack is a static that only this thread gets, because this runs once. The
        // kernel has not started, and neither have the interrupts that use the ids.
        unsafe {
            let id = spawn_raw(
                task.name,
                Priority::new(task.priority),
                (&raw const *stack).cast_mut().cast(),
                size_of_val(stack),
                thread,
                number,
            );
            work::set_id(number, id.unwrap());
        }
    }
    work::connect_handlers();
    // SAFETY: nothing has a deadline yet.
    unsafe { timer::set(START) };
    watch::start(seed);
    start(&[])
}
