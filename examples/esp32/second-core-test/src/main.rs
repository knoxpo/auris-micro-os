//! Core 1: starts it, parks it while flash is written, and lets it fail in several ways, one for each restart.
//! Nothing has to be wired to the board. In the emulator, and on the board, where it erases the reserved 4 KiB of
//! the flash layout and all crash records:
//!
//! ```text
//! scripts/emulator.sh second-core-test 300 "second core tests done"
//! scripts/run.sh second-core-test 300 "second core tests done"
//! ```
//!
//! The emulator runs the cores in turns, and it does not mind a core that reads flash while it is written. So
//! there it shows that the steps are right, and not that the chip works with them.
#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]

use core::{
    arch::asm,
    hint::black_box,
    panic::PanicInfo,
    sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
};

use auris_boot::Flash;
use auris_chip_esp32::{
    TEST_SECTOR,
    console::Console,
    cpu,
    flash::RomFlash,
    reset::{self, Reset},
    timer, watchdog,
};
use auris_crash::{Kind, Record};
use auris_kernel::*;
use auris_kernel_esp32::{
    crash::{self, AREA},
    flash::WindowedFlash,
    second_core::{self, SecondCoreCx, SecondCoreStack},
};
use auris_runtime_esp32::println;

mod mistakes;

auris_runtime_esp32::entry!(main);

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    crash::on_panic(info)
}

/// What core 1 does next. The numbers go through [`ORDER`].
#[derive(Clone, Copy, PartialEq)]
#[repr(u32)]
enum Order {
    /// Calculates with code in flash, and counts in [`BEAT`].
    Beat,
    Count,
    ReadClock,
    Panic,
    ReadNull,
    CallKernel,
    CallDriver,
    Overflow,
    MaskAll,
    Restart,
    PanicAt,
}
static ORDER: AtomicU32 = AtomicU32::new(Order::Beat as u32);
/// Counts what core 1 has done of an order that ends.
static DONE: AtomicU32 = AtomicU32::new(0);
static BEAT: AtomicU32 = AtomicU32::new(0);
static WRONG: AtomicU32 = AtomicU32::new(0);
static WHO: AtomicU32 = AtomicU32::new(0);
static SUM: AtomicU32 = AtomicU32::new(0);
/// Both cores panic when the lower half of the clock gets here.
static PANIC_AT: AtomicU32 = AtomicU32::new(0);
static FREE: Semaphore = Semaphore::new(1);

const ADDS: u32 = 100_000;
const READS: u32 = 50_000;
const LIMIT: Duration = Duration::from_millis(20_000);

static STACK_1: SecondCoreStack<4096> = SecondCoreStack::new();

/// Runs on core 1, straight from flash.
fn work(cx: SecondCoreCx) -> ! {
    WHO.store(cpu::number() as u32 + 1, SeqCst);
    let wanted = mix(7);
    let is = |order: Order| ORDER.load(SeqCst) == order as u32;
    let done = || {
        ORDER.store(Order::Beat as u32, SeqCst);
        DONE.fetch_add(1, SeqCst);
    };
    loop {
        if mix(7) != wanted {
            WRONG.fetch_add(1, SeqCst);
        }
        BEAT.fetch_add(1, SeqCst);
        if is(Order::Count) {
            add();
            done();
        } else if is(Order::ReadClock) {
            let mut last = cx.now();
            for _ in 0..READS {
                let now = cx.now();
                if now < last || (now - last).as_micros() > 1_000_000 {
                    WRONG.fetch_add(1, SeqCst);
                }
                last = now;
            }
            done();
        } else if is(Order::Panic) {
            panic!("core 1 on purpose, {}", black_box(2));
        } else if is(Order::ReadNull) {
            // SAFETY: nothing is at this address, so the processor reports the read.
            let nothing = unsafe { black_box(4 as *const u32).read_volatile() };
            unreachable!("read {nothing}");
        } else if is(Order::CallKernel) {
            FREE.try_acquire();
            unreachable!("the kernel took a call from core 1");
        } else if is(Order::CallDriver) {
            Console::send_together(b"x");
            unreachable!("a driver took a call from core 1");
        } else if is(Order::Overflow) {
            deeper(0);
            unreachable!("the overflow was not noticed");
        } else if is(Order::MaskAll) {
            // SAFETY: masks all interrupts, so that this core cannot park, which is the point.
            unsafe { asm!("rsil {0}, 5", out(reg) _) };
            DONE.fetch_add(1, SeqCst);
            loop {
                BEAT.fetch_add(1, SeqCst);
            }
        } else if is(Order::Restart) {
            watchdog::reset();
        } else if is(Order::PanicAt) {
            panic_at("core 1");
        }
    }
}

/// Some work with code and constants in flash.
#[inline(never)]
fn mix(seed: u32) -> u32 {
    static TABLE: [u32; 64] = {
        let mut table = [0x9E37_79B9u32; 64];
        let mut i = 1;
        while i < table.len() {
            table[i] = table[i - 1].wrapping_mul(0x0101_4A35).rotate_left(7);
            i += 1;
        }
        table
    };
    black_box(&TABLE)
        .iter()
        .fold(seed, |sum, n| sum.rotate_left(5) ^ n)
}

#[inline(never)]
fn add() {
    for _ in 0..ADDS {
        SUM.fetch_add(1, SeqCst);
    }
}

#[inline(never)]
#[expect(unconditional_recursion, reason = "it has to run out of stack")]
fn deeper(depth: u32) -> u32 {
    let here = black_box([depth; 16]);
    deeper(depth + 1) + here[3]
}

fn panic_at(who: &str) -> ! {
    while (timer::now() as u32).wrapping_sub(PANIC_AT.load(SeqCst)) as i32 >= 0 {}
    while ((timer::now() as u32).wrapping_sub(PANIC_AT.load(SeqCst)) as i32) < 0 {}
    panic!("both at once, {who} was first");
}

/// Gives core 1 an order, and waits until it has done it.
fn order_and_wait(cx: &ThreadCx, order: Order, meanwhile: impl FnOnce()) -> bool {
    let before = DONE.load(SeqCst);
    ORDER.store(order as u32, SeqCst);
    meanwhile();
    let since = cx.now();
    while DONE.load(SeqCst) == before {
        if cx.now() - since > LIMIT {
            return false;
        }
        cx.sleep(Duration::from_millis(1));
    }
    true
}

/// This memory keeps its contents through a restart.
#[repr(C)]
struct Kept {
    step: u32,
    failed: u32,
}
#[unsafe(link_section = ".rtc_slow.second_core_test")]
static mut KEPT: Kept = Kept { step: 0, failed: 0 };

fn step() -> u32 {
    // SAFETY: only `main` writes it, before the kernel starts, and any content is valid.
    unsafe { (&raw const KEPT.step).read_volatile() }
}

fn check(name: &str, ok: bool) {
    println!("{} {name}", if ok { "pass" } else { "FAIL" });
    if !ok {
        // SAFETY: only `main` and one thread at a time get here, and any content is valid.
        unsafe { (&raw mut KEPT.failed).write_volatile(1) };
    }
}

/// How each step ends, and what the next start has to find.
struct Step {
    name: &'static str,
    end: End,
    /// The thread and a part of the message of the only record. `None` if there must be no record.
    record: Option<(&'static str, &'static str)>,
}
enum End {
    /// Core 1 does this.
    Core1(Order),
    /// The thread `tests` calls this, while core 1 runs from flash.
    Core0(fn(&ThreadCx) -> !),
}
use End::{Core0, Core1};

static STEPS: [Step; 13] = [
    // This one runs the tests that survive before it ends.
    Step {
        name: "a restart by core 0",
        end: Core0(|_| watchdog::reset()),
        record: None,
    },
    Step {
        name: "a restart by core 1",
        end: Core1(Order::Restart),
        record: None,
    },
    Step {
        name: "a panic on core 1",
        end: Core1(Order::Panic),
        record: Some(("core 1", "core 1 on purpose, 2 (core 0 ran \"")),
    },
    Step {
        name: "a panic on core 0 while core 1 runs",
        end: Core0(|_| panic!("core 0 on purpose, {}", black_box(3))),
        record: Some(("tests", "core 0 on purpose, 3")),
    },
    Step {
        name: "a fault on core 1",
        end: Core1(Order::ReadNull),
        record: Some(("core 1", "address 0x00000004")),
    },
    Step {
        name: "a fault on core 0 while core 1 runs",
        end: Core0(|_| {
            // SAFETY: nothing is at this address, so the processor reports the read.
            let nothing = unsafe { black_box(0x8000_0000 as *const u32).read_volatile() };
            unreachable!("read {nothing}");
        }),
        record: Some(("tests", "address 0x80000000")),
    },
    Step {
        name: "core 1 calls the kernel",
        end: Core1(Order::CallKernel),
        record: Some(("core 1", "core 1 cannot use the kernel")),
    },
    Step {
        name: "core 1 calls a driver",
        end: Core1(Order::CallDriver),
        record: Some(("core 1", "core 1 cannot use the kernel, a driver")),
    },
    Step {
        name: "core 1 does not park for a flash window",
        end: Core0(|cx| {
            order_and_wait(cx, Order::MaskAll, || ());
            flash_window(cx, || ());
            unreachable!("core 1 did park");
        }),
        record: Some(("tests", "core 1 did not park in time")),
    },
    Step {
        name: "core 1 is started twice",
        end: Core0(|cx| {
            second_core::start(cx, &STACK_1, work);
            unreachable!("core 1 started twice");
        }),
        record: Some(("tests", "core 1 has already started")),
    },
    Step {
        name: "both cores panic at once",
        end: Core0(|_| {
            // Reads the clock twice, so that core 1 sees the time before the order.
            PANIC_AT.store(timer::now() as u32 + 20_000, SeqCst);
            ORDER.store(Order::PanicAt as u32, SeqCst);
            panic_at("core 0")
        }),
        record: Some(("", "both at once, core")),
    },
    // The last two need parts of the chip that the emulator does not have.
    Step {
        name: "core 1 overruns its stack",
        end: Core1(Order::Overflow),
        record: Some(("core 1", "main stack overflow")),
    },
    Step {
        name: "both cores hang",
        end: Core0(|cx| {
            order_and_wait(cx, Order::MaskAll, || ());
            // SAFETY: masks all interrupts to hang for good, which is the point.
            unsafe { asm!("rsil {0}, 5", out(reg) _) };
            loop {
                core::hint::spin_loop();
            }
        }),
        record: Some(("tests", "no sign of life")),
    },
];
/// After the steps, core 1 starts this many times more. The cores take turns to restart the chip.
fn restarts() -> u32 {
    if reset::emulated() { 4 } else { 20 }
}

static TESTS: Thread = {
    static STACK: Stack<4096> = Stack::new();
    Thread::new("tests", Priority::new(5), &STACK, tests)
};
/// More urgent than the tests, and writes flash too.
static URGENT: Thread = {
    static STACK: Stack<4096> = Stack::new();
    Thread::new("urgent", Priority::new(9), &STACK, urgent)
};

fn tests(cx: ThreadCx) -> ! {
    // SAFETY: only for tests on this chip, and core 1 has not started.
    let blocked = unsafe { (0x3FF0_005C as *const u32).read_volatile() };
    let begin = cx.now();
    second_core::start(&cx, &STACK_1, work);
    let took = (cx.now() - begin).as_micros();
    // Also shows that it runs from flash after each kind of restart.
    let beat = BEAT.load(SeqCst);
    cx.sleep(Duration::from_millis(5));
    let runs = BEAT.load(SeqCst) != beat && WRONG.load(SeqCst) == 0 && WHO.load(SeqCst) == 2;
    let step = step();
    if step as usize >= STEPS.len() {
        if !runs {
            check("core 1 starts again and again", false);
        }
        if step % 2 == 0 {
            watchdog::reset();
        }
        ORDER.store(Order::Restart as u32, SeqCst);
        loop {
            cx.sleep(Duration::from_millis(100));
        }
    }
    check("core 1 starts, and runs from flash", runs);
    if step == 0 {
        println!("     it took {took} us, and its cache was blocked with {blocked:#x} before");
        survive(&cx);
    }
    let step = &STEPS[step as usize];
    println!("     next: {}", step.name);
    // Everything is out before something fails.
    Console::flush();
    match step.end {
        Core0(end) => end(&cx),
        Core1(order) => {
            ORDER.store(order as u32, SeqCst);
            loop {
                cx.sleep(Duration::from_millis(100));
            }
        }
    }
}

fn survive(cx: &ThreadCx) {
    let counted = order_and_wait(cx, Order::Count, add);
    let sum = SUM.load(SeqCst);
    check("both cores add to one number", counted && sum == 2 * ADDS);

    let wrong = WRONG.load(SeqCst);
    let mut back = 0;
    let read = order_and_wait(cx, Order::ReadClock, || {
        let mut last = cx.now();
        for _ in 0..READS {
            let now = cx.now();
            if now < last || (now - last).as_micros() > 1_000_000 {
                back += 1;
            }
            last = now;
        }
    });
    let ok = read && back == 0 && WRONG.load(SeqCst) == wrong;
    check("the clock never goes back while both read it", ok);
    // `main` has set the clock to just before this.
    while cx.now().as_micros() >> 32 == 0 {
        cx.sleep(Duration::from_millis(1));
    }
    check(
        "both read the clock past 32 bits",
        order_and_wait(cx, Order::ReadClock, || ()) && WRONG.load(SeqCst) == wrong,
    );

    // The handler that parks core 1 comes at any of its instructions, so this is many times.
    let windows = if reset::emulated() { 10 } else { 5000 };
    let still = (0..windows).filter(|_| stands_still(cx)).count();
    println!("     core 1 stood still in {still} of {windows} flash windows");
    check("core 1 stands still in a flash window", still == windows);

    // SAFETY: every other user of flash goes through a `WindowedFlash` too.
    let mut flash = WindowedFlash::new(cx, unsafe { RomFlash::new() });
    let mut same = true;
    let before = BEAT.load(SeqCst);
    for round in 0..10u32 {
        let data: [u8; 1024] = core::array::from_fn(|i| (i as u32 * 31 + round * 7) as u8);
        let mut read = [0; 1024];
        flash.erase_sector(TEST_SECTOR.start).unwrap();
        flash.program(TEST_SECTOR.start, &data).unwrap();
        flash.read(TEST_SECTOR.start, &mut read).unwrap();
        same &= read == data;
    }
    check("flash holds what was written while core 1 ran", same);
    let ok = BEAT.load(SeqCst) != before && WRONG.load(SeqCst) == wrong;
    check("core 1 went on between, and calculated right", ok);

    // A more urgent thread opens windows too. If it could let core 1 go on in the middle of a window of this
    // thread, one of them would see core 1 run.
    URGENT_RUNS.store(true, SeqCst);
    let since = cx.now();
    let mut mine = 0;
    while cx.now() - since < Duration::from_millis(3000) {
        mine += 1;
        if !stands_still(cx) {
            WRONG.fetch_add(1, SeqCst);
        }
    }
    URGENT_RUNS.store(false, SeqCst);
    let others = URGENT_WINDOWS.load(SeqCst);
    println!("     {mine} windows of this thread, {others} of the urgent one");
    let ok = others > 0 && WRONG.load(SeqCst) == wrong;
    check(
        "two threads open flash windows, and core 1 stands still",
        ok,
    );

    let stack = second_core::stack_use();
    println!("     core 1 used {} of {} bytes", stack.used, stack.size);
    let ok = (100..3000).contains(&stack.used) && stack.size == 4096;
    check("the stack of core 1 is measured", ok);
}

static URGENT_RUNS: AtomicBool = AtomicBool::new(false);
static URGENT_WINDOWS: AtomicU32 = AtomicU32::new(0);

fn urgent(cx: ThreadCx) -> ! {
    loop {
        // Not a multiple of the time that a window of the other thread takes.
        cx.sleep(Duration::from_micros(1_370));
        if URGENT_RUNS.load(SeqCst) {
            if !stands_still(&cx) {
                WRONG.fetch_add(1, SeqCst);
            }
            URGENT_WINDOWS.fetch_add(1, SeqCst);
        }
    }
}

/// Opens a flash window, and looks whether core 1 goes on in there. In the emulator, each core has turns of 100 ms, so
/// it has to look for longer than one.
fn stands_still(cx: &ThreadCx) -> bool {
    flash_window(cx, || {
        let before = BEAT.load(SeqCst);
        let us = if reset::emulated() { 120_000 } else { 50 };
        let start = timer::now();
        while timer::now() - start < us {}
        BEAT.load(SeqCst) == before
    })
}

fn main() -> ! {
    watchdog::start(9);
    // SAFETY: nothing else uses flash commands, and the kernel has not started.
    let mut flash = unsafe { RomFlash::new() };
    let first = reset::reason() == Reset::PowerOn;
    if first {
        println!("first start, clearing old records");
        for sector in 0..AREA.sectors {
            flash
                .erase_sector(AREA.start + sector * AREA.sector_size)
                .unwrap();
        }
    }
    // SAFETY: as above.
    let new = unsafe { crash::collect(&mut flash) }.expect("the record can be stored");
    let ended = step();
    // SAFETY: only used here and in `step` and `check`, and nothing runs yet. Raised at once, so that no
    // failure can lead to the same step again.
    unsafe {
        (&raw mut KEPT.step).write_volatile(if first { 0 } else { ended + 1 });
        if first {
            (&raw mut KEPT.failed).write_volatile(0);
        }
    }
    if !first {
        look_back(ended, new);
    }
    let next = step();
    let hang = STEPS.len() as u32 - 1;
    if next == hang - 1 && reset::emulated() {
        println!(
            "skip {}: the emulator does not watch addresses",
            STEPS[11].name
        );
        println!("skip {}: the emulator has no RTC watchdog", STEPS[12].name);
        // SAFETY: as above.
        unsafe { (&raw mut KEPT.step).write_volatile(hang + 1) };
    }
    if next == STEPS.len() as u32 + restarts() {
        finish(next);
    }
    if next == 0 {
        // SAFETY: only for this test, and the kernel has not started. The upper half changes after about 3 s.
        unsafe { timer::set((1 << 32) - 3_000_000) };
    }
    static THREADS: [&Thread; 2] = [&TESTS, &URGENT];
    // Long enough for the tests that survive, and short enough for the step that hangs.
    watchdog::start(if next == hang { 2 } else { 60 });
    start(&THREADS)
}

/// Checks what the last step has left behind.
fn look_back(ended: u32, new: Option<Record>) {
    let (name, wanted, hang) = match STEPS.get(ended as usize) {
        Some(step) => (step.name, step.record, ended as usize == STEPS.len() - 1),
        None => ("a restart", None, false),
    };
    let reason = if hang {
        Reset::RtcWatchdog
    } else {
        Reset::Software
    };
    let ok = reset::reason() == reason
        && match (&new, wanted) {
            (None, None) => true,
            (Some(r), Some((thread, message))) => {
                // The message ends with that, unless a long one leaves no room.
                let on_1 = r.thread.as_str() == "core 1";
                r.kind == if hang { Kind::Watchdog } else { Kind::Panic }
                    && (thread.is_empty() || r.thread.as_str() == thread)
                    && r.message.as_str().contains(message)
                    && (hang || r.stack.size == 4096 && (1..=4096).contains(&r.stack.used))
                    && (r.message.as_str().contains("(core 0 ran") == on_1
                        || r.message.as_str().len() > 100)
            }
            _ => false,
        };
    if ended < STEPS.len() as u32 || !ok {
        check(name, ok);
    }
    if !ok {
        println!("     {:?}, {new:?}", reset::reason());
    }
}

fn finish(starts: u32) -> ! {
    watchdog::stop();
    // SAFETY: as in `main`.
    let failed = unsafe { (&raw const KEPT.failed).read_volatile() } != 0;
    check("core 1 starts after each restart", !failed);
    println!("     {starts} starts");
    println!(
        "second core tests done, {}",
        match (failed, reset::emulated()) {
            (true, _) => "FAILED",
            (false, true) => "2 skipped, the others passed",
            (false, false) => "all passed",
        }
    );
    loop {
        core::hint::spin_loop();
    }
}
