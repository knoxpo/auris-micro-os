//! Stops threads on purpose, one per start, and reads after each reset what the supervisor left:
//!
//! `scripts/run.sh supervisor-test 60 "supervisor tests done"`
//!
//! A thread stops checking in. A loop at the highest priority keeps the others from running. A
//! thread masks all interrupts and hangs, so that the supervisor itself stops too, and only the
//! hardware watchdog is left. It writes nothing but crash records, which replace the oldest ones.
#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]

use core::{
    arch::asm,
    sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
};

use auris::{
    CheckIn, CrashKind, CrashRecord, Deadline, Duration, Priority, Semaphore, Stack, Supervisor,
    Thread, ThreadCx, crash_record, println,
};
use auris_chip_esp32::{
    console::Console,
    reset::{self, Reset},
};

const LIMIT: Duration = Duration::from_millis(1000);
static WORKER_ALIVE: CheckIn = CheckIn::new("worker", LIMIT);
static TEST_ALIVE: CheckIn = CheckIn::new("test", Duration::from_millis(20_000));
static SUPERVISOR: Supervisor = Supervisor::new(&[&WORKER_ALIVE, &TEST_ALIVE]);

macro_rules! thread {
    ($thread:ident, $name:literal, $priority:expr, $entry:path) => {
        static $thread: Thread = {
            static STACK: Stack<4096> = Stack::new();
            Thread::new($name, $priority, &STACK, $entry)
        };
    };
}
thread!(WORKER, "worker", Priority::new(5), worker);
thread!(TEST, "test", Priority::new(6), test);
thread!(LOOP, "loop", Priority::MAX, busy_loop);
thread!(HANG, "hang", Priority::new(7), hang);
auris::app!(WORKER, TEST, LOOP, HANG; supervisor = SUPERVISOR);

static WORKER_STOPS: AtomicBool = AtomicBool::new(false);
static LOOP_STARTS: Semaphore = Semaphore::new(0);
static HANG_STARTS: Semaphore = Semaphore::new(0);

/// What a reset has to leave alone.
#[repr(C)]
struct Kept {
    starts: AtomicU32,
    /// The number of the last record that was there before the test.
    records: AtomicU32,
    failed: AtomicU32,
}
#[unsafe(link_section = ".rtc_slow.supervisor_test")]
static KEPT: Kept = Kept {
    starts: AtomicU32::new(0),
    records: AtomicU32::new(0),
    failed: AtomicU32::new(0),
};

fn worker(cx: ThreadCx) -> ! {
    loop {
        if !WORKER_STOPS.load(Relaxed) {
            WORKER_ALIVE.check_in(&cx);
        }
        // No other time in this test is a multiple of it. The emulator loses an alarm that is set for
        // a moment ago, as it happens if two threads wake up together.
        cx.sleep(Duration::from_millis(230));
    }
}

fn busy_loop(cx: ThreadCx) -> ! {
    let _ = LOOP_STARTS.acquire(&cx, Deadline::NEVER);
    loop {
        core::hint::spin_loop();
    }
}

fn hang(cx: ThreadCx) -> ! {
    let _ = HANG_STARTS.acquire(&cx, Deadline::NEVER);
    // SAFETY: masks all interrupts to hang for good, which is the point.
    unsafe { asm!("rsil {0}, 5", out(reg) _) };
    loop {
        core::hint::spin_loop();
    }
}

fn check(passed: bool, name: &str) {
    println!("{} {name}", if passed { "pass" } else { "FAIL" });
    if !passed {
        KEPT.failed.store(1, Relaxed);
    }
}

fn test(cx: ThreadCx) -> ! {
    TEST_ALIVE.check_in(&cx);
    let latest = crash_record(&cx, 0);
    if reset::reason() == Reset::PowerOn {
        KEPT.starts.store(0, Relaxed);
        KEPT.failed.store(0, Relaxed);
        KEPT.records
            .store(latest.map_or(0, |r| r.sequence), Relaxed);
    }
    let start = KEPT.starts.fetch_add(1, Relaxed);
    println!("start {start}, after {:?}", reset::reason());
    let emulated = reset::emulated();
    if start > 0 {
        let new = latest.is_some_and(|r| r.sequence == KEPT.records.load(Relaxed) + start);
        check(new, "one more record");
    }
    // Runs for 5 seconds before the first one, which the hardware watchdog alone would not allow.
    let late = |r: CrashRecord, from: u64| {
        r.kind == CrashKind::Deadline
            && r.thread.as_str() == "worker"
            && r.message.as_str() == "no check-in for 1000 ms"
            && (from..from + 2_000_000).contains(&r.uptime_us)
            && r.stack.size == 4096
            && r.stack.used > 0
            && r.fullest.1.size > 0
            && r.address.is_none()
    };
    match start {
        0 => {
            cx.sleep(Duration::from_millis(5000));
            check(true, "threads that check in keep the device running");
            restarting();
            WORKER_STOPS.store(true, Relaxed);
        }
        1 => {
            check(
                latest.is_some_and(|r| late(r, 5_500_000)),
                "a thread that stops checking in",
            );
            restarting();
            LOOP_STARTS.release(&cx);
        }
        2 => {
            check(
                latest.is_some_and(|r| late(r, 800_000)),
                "a loop at the highest priority",
            );
            if !emulated {
                cx.sleep(Duration::from_millis(1500));
                restarting();
                HANG_STARTS.release(&cx);
                cx.sleep(LIMIT);
                check(false, "the thread hangs");
            }
        }
        3 => {
            let hung = |r: CrashRecord| {
                r.kind == CrashKind::Watchdog
                    && r.thread.as_str() == "hang"
                    && r.message.as_str() == "no sign of life"
                    // The last time that the supervisor ran.
                    && (500_000..3_000_000).contains(&r.uptime_us)
            };
            check(
                reset::reason() == Reset::RtcWatchdog && latest.is_some_and(hung),
                "a hang with all interrupts masked",
            );
        }
        _ => check(false, "no other start"),
    }
    if let Some(record) = latest {
        println!("     {record:?}");
    }
    if start < 2 {
        // The supervisor resets the chip now.
        cx.sleep(Duration::from_millis(10_000));
        check(false, "the supervisor resets the chip");
    }
    let failed = KEPT.failed.load(Relaxed) != 0;
    if emulated {
        println!("skip a hang with all interrupts masked: the emulator has no RTC watchdog");
    }
    println!(
        "supervisor tests done, {}",
        match (failed, emulated) {
            (true, _) => "FAILED",
            (false, true) => "1 skipped, the others passed",
            (false, false) => "all passed",
        }
    );
    loop {
        TEST_ALIVE.check_in(&cx);
        cx.sleep(LIMIT);
    }
}

/// For the log. The next reset is part of the test.
fn restarting() {
    println!("     restarting");
    Console::flush();
}
