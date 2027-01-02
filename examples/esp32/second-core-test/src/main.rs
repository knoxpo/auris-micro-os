//! Core 1: starts it, parks it while flash is written, and lets it fail in several ways, one for each restart.
//! Nothing has to be wired to the board. In the emulator, and on the board, where it erases the reserved 4 KiB of
//! the flash layout and all crash records:
//!
//! ```text
//! scripts/emulator.sh second-core-test 300 "second core tests done"
//! scripts/run.sh second-core-test 300 "second core tests done"
//! ```
//!
//! The emulator runs the cores in turns of 100 ms, and it does not mind a core that reads flash while it is written.
//! So there it shows that the steps are right, and not that the chip works with them. The cores never fail at the
//! same moment there, so two tests hold the first one up until the second has failed too.
#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]

use core::{
    arch::asm,
    fmt,
    hint::black_box,
    panic::PanicInfo,
    sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
};

use auris_boot::Flash;
use auris_chip_esp32::{
    TEST_SECTOR,
    console::Console,
    cpu,
    flash::{RomFlash, running_slot},
    interrupt::Source,
    pin::Pin,
    random,
    reset::{self, Reset},
    second_core as chip, timer, watchdog,
};
use auris_crash::{Kind, Record};
use auris_kernel::*;
use auris_kernel_esp32::{
    crash::{self, AREA},
    flash::WindowedFlash,
    second_core::{self, SecondCoreCx, SecondCoreStack},
};
use auris_runtime_esp32::{interrupt, println};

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
    /// Reads the clock until [`WRAPPED`], while core 0 sets it to just before its lower half wraps.
    ReadWraps,
    /// Adds up what is at [`PAGE`], through the cache.
    ReadPage,
    Panic,
    ReadNull,
    CallKernel,
    CallDriver,
    CallRandom,
    CallSlot,
    CallWatchdog,
    Overflow,
    MaskAll,
    Restart,
    PanicAgain,
    PanicAt,
    ClaimAndPanic,
    PanicSecond,
    /// Uses what works there: a pin, a number that may be guessed, and a line of text.
    CallsThatWork,
    /// Measures into [`HOLDS_1`] how long the repair of fault 3.15 holds this core.
    Holds,
}
static ORDER: AtomicU32 = AtomicU32::new(Order::Beat as u32);
/// Counts what core 1 has done of an order that ends.
static DONE: AtomicU32 = AtomicU32::new(0);
static BEAT: AtomicU32 = AtomicU32::new(0);
/// The same for core 0, while it waits for core 1 to fail.
static BEAT_0: AtomicU32 = AtomicU32::new(0);
static WRAPPED: AtomicBool = AtomicBool::new(false);
static PAGE_SUM: AtomicU32 = AtomicU32::new(0);
/// The first core to fail has said so, and still lets the other one run.
static CLAIMED: AtomicBool = AtomicBool::new(false);
static WRONG: AtomicU32 = AtomicU32::new(0);
static WHO: AtomicU32 = AtomicU32::new(0);
static SUM: AtomicU32 = AtomicU32::new(0);
/// Both cores panic when the lower half of the clock gets here.
static PANIC_AT: AtomicU32 = AtomicU32::new(0);
static FREE: Semaphore = Semaphore::new(1);
/// What [`holds`] gave on core 1.
static HOLDS_1: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
/// Nothing is wired to it. Core 0 makes it an output.
const PIN: Pin = Pin::new(27).expect("exists");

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
        } else if is(Order::ReadWraps) {
            while !WRAPPED.load(SeqCst) {
                if !near_wrap(timer::now()) {
                    WRONG.fetch_add(1, SeqCst);
                }
            }
            done();
        } else if is(Order::ReadPage) {
            PAGE_SUM.store(page_sum(), SeqCst);
            done();
        } else if is(Order::Panic) {
            panic!("core 1 on purpose, {}", OtherCore(&BEAT_0));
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
        } else if is(Order::CallRandom) {
            let _ = black_box(random::word());
            unreachable!("core 1 got a random number");
        } else if is(Order::CallSlot) {
            black_box(running_slot());
            unreachable!("core 1 has read the page table of core 0");
        } else if is(Order::CallWatchdog) {
            watchdog::feed();
            unreachable!("core 1 has fed the watchdog");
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
        } else if is(Order::PanicAgain) {
            panic!("again on core 1, {}", Left(&BEAT_0));
        } else if is(Order::PanicAt) {
            panic_at("core 1", 0);
        } else if is(Order::ClaimAndPanic) {
            claim_and_panic("core 1");
        } else if is(Order::PanicSecond) {
            while !CLAIMED.load(SeqCst) {}
            panic!("core 1 did not wait");
        } else if is(Order::CallsThatWork) {
            calls_that_work();
            done();
        } else if is(Order::Holds) {
            for (to, value) in HOLDS_1.iter().zip(holds()) {
                to.store(value, SeqCst);
            }
            done();
        }
    }
}

/// On core 1. The emulator does not have the pins, so there the calls only have to return.
fn calls_that_work() {
    for high in [true, false] {
        PIN.set(high);
        wait(5);
        if !reset::emulated() && (PIN.is_set() != high || PIN.read() != high) {
            WRONG.fetch_add(1, SeqCst);
        }
    }
    let words: [u32; 4] = core::array::from_fn(|_| random::weak_word());
    if !reset::emulated() && words.iter().all(|&word| word == words[0]) {
        WRONG.fetch_add(1, SeqCst);
    }
    println!("     core 1 printed this line");
}

fn cycles() -> u32 {
    let cycles: u32;
    // SAFETY: reading the counter changes nothing.
    unsafe { asm!("rsr.ccount {0}", out(reg) cycles) };
    cycles
}

/// For 1 second: how often this core was away for more than 3 us, and how many cycles at 240 MHz that was together.
/// Only the repair of fault 3.15 takes a core away for so long, if nothing else interrupts it.
#[inline(never)]
fn holds() -> [u32; 2] {
    let [mut count, mut sum] = [0, 0];
    let start = cycles();
    let mut last = start;
    while last.wrapping_sub(start) < 240_000_000 {
        let now = cycles();
        let away = now.wrapping_sub(last);
        if away > 3 * 240 {
            count += 1;
            sum += away;
        }
        last = now;
    }
    [count, sum]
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

/// Panics at [`PANIC_AT`], or a few microseconds later or earlier.
fn panic_at(who: &str, offset: i32) -> ! {
    let left = || (timer::now() as u32).wrapping_sub(PANIC_AT.load(SeqCst)) as i32 - offset;
    while left() >= 0 {}
    while left() < 0 {}
    panic!("both at once, {who} was first");
}

/// Is the first to fail, but stops the other core only after a while. That one fails too in this time, and has to
/// wait then instead of leaving a record of its own.
fn claim_and_panic(who: &str) -> ! {
    let first = chip::claim();
    CLAIMED.store(true, SeqCst);
    wait(LONG_US);
    panic!("{who} failed first: {first}");
}

/// Longer than two turns of a core in the emulator. The watchdog gives a crash 2 seconds.
const LONG_US: u64 = 250_000;

fn wait(us: u64) {
    let start = timer::now();
    while timer::now() - start < us {}
}

/// Says in the message of a panic whether the other core, which counts here, really stands still. The message is put
/// together after that core was stopped.
struct OtherCore(&'static AtomicU32);
impl fmt::Display for OtherCore {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(if stopped(self.0, LONG_US) {
            "and the other core stands still"
        } else {
            "BUT THE OTHER CORE RUNS"
        })
    }
}
/// The same for core 0, looking only as long as this chip needs, because this one comes often.
struct Left(&'static AtomicU32);
impl fmt::Display for Left {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let us = if reset::emulated() { LONG_US } else { 1_000 };
        f.write_str(if stopped(self.0, us) {
            "and core 0 stands still"
        } else {
            "BUT CORE 0 RUNS"
        })
    }
}
fn stopped(beat: &AtomicU32, us: u64) -> bool {
    let before = beat.load(SeqCst);
    wait(us);
    before != 0 && beat.load(SeqCst) == before
}

/// Where the lower half of the clock begins again.
const WRAP: u64 = 1 << 32;
/// A time from two halves that do not belong together is wrong by 71 minutes.
fn near_wrap(now: u64) -> bool {
    now.abs_diff(WRAP) < 60_000_000
}

/// Core 1 sees the sector for tests here, through its cache. No program is large enough to use this page.
const PAGE: usize = 0x3F40_0000 + 63 * 0x1_0000 + TEST_SECTOR.start as usize % 0x1_0000;
const PAGE_WORDS: usize = 64;
/// The entry for it in the page table of core 1.
const PAGE_ENTRY: *mut u32 = (0x3FF1_2000 + 4 * 63) as *mut u32;
/// Bit 3 of this register says whether the cache of core 1 is on.
const CACHE_1: *const u32 = 0x3FF0_0058 as *const u32;

fn cache_1_is_on() -> bool {
    // SAFETY: reading the register changes nothing, and only core 0 calls this.
    unsafe { CACHE_1.read_volatile() & 1 << 3 != 0 }
}

fn page_sum() -> u32 {
    (0..PAGE_WORDS)
        // SAFETY: core 0 has mapped the page, and any content is valid.
        .map(|i| unsafe { (PAGE as *const u32).add(i).read_volatile() })
        .fold(0, |sum: u32, word| sum.rotate_left(1).wrapping_add(word))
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
    /// How often each of [`AGAIN`] went wrong.
    wrong: [u32; AGAIN.len()],
}
#[unsafe(link_section = ".rtc_slow.second_core_test")]
static mut KEPT: Kept = Kept {
    step: 0,
    failed: 0,
    wrong: [0; AGAIN.len()],
};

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
    /// The thread `tests` calls this before it starts core 1.
    Before(fn(&ThreadCx) -> !),
    /// Core 1 does this.
    Core1(Order),
    /// The thread `tests` calls this, while core 1 runs from flash.
    Core0(fn(&ThreadCx) -> !),
}
use End::{Before, Core0, Core1};

static STEPS: [Step; 20] = [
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
        record: Some((
            "core 1",
            "core 1 on purpose, and the other core stands still (core 0 ran \"",
        )),
    },
    Step {
        name: "a panic on core 0 while core 1 runs",
        end: Core0(|_| panic!("core 0 on purpose, {}", OtherCore(&BEAT))),
        record: Some((
            "tests",
            "core 0 on purpose, and the other core stands still",
        )),
    },
    Step {
        name: "a fault on core 1",
        end: Core1(Order::ReadNull),
        record: Some(("core 1", "address 0x00000004, at 0x4")),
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
        // The line is that of the driver, not of the check.
        record: Some(("core 1", "console.rs:")),
    },
    Step {
        name: "core 1 asks for a random number",
        end: Core1(Order::CallRandom),
        record: Some(("core 1", "random.rs:")),
    },
    Step {
        name: "core 1 asks for the slot",
        end: Core1(Order::CallSlot),
        record: Some(("core 1", "flash.rs:")),
    },
    Step {
        name: "core 1 feeds the watchdog",
        end: Core1(Order::CallWatchdog),
        record: Some(("core 1", "watchdog.rs:")),
    },
    Step {
        name: "the program raises the interrupt of core 1",
        end: Core0(|_| {
            Source::SOFTWARE[1].raise();
            unreachable!("core 1 lost its interrupt");
        }),
        record: Some(("tests", "core 1 has Source::SOFTWARE[1] for itself")),
    },
    Step {
        name: "the program has the interrupt of core 1 before it starts",
        end: Before(|cx| {
            // Works as long as core 1 has not started.
            static CAME: AtomicBool = AtomicBool::new(false);
            interrupt::connect(Source::SOFTWARE[1], interrupt::Level::One, || {
                Source::SOFTWARE[1].clear();
                CAME.store(true, SeqCst);
            });
            Source::SOFTWARE[1].raise();
            while !CAME.load(SeqCst) {}
            second_core::start(cx, &STACK_1, work);
            unreachable!("core 1 took an interrupt of the program");
        }),
        record: Some(("tests", "core 1 needs Source::SOFTWARE[1]")),
    },
    Step {
        name: "core 1 is started inside a flash window",
        end: Before(|cx| {
            flash_window(cx, || second_core::start(cx, &STACK_1, work));
            unreachable!("core 1 started while flash was in use");
        }),
        record: Some(("tests", "core 1 cannot start inside a flash window")),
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
        name: "core 0 fails while core 1 reports",
        end: Core0(|_| {
            ORDER.store(Order::ClaimAndPanic as u32, SeqCst);
            while !CLAIMED.load(SeqCst) {}
            panic!("core 0 did not wait");
        }),
        record: Some(("core 1", "core 1 failed first: true")),
    },
    Step {
        name: "core 1 fails while core 0 reports",
        end: Core0(|_| {
            ORDER.store(Order::PanicSecond as u32, SeqCst);
            claim_and_panic("core 0")
        }),
        record: Some(("tests", "core 0 failed first: true")),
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
/// The last two need parts of the chip that the emulator does not have.
const OVERRUN: usize = STEPS.len() - 2;
const HANG: usize = STEPS.len() - 1;

/// After the steps, these come in turn. One core can stop the other at any instruction, so once is not enough: core 0
/// spends its time in `s32c1i` when core 1 ends the program, and core 1 is anywhere in code from flash.
static AGAIN: [Step; 5] = [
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
        name: "a panic on core 0",
        end: Core0(|_| panic!("again on core 0")),
        record: Some(("tests", "again on core 0")),
    },
    Step {
        name: "a panic on core 1",
        end: Core1(Order::PanicAgain),
        record: Some(("core 1", "again on core 1, and core 0 stands still")),
    },
    Step {
        name: "a panic on both at once",
        // From 40 us before core 1 to 40 us after it. Each loads its panic from flash first, so the order varies.
        end: Core0(|_| {
            // Reads the clock twice, so that core 1 sees the time before the order.
            PANIC_AT.store(timer::now() as u32 + 20_000, SeqCst);
            ORDER.store(Order::PanicAt as u32, SeqCst);
            // Otherwise the urgent thread often runs at that moment.
            cpu::mask();
            panic_at("core 0", ((step() / 5 % 11) as i32 - 5) * 8)
        }),
        record: Some(("", "both at once, core")),
    },
];
/// How often each of them comes.
fn rounds() -> u32 {
    if reset::emulated() { 2 } else { 50 }
}
fn step_at(number: u32) -> &'static Step {
    let number = number as usize;
    STEPS
        .get(number)
        .unwrap_or_else(|| &AGAIN[(number - STEPS.len()) % AGAIN.len()])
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
    let number = step();
    if let Step {
        name,
        end: Before(end),
        ..
    } = step_at(number)
    {
        println!("     next: {name}");
        Console::flush();
        end(&cx);
    }
    // SAFETY: only for tests on this chip, and core 1 has not started.
    let blocked = unsafe { (0x3FF0_005C as *const u32).read_volatile() };
    let begin = cx.now();
    second_core::start(&cx, &STACK_1, work);
    let took = (cx.now() - begin).as_micros();
    // Also shows that it runs from flash after each kind of restart.
    let beat = BEAT.load(SeqCst);
    cx.sleep(Duration::from_millis(5));
    let runs = BEAT.load(SeqCst) != beat && WRONG.load(SeqCst) == 0 && WHO.load(SeqCst) == 2;
    let step = step_at(number);
    if (number as usize) < STEPS.len() {
        check("core 1 starts, and runs from flash", runs);
    } else if !runs {
        check("core 1 starts again and again", false);
    }
    if number == 0 {
        println!("     it took {took} us, and its cache was blocked with {blocked:#x} before");
        survive(&cx);
    }
    if (number as usize) < STEPS.len() {
        println!("     next: {}", step.name);
    }
    // Everything is out before something fails.
    Console::flush();
    match step.end {
        Core0(end) | Before(end) => end(&cx),
        Core1(order) => {
            BEAT_0.store(1, SeqCst);
            ORDER.store(order as u32, SeqCst);
            // Not asleep, so that it shows whether core 1 stops it.
            loop {
                BEAT_0.fetch_add(1, SeqCst);
            }
        }
    }
}

/// Both cores read the clock while its lower half wraps, again and again. Returns how often core 0 read a wrong time.
fn wrap_again_and_again() -> u32 {
    // The other core has to copy the clock between two reads of this one, with the wrap in between. In the emulator,
    // that needs a change of turns there, and on the board a chance of less than a microsecond.
    let (rounds, around) = if reset::emulated() {
        (12, 60_000)
    } else {
        (50_000, 20)
    };
    let mut wrong = 0;
    // The kernel must not see the clock go back. So nothing else runs on this core until the last wrap is over.
    let held = cpu::mask();
    for _ in 0..rounds {
        // SAFETY: only for this test.
        unsafe { timer::set(WRAP - around) };
        loop {
            let now = timer::now();
            if !near_wrap(now) {
                wrong += 1;
            } else if now >= WRAP + around {
                break;
            }
        }
    }
    // The emulator loses an alarm that the clock jumps over, and the kernel waits for one.
    timer::set_alarm(0);
    // SAFETY: from `mask` above.
    unsafe { cpu::restore(held) };
    wrong
}

fn survive(cx: &ThreadCx) {
    // First, because `main` has set the clock to shortly before the wrap, and the kernel has not seen a later time.
    let wrong = WRONG.load(SeqCst);
    let mut wrong_0 = u32::from(cx.now().as_micros() >= WRAP);
    let read = order_and_wait(cx, Order::ReadWraps, || {
        wrong_0 += wrap_again_and_again();
        WRAPPED.store(true, SeqCst);
    });
    let wrong_1 = WRONG.load(SeqCst) - wrong;
    println!("     {wrong_0} wrong times on core 0, {wrong_1} on core 1");
    let ok = read && wrong_0 == 0 && wrong_1 == 0;
    check("both read the clock while its lower half wraps", ok);
    WRONG.store(wrong, SeqCst);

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

    // The handler that parks core 1 comes at any of its instructions, so this is many times.
    let windows = if reset::emulated() { 10 } else { 5000 };
    let still = (0..windows).filter(|_| stands_still(cx)).count();
    println!("     core 1 stood still in {still} of {windows} flash windows");
    check("core 1 stands still in a flash window", still == windows);

    // As far as a program can see it from outside: whether the steps in `park` and `unpark` are done at all.
    let on = cache_1_is_on();
    let on_inside = flash_window(cx, cache_1_is_on);
    check(
        "the cache of core 1 is off in a flash window, and on after it",
        on && !on_inside && cache_1_is_on(),
    );

    let ok = flash_window(cx, || {
        let ok = flash_window(cx, beat_stands_still);
        // The end of the inner one must not let core 1 go on.
        ok && beat_stands_still() && !cache_1_is_on()
    });
    let beat = BEAT.load(SeqCst);
    cx.sleep(Duration::from_millis(5));
    check(
        "core 1 stands still to the end of the outer one of two windows",
        ok && cache_1_is_on() && BEAT.load(SeqCst) != beat,
    );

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
    check(
        "core 1 reads through its cache what was just written",
        cache_is_fresh(cx, &mut flash),
    );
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

    let wrong = WRONG.load(SeqCst);
    PIN.output(false);
    let called = order_and_wait(cx, Order::CallsThatWork, || ());
    check(
        "core 1 sets and reads a pin, gets a weak random number, and prints",
        called && WRONG.load(SeqCst) == wrong,
    );

    repair_takes_turns(cx);

    let stack = second_core::stack_use();
    println!("     core 1 used {} of {} bytes", stack.used, stack.size);
    let ok = (100..3000).contains(&stack.used) && stack.size == 4096;
    check("the stack of core 1 is measured", ok);
}

/// Both cores measure at the same time how long the repair of fault 3.15 holds them. In each repair, core 0 waits
/// once, for at least 5.3 us and then 7 us. Core 1 waits twice, for at least 1280 and then 1792 cycles. Without a
/// wait, the other core gets no time alone, and the sum is too small.
fn repair_takes_turns(cx: &ThreadCx) {
    let [done, missed] = chip::repairs();
    println!(
        "     the repair of fault 3.15 ran {done} times and missed core 1 {missed} times before"
    );
    if reset::emulated() {
        println!("skip the repair of fault 3.15: it is off in the emulator");
        return;
    }
    let mut mine = [0; 2];
    let mut took = 0;
    let measured = order_and_wait(cx, Order::Holds, || {
        // No thread switch and no interrupt of level 1 to 3 on this core. The repair still comes.
        let held = cpu::mask();
        let since = timer::now();
        mine = holds();
        took = (timer::now() - since) as u32;
        // SAFETY: from `mask` above.
        unsafe { cpu::restore(held) };
    });
    let [more, late] = [0, 1].map(|i| chip::repairs()[i] - [done, missed][i]);
    let [count_0, sum_0] = mine;
    let [count_1, sum_1] = [0, 1].map(|i| HOLDS_1[i].load(SeqCst));
    println!("     in {took} us more it ran {more} times and missed core 1 {late} times");
    println!(
        "     it held core 0 {count_0} times for {sum_0} cycles together, and core 1 {count_1} times for {sum_1}"
    );
    let ok = late == 0 && (48..=52).contains(&more);
    check("the repair of fault 3.15 comes every 20 ms", ok);
    // One repair less, because the cores do not start to measure at the same moment. A few holds more, because a
    // miss in a cache can take a core away for that long too. They add only little to the sums.
    let least = more.saturating_sub(1);
    let ok = measured
        && (least..=more + 6).contains(&count_0)
        && sum_0 >= least * 12 * 240
        && (2 * least..=2 * more + 6).contains(&count_1)
        && sum_1 >= least * (1280 + 1792);
    check("in the repair of fault 3.15, the cores take turns", ok);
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

/// Writes a sector that core 1 sees through its cache, again and again with other content. What the cache still holds
/// from the time before would be wrong.
#[inline(never)]
fn cache_is_fresh(cx: &ThreadCx, flash: &mut WindowedFlash) -> bool {
    // SAFETY: nobody uses this page of the address space, and core 1 stands still with its cache off.
    let map = |page: u32| {
        flash_window(cx, || unsafe {
            let before = PAGE_ENTRY.read_volatile();
            PAGE_ENTRY.write_volatile(page);
            before
        })
    };
    let before = map(TEST_SECTOR.start / 0x1_0000);
    let mut fresh = true;
    for round in 0..4u32 {
        let words: [u32; PAGE_WORDS] = core::array::from_fn(|i| mix(i as u32 + round * 256));
        let mut data = [0; 4 * PAGE_WORDS];
        for (bytes, word) in data.chunks_mut(4).zip(words) {
            bytes.copy_from_slice(&word.to_le_bytes());
        }
        flash.erase_sector(TEST_SECTOR.start).unwrap();
        flash.program(TEST_SECTOR.start, &data).unwrap();
        let sum = words
            .iter()
            .fold(0, |sum: u32, &word| sum.rotate_left(1).wrapping_add(word));
        fresh &= order_and_wait(cx, Order::ReadPage, || ()) && PAGE_SUM.load(SeqCst) == sum;
    }
    map(before);
    fresh
}

/// Opens a flash window, and looks whether core 1 goes on in there.
fn stands_still(cx: &ThreadCx) -> bool {
    flash_window(cx, beat_stands_still)
}

/// In the emulator, each core has turns of 100 ms, so it has to look for longer than one.
fn beat_stands_still() -> bool {
    let before = BEAT.load(SeqCst);
    wait(if reset::emulated() { 120_000 } else { 50 });
    BEAT.load(SeqCst) == before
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
            (&raw mut KEPT.wrong).write_volatile([0; AGAIN.len()]);
        }
    }
    if !first {
        look_back(ended, new);
    }
    let next = step();
    let hang = HANG as u32;
    if next == OVERRUN as u32 && reset::emulated() {
        let [overrun, hangs] = [OVERRUN, HANG].map(|step| STEPS[step].name);
        println!("skip {overrun}: the emulator does not watch addresses");
        println!("skip {hangs}: the emulator has no RTC watchdog");
        // SAFETY: as above.
        unsafe { (&raw mut KEPT.step).write_volatile(hang + 1) };
    }
    if next == STEPS.len() as u32 + rounds() * AGAIN.len() as u32 {
        finish(next);
    }
    if next == 0 {
        // SAFETY: only for this test, and the kernel has not started.
        unsafe { timer::set(WRAP - 10_000_000) };
    }
    static THREADS: [&Thread; 2] = [&TESTS, &URGENT];
    // Long enough for the tests that survive, and short enough for the step that hangs.
    watchdog::start(if next == hang { 2 } else { 60 });
    start(&THREADS)
}

/// Checks what the last step has left behind.
fn look_back(ended: u32, new: Option<Record>) {
    let hang = ended as usize == HANG;
    let Step {
        name,
        record: wanted,
        ..
    } = *step_at(ended);
    let reason = if hang {
        Reset::RtcWatchdog
    } else {
        Reset::Software
    };
    let ok = reset::reason() == reason
        && match (&new, wanted) {
            (None, None) => true,
            (Some(r), Some((thread, message))) => {
                // For core 1, the message ends with the thread of core 0, unless there is no room for all of that.
                let (on_1, text) = (r.thread.as_str() == "core 1", r.message.as_str());
                let note = " (core 0 ran \"";
                let whole = text.contains(note) && text.ends_with("\")");
                let no_room =
                    !text.contains(" (core") && text.len() + note.len() + "urgent\")".len() > 120;
                r.kind == if hang { Kind::Watchdog } else { Kind::Panic }
                    && (thread.is_empty() || r.thread.as_str() == thread)
                    && text.contains(message)
                    && (hang || r.stack.size == 4096 && (1..=4096).contains(&r.stack.used))
                    && if on_1 {
                        whole || no_room
                    } else {
                        !text.contains(note)
                    }
            }
            _ => false,
        };
    if (ended as usize) < STEPS.len() || !ok {
        check(name, ok);
    }
    if !ok && ended as usize >= STEPS.len() {
        let kind = (ended as usize - STEPS.len()) % AGAIN.len();
        // SAFETY: as in `step`, and nothing runs yet.
        unsafe {
            let wrong = (&raw const KEPT.wrong[kind]).read_volatile();
            (&raw mut KEPT.wrong[kind]).write_volatile(wrong + 1);
        }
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
    // SAFETY: as above.
    let wrong = unsafe { (&raw const KEPT.wrong).read_volatile() };
    for (step, wrong) in AGAIN.iter().zip(wrong) {
        println!("     {wrong} of {} wrong: {}", rounds(), step.name);
    }
    println!("     {starts} starts");
    println!(
        "second core tests done, {}",
        match (failed, reset::emulated()) {
            (true, _) => "FAILED",
            (false, true) => "3 skipped, the others passed",
            (false, false) => "all passed",
        }
    );
    loop {
        core::hint::spin_loop();
    }
}
