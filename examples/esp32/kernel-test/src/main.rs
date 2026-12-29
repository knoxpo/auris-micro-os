//! Tests and measures the kernel on the chip.
#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]

mod mixed;
mod registers;
mod short;

use core::{
    arch::asm,
    hint::black_box,
    panic::PanicInfo,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use auris_boot::Flash;
use auris_chip_esp32::{
    TEST_SECTOR, cpu::cycles, flash::RomFlash, interrupt::Source, reset, watchdog,
};
use auris_kernel::*;
use auris_kernel_esp32::{
    flash::WindowedFlash,
    in_interrupt,
    measure::{Longest, take_longest},
};
use auris_runtime_esp32::{
    interrupt::{self, Level},
    println,
};

auris_runtime_esp32::entry!(main);

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    auris_runtime_esp32::on_panic(info)
}

const CPU_MHZ: u32 = 240;
/// A software interrupt of level 3. The tests raise it to act as a device.
const DEVICE: usize = 29;

static MODE: AtomicU32 = AtomicU32::new(GIVE_WAY);
const GIVE_WAY: u32 = 0;
const RELEASE: u32 = 1;
const NOTHING: u32 = 2;

static FROM_ISR: Semaphore = Semaphore::new(0);
/// Interrupts that asked for a switch. Whether one came is counted by the port.
static ASKED: AtomicU32 = AtomicU32::new(0);
static RAISED_AT: AtomicU32 = AtomicU32::new(0);
static ENTERED_AT: AtomicU32 = AtomicU32::new(0);

fn on_device() {
    ENTERED_AT.store(cycles(), Relaxed);
    // SAFETY: this is the handler of a level 3 interrupt.
    unsafe {
        in_interrupt(|isr| match MODE.load(Relaxed) {
            GIVE_WAY => {
                isr.give_way();
                ASKED.fetch_add(1, Relaxed);
            }
            RELEASE => {
                FROM_ISR.release_from_isr(isr);
            }
            _ => {}
        });
    }
}

fn raise() {
    RAISED_AT.store(cycles(), Relaxed);
    // SAFETY: raises the test interrupt, which `main` has enabled.
    unsafe { asm!("wsr.intset {0}", "rsync", in(reg) 1 << DEVICE) };
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}
fn after(cx: &ThreadCx, n: u64) -> Deadline {
    Deadline::at(cx.now() + ms(n))
}

macro_rules! thread {
    ($thread:ident, $name:literal, $priority:literal, $entry:expr) => {
        static $thread: Thread = {
            static STACK: Stack<4096> = Stack::new();
            Thread::new($name, Priority::new($priority), &STACK, $entry)
        };
    };
}

thread!(TEST, "test", 10, test);
thread!(FILL_A, "fill a", 5, |cx| fill(cx, 0x1234_5601));
thread!(FILL_B, "fill b", 5, |cx| fill(cx, 0xCAFE_BA0E));
thread!(PARTNER, "partner", 12, partner);
thread!(LOW, "low", 2, low);
thread!(MIDDLE, "middle", 6, middle);
thread!(HIGH, "high", 15, high);

static FILL: Semaphore = Semaphore::new(0);
static FILLED: Queue<u32, 2> = Queue::new();
const ROUNDS: u32 = 170_000;
/// Two threads, and three interrupts in each round of `check_registers`.
const RAISED: u32 = 2 * 3 * ROUNDS;
const _: () = assert!(RAISED > 1_000_000);

fn fill(cx: ThreadCx, pattern: u32) -> ! {
    loop {
        FILL.acquire(&cx, Deadline::NEVER).unwrap();
        // SAFETY: the interrupt is enabled, and the test has set its mode.
        let left = unsafe { registers::check_registers(pattern, ROUNDS) };
        FILLED.send(&cx, left, Deadline::NEVER).unwrap();
    }
}

static PING: Semaphore = Semaphore::new(0);
static PONG: AtomicU32 = AtomicU32::new(0);

fn partner(cx: ThreadCx) -> ! {
    loop {
        PING.acquire(&cx, Deadline::NEVER).unwrap();
        PONG.store(cycles(), Relaxed);
    }
}

static START: EventFlags = EventFlags::new();
static SHARED: Mutex<u32> = Mutex::new(0);
static WAITED: Queue<u64, 1> = Queue::new();

fn work(cx: &ThreadCx, n: u64) {
    // Counts time on the processor, not time on the clock.
    let mut left = n * 1000;
    let mut last = cx.now();
    while left > 0 {
        let now = cx.now();
        // A longer step means that another thread ran in between.
        left = left.saturating_sub((now - last).as_micros().min(20));
        last = now;
    }
}

fn low(cx: ThreadCx) -> ! {
    START.wait(&cx, Wait::Any(1), Deadline::NEVER).unwrap();
    let mut value = SHARED.lock(&cx, Deadline::NEVER).unwrap();
    START.set(&cx, 2);
    work(&cx, 5);
    *value += 1;
    drop(value);
    loop {
        cx.sleep(ms(1000));
    }
}

fn middle(cx: ThreadCx) -> ! {
    START.wait(&cx, Wait::Any(2), Deadline::NEVER).unwrap();
    cx.sleep(ms(1));
    work(&cx, 50);
    loop {
        cx.sleep(ms(1000));
    }
}

fn high(cx: ThreadCx) -> ! {
    START.wait(&cx, Wait::Any(2), Deadline::NEVER).unwrap();
    let start = cx.now();
    let value = *SHARED.lock(&cx, Deadline::NEVER).unwrap();
    assert_eq!(value, 1);
    WAITED
        .send(&cx, (cx.now() - start).as_micros(), Deadline::NEVER)
        .unwrap();
    loop {
        cx.sleep(ms(1000));
    }
}

/// Every check, and whether the emulator may skip it. A check that did not come, or came twice, is a failure.
/// The owner of the project has to agree before another one may be skipped.
const CHECKS: [(&str, bool); 29] = [
    ("a deadline that is ages away does not come", false),
    ("sleep", false),
    ("clock", false),
    ("semaphore and timeout", false),
    ("recursive mutex", false),
    ("queue", false),
    ("event flags", false),
    ("notification", false),
    ("release from an interrupt", false),
    ("priority inheritance in the trace", false),
    ("priority inheritance", false),
    ("nested interrupts, 1000 times", false),
    ("a queue wakes its receiver", false),
    ("registers survive a million switches", false),
    ("a switch waits while interrupts are masked", false),
    ("mixed switches change no register", false),
    ("mixed threads all end", false),
    ("a million mixed switches, and enough of every kind", false),
    ("a wait of a few microseconds ends", false),
    ("flash windows", false),
    ("a flash window lasts as long as an erase", true),
    ("in a flash window, only handlers in RAM run", false),
    ("a thread wakes right after a flash window", true),
    ("clock wrap", false),
    ("a crowd wakes in order", false),
    ("masked time is measured", false),
    ("thread sections within 10 us", true),
    ("interrupt sections within 10 us", true),
    ("switches within 10 us", true),
];
/// One bit for each of [`CHECKS`] that came.
static CAME: AtomicU32 = AtomicU32::new(0);
static PASSED: AtomicU32 = AtomicU32::new(0);
static FAILED: AtomicU32 = AtomicU32::new(0);
static SKIPPED: AtomicU32 = AtomicU32::new(0);

fn fail(name: &str, why: &str) {
    FAILED.fetch_add(1, Relaxed);
    println!("FAIL {name}{why}");
}

/// Notes that a check came. Returns whether it is in the list and is new.
fn came(name: &str) -> bool {
    let bit = CHECKS
        .iter()
        .position(|check| check.0 == name)
        .map_or(0, |n| 1 << n);
    bit != 0 && CAME.fetch_or(bit, Relaxed) & bit == 0
}

fn report(name: &str, passed: bool) {
    if !came(name) {
        fail(name, ": not in the list, or came twice");
    } else if !passed {
        fail(name, "");
    } else {
        PASSED.fetch_add(1, Relaxed);
        println!("pass {name}");
    }
}

/// Whether this is a test that the emulator cannot do. On a chip, nothing is skipped.
fn skip(name: &str, why: &str) -> bool {
    let skip = reset::emulated() && CHECKS.contains(&(name, true)) && came(name);
    if skip {
        SKIPPED.fetch_add(1, Relaxed);
        println!("skip {name}: the emulator {why}");
    }
    skip
}

/// A check that was lost says nothing by itself.
fn missing() {
    for (n, (name, _)) in CHECKS.iter().enumerate() {
        if CAME.load(Relaxed) & 1 << n == 0 {
            fail(name, ": never came");
        }
    }
}

fn test(cx: ThreadCx) -> ! {
    println!("kernel started, {} us", cx.now().as_micros());
    let mut longest = Longest::default();
    let parts: [(&str, fn(&ThreadCx)); 11] = [
        // Before anything else has a deadline.
        ("far deadlines", short::far),
        ("sleeping", sleeping),
        ("primitives", primitives),
        ("inheritance", inheritance),
        ("nested interrupts", nested_interrupts),
        ("benchmark", benchmark),
        ("registers", register_test),
        ("mixed switches", mixed::run),
        ("short waits", short::run),
        ("flash windows", flash_windows),
        ("the clock wrap", clock_wrap),
    ];
    for (name, part) in parts {
        part(&cx);
        let part = take_longest();
        show_longest(name, part);
        longest = longest.max(part);
    }
    longest = longest.max(crowd(&cx));
    show_longest("all of them", longest);
    // The crowd keeps the kernel busy for longer than this. Otherwise nobody has measured.
    let measured = |time| time >= CPU_MHZ;
    report(
        "masked time is measured",
        measured(longest.thread) && measured(longest.interrupt) && measured(longest.switch),
    );
    let limit = 10 * CPU_MHZ;
    for (name, time) in [
        ("thread sections within 10 us", longest.thread),
        ("interrupt sections within 10 us", longest.interrupt),
        ("switches within 10 us", longest.switch),
    ] {
        if !skip(name, "counts instructions, not time") {
            report(name, time <= limit);
        }
    }

    let threads = (0..MAX_THREADS).filter_map(info);
    threads.for_each(|t| println!("stack {}: {} of {}", t.name, t.stack_used, t.stack_size));
    missing();
    println!(
        "kernel tests done, {} passed, {} failed, {} skipped",
        PASSED.load(Relaxed),
        FAILED.load(Relaxed),
        SKIPPED.load(Relaxed)
    );
    loop {
        cx.sleep(ms(1000));
    }
}

fn show_longest(name: &str, l: Longest) {
    let ns = |cycles: u32| cycles * 1000 / CPU_MHZ;
    println!(
        "bench longest masked time in {name}: thread {} ns, interrupt {} ns, switch {} ns",
        ns(l.thread),
        ns(l.interrupt),
        ns(l.switch)
    );
}

fn sleeping(cx: &ThreadCx) {
    let mut late = 0;
    for n in 1..=50 {
        let until = cx.now() + Duration::from_micros(n * 137);
        cx.sleep_until(until);
        let now = cx.now();
        if now < until {
            late = u64::MAX;
        }
        late = late.max((now - until).as_micros());
    }
    println!("     50 sleeps, latest wake {late} us after the deadline");
    report("sleep", late < 100);
    let before = (cx.now(), cycles());
    cx.sleep(ms(100));
    let us = (cx.now() - before.0).as_micros();
    let by_cpu = u64::from(cycles().wrapping_sub(before.1) / CPU_MHZ);
    println!("     100 ms sleep: {us} us on the timer, {by_cpu} us by the processor clock");
    report("clock", us >= 100_000 && us.abs_diff(by_cpu) < 50);
}

static RECURSIVE: RecursiveMutex = RecursiveMutex::new();
static LOCKED: AtomicU32 = AtomicU32::new(0);

extern "C" fn try_to_lock(_: usize) -> ! {
    // SAFETY: the entry function of a thread.
    let cx = unsafe { ThreadCx::new() };
    let locked = RECURSIVE.lock(&cx, Deadline::NOW).is_ok();
    if locked {
        RECURSIVE.unlock(&cx);
    }
    LOCKED.store(1 + u32::from(locked), Relaxed);
    cx.exit()
}

/// Whether another thread gets the recursive mutex now.
fn others_can_lock() -> bool {
    static STACK: Stack<1536> = Stack::new();
    LOCKED.store(0, Relaxed);
    // SAFETY: only this function uses the stack. The thread is more urgent and never waits, so it has ended
    // when this returns.
    unsafe {
        spawn_raw(
            "other",
            Priority::new(11),
            (&raw const STACK).cast_mut().cast(),
            size_of_val(&STACK),
            try_to_lock,
            0,
        )
    }
    .unwrap();
    let locked = LOCKED.load(Relaxed);
    assert_ne!(locked, 0, "the other thread did not run at once");
    locked == 2
}

fn primitives(cx: &ThreadCx) {
    static S: Semaphore = Semaphore::with_max(1, 1);
    static Q: Queue<u32, 2> = Queue::new();
    static F: EventFlags = EventFlags::new();
    let start = cx.now();
    let ok = S.acquire(cx, Deadline::NOW).is_ok() && S.acquire(cx, after(cx, 5)).is_err();
    let waited = (cx.now() - start).as_micros();
    // It has room for one.
    let ok = ok && S.release(cx) && !S.release(cx);
    report(
        "semaphore and timeout",
        ok && (5000..5100).contains(&waited),
    );
    let mut ok = RECURSIVE.lock(cx, Deadline::NOW).is_ok();
    ok &= RECURSIVE.lock(cx, Deadline::NOW).is_ok() && !others_can_lock();
    RECURSIVE.unlock(cx);
    ok &= !others_can_lock();
    RECURSIVE.unlock(cx);
    ok &= others_can_lock();
    report("recursive mutex", ok);
    let ok = Q.send(cx, 1, Deadline::NOW).is_ok()
        && Q.send(cx, 2, Deadline::NOW).is_ok()
        && Q.send(cx, 3, after(cx, 2)) == Err(Full(3))
        && Q.receive(cx, Deadline::NOW) == Ok(1)
        && Q.receive(cx, Deadline::NOW) == Ok(2)
        && Q.receive(cx, after(cx, 2)) == Err(TimedOut);
    report("queue", ok);
    F.set(cx, 5);
    let ok = F.wait(cx, Wait::All(5), Deadline::NOW) == Ok(5)
        && F.wait(cx, Wait::All(7), after(cx, 1)) == Err(TimedOut);
    report("event flags", ok);
    cx.id().notify(cx, 9);
    report("notification", cx.wait_notification(Deadline::NOW) == Ok(9));

    MODE.store(RELEASE, Relaxed);
    let ok = FROM_ISR.acquire(cx, Deadline::NOW).is_err();
    raise();
    report(
        "release from an interrupt",
        ok && FROM_ISR.acquire(cx, after(cx, 1)).is_ok(),
    );
}

static OUTER: Semaphore = Semaphore::new(0);
static NESTED: AtomicU32 = AtomicU32::new(0);
const OUTER_SOURCE: Source = Source::SOFTWARE[1];

fn outer_handler() {
    OUTER_SOURCE.clear();
    // SAFETY: this is a level 1 handler.
    unsafe {
        in_interrupt(|isr| {
            let before = cycles();
            raise();
            // The level 3 handler has run if its time stamp is newer than `before`.
            let inside = ENTERED_AT.load(Relaxed).wrapping_sub(before) < 10_000;
            NESTED.store(u32::from(inside), Relaxed);
            OUTER.release_from_isr(isr);
        });
    }
}

/// A level 3 interrupt arrives during a level 1 handler, and both use the kernel.
fn nested_interrupts(cx: &ThreadCx) {
    MODE.store(RELEASE, Relaxed);
    interrupt::connect(OUTER_SOURCE, Level::One, outer_handler);
    let mut ok = true;
    for _ in 0..1000 {
        NESTED.store(0, Relaxed);
        OUTER_SOURCE.raise();
        ok &= OUTER.acquire(cx, after(cx, 1)).is_ok()
            && FROM_ISR.acquire(cx, after(cx, 1)).is_ok()
            && NESTED.load(Relaxed) == 1;
    }
    report("nested interrupts, 1000 times", ok);
}

fn inheritance(cx: &ThreadCx) {
    trace::start();
    START.set(cx, 1);
    let waited = WAITED.receive(cx, after(cx, 500));
    trace::stop();
    show_inheritance();
    println!("     high waited {waited:?} us, low needed 5000, middle ran 50000");
    report("priority inheritance", matches!(waited, Ok(w) if w < 6000));
    cx.sleep(ms(100));
}

/// `low` holds the mutex that `high` wants. It must get the priority of `high`, let go
/// before `middle` runs, and lose the priority again.
fn show_inheritance() {
    let named = |name| (0..MAX_THREADS).find(|&i| info(i).is_some_and(|t| t.name == name));
    let [low, middle, high] = ["low", "middle", "high"].map(|n| named(n).unwrap() as u8);
    let mut first = None;
    let mut step = 0;
    // Without `middle` ready to run, nothing could hold up `low`.
    let mut middle_ready = false;
    for entry in trace::entries() {
        let name = match entry.thread {
            t if t == low => "low",
            t if t == middle => "middle",
            t if t == high => "high",
            _ => continue,
        };
        let us = entry.at.wrapping_sub(*first.get_or_insert(entry.at)) / CPU_MHZ;
        println!("trace {us:6} us  {name:6} {:?}", entry.event);
        if name == "middle" {
            middle_ready = entry.event != trace::Event::Block;
        }
        step = match (step, name, entry.event) {
            (0, "low", trace::Event::Priority(15)) => 1,
            (1, "middle", trace::Event::Run) => 9,
            (1, "low", trace::Event::Priority(2)) if middle_ready => 2,
            (2, "high", trace::Event::Run) => 3,
            _ => step,
        };
    }
    report("priority inheritance in the trace", step == 3);
}

/// Writes flash while another thread and an interrupt keep working.
fn flash_windows(cx: &ThreadCx) {
    static HEARD: AtomicU32 = AtomicU32::new(0);
    on_flash_window(
        cx,
        Some(|window| {
            let add = match window {
                FlashWindow::Opens => 1,
                FlashWindow::Closed(_) => 1 << 16,
            };
            HEARD.fetch_add(add, Relaxed);
        }),
    );
    // SAFETY: nothing else uses flash commands, and the windows mask the interrupts.
    let mut flash = WindowedFlash::new(cx, unsafe { RomFlash::new() });
    let mut data = [0; 1024];
    let mut back = [0; 1024];
    // An earlier run has left the same data there. So first zeros, which only an erase takes away.
    let mut ok = flash.program(TEST_SECTOR.start, &data).is_ok();
    let started = cx.now();
    ok &= flash.erase_sector(TEST_SECTOR.start).is_ok();
    let erased = cx.now();
    ok &= flash.read(TEST_SECTOR.start, &mut back).is_ok() && back == [0xFF; 1024];
    for (n, byte) in data.iter_mut().enumerate() {
        *byte = (n * 7 + n / 256) as u8;
    }
    let blank = cx.now();
    ok &= flash.program(TEST_SECTOR.start, &data).is_ok();
    let programmed = cx.now();
    ok &= flash.read(TEST_SECTOR.start, &mut back).is_ok() && back == data;
    let longest = longest_flash_window(cx).as_micros();
    println!(
        "     erase {} us, program 1 KiB {} us, read {} us, longest window {longest} us",
        (erased - started).as_micros(),
        (programmed - blank).as_micros(),
        (cx.now() - programmed).as_micros(),
    );
    // One erase, and four pages written and read, each twice.
    let heard = HEARD.load(Relaxed);
    ok &= heard == 17 << 16 | 17;
    on_flash_window(cx, None);
    report("flash windows", ok);
    let name = "a flash window lasts as long as an erase";
    if !skip(name, "erases at once") {
        report(name, longest > 1000);
    }
    interrupts_in_window(cx, &mut flash);
}

const RAM_SOURCE: Source = Source::SOFTWARE[2];
const FLASH_SOURCE: Source = Source::SOFTWARE[3];
static IN_RAM: AtomicU32 = AtomicU32::new(0);
static IN_FLASH: AtomicU32 = AtomicU32::new(0);
static WAKES: AtomicU32 = AtomicU32::new(0);

#[unsafe(link_section = ".rwtext.kernel_test.in_ram")]
fn in_ram() {
    RAM_SOURCE.clear();
    IN_RAM.fetch_add(1, Relaxed);
}

fn in_flash() {
    FLASH_SOURCE.clear();
    IN_FLASH.fetch_add(1, Relaxed);
}

extern "C" fn wake_often(_: usize) -> ! {
    // SAFETY: the entry function of a thread.
    let cx = unsafe { ThreadCx::new() };
    while WAKES.fetch_add(1, Relaxed) < 100 {
        cx.sleep(ms(2));
    }
    cx.exit()
}

/// Handlers in RAM go on during a window, and the others wait. So do threads, also one whose
/// time comes while the cache is off.
fn interrupts_in_window(cx: &ThreadCx, flash: &mut WindowedFlash) {
    interrupt::connect(RAM_SOURCE, Level::Two, in_ram);
    interrupt::connect(FLASH_SOURCE, Level::Three, in_flash);
    let seen = || (IN_RAM.load(Relaxed), IN_FLASH.load(Relaxed));
    let inside = flash_window(cx, || {
        FLASH_SOURCE.raise();
        RAM_SOURCE.raise();
        let from = cycles();
        while cycles().wrapping_sub(from) < 500 {}
        seen()
    });
    report(
        "in a flash window, only handlers in RAM run",
        inside == (1, 0) && seen() == (1, 1),
    );

    let name = "a thread wakes right after a flash window";
    if skip(name, "erases at once") {
        return;
    }
    static STACK: Stack<2048> = Stack::new();
    // SAFETY: only this thread gets the stack, because this runs once.
    unsafe {
        spawn_raw(
            "wake often",
            Priority::new(11),
            (&raw const STACK).cast_mut().cast(),
            size_of_val(&STACK),
            wake_often,
            0,
        )
    }
    .unwrap();
    // Each of them lasts longer than the thread sleeps.
    let mut ok = true;
    for _ in 0..20 {
        let before = WAKES.load(Relaxed);
        ok &= flash.erase_sector(TEST_SECTOR.start).is_ok();
        ok &= WAKES.load(Relaxed) == before + 1;
    }
    cx.sleep(ms(300));
    report(name, ok && WAKES.load(Relaxed) == 101);
}

/// Sleeps across the moment when the lower half of the clock starts again at zero, 71
/// minutes after a reset.
fn clock_wrap(cx: &ThreadCx) {
    // The jump passes the deadlines of other threads.
    const WRAP: u64 = 1 << 32;
    let mut ok = cx.now().as_micros() < WRAP - 20_000;
    // SAFETY: a test, and forwards as was just checked.
    unsafe { auris_kernel_esp32::set_clock(WRAP - 20_000) };
    for until in [WRAP - 10_000, WRAP, WRAP + 10_000] {
        cx.sleep_until(Instant::from_micros(until));
        ok &= (until..until + 100).contains(&cx.now().as_micros());
    }
    static EMPTY: Semaphore = Semaphore::new(0);
    ok &= EMPTY.acquire(cx, after(cx, 5)).is_err();
    println!("     the clock is at {} us", cx.now().as_micros());
    report("clock wrap", ok);
}

struct Stats(u32, u32, u32);

fn measure(mut f: impl FnMut() -> u32) -> Stats {
    let mut stats = Stats(u32::MAX, 0, 0);
    const N: u32 = 1000;
    for _ in 0..N {
        let n = f();
        stats = Stats(stats.0.min(n), stats.1.max(n), stats.2 + n / 8);
    }
    stats.2 = stats.2 / N * 8;
    stats
}

fn show(name: &str, Stats(min, max, mean): Stats) {
    let ns = |cycles: u32| cycles * 1000 / CPU_MHZ;
    println!(
        "bench {name}: min {} ns, mean {} ns, max {} ns",
        ns(min),
        ns(mean),
        ns(max)
    );
}

fn benchmark(cx: &ThreadCx) {
    show(
        "reading the clock",
        measure(|| {
            let start = cycles();
            black_box(cx.now());
            cycles().wrapping_sub(start)
        }),
    );
    show(
        "empty measurement",
        measure(|| cycles().wrapping_neg().wrapping_add(cycles())),
    );
    show(
        "semaphore release to waiting thread",
        measure(|| {
            let start = cycles();
            PING.release(cx);
            PONG.load(Relaxed).wrapping_sub(start)
        }),
    );
    static FREE: Mutex<u32> = Mutex::new(0);
    show(
        "mutex lock and unlock, free",
        measure(|| {
            let start = cycles();
            *black_box(FREE.lock(cx, Deadline::NEVER).unwrap()) += 1;
            cycles().wrapping_sub(start)
        }),
    );
    MODE.store(NOTHING, Relaxed);
    show(
        "interrupt entry",
        measure(|| {
            raise();
            ENTERED_AT
                .load(Relaxed)
                .wrapping_sub(RAISED_AT.load(Relaxed))
        }),
    );
}

fn register_test(cx: &ThreadCx) {
    // The register test ends with interrupts that switch between the two threads.
    MODE.store(GIVE_WAY, Relaxed);
    ASKED.store(0, Relaxed);
    let before = mixed::kinds()[0][0];
    let start = cx.now();
    FILL.release(cx);
    FILL.release(cx);
    const LIMIT_MS: u64 = 60_000;
    let a = FILLED.receive(cx, after(cx, LIMIT_MS));
    let b = FILLED.receive(cx, after(cx, LIMIT_MS));
    let us = (cx.now() - start).as_micros();
    let asked = ASKED.load(Relaxed);
    // Only these two threads get interrupted here, so both sides of such a switch have all registers filled.
    let switches = mixed::kinds()[0][0] - before;
    println!(
        "     {switches} switches from an interrupted thread to another, after {asked} interrupts, in {} ms",
        us / 1000
    );
    println!("     rounds left {a:?} {b:?}");
    if reset::emulated() {
        println!("     not looked at: f64r_lo, f64r_hi and f64s, which the emulator does not have");
    }
    println!(
        "bench forced switch with register check: {} ns",
        us * 1000 / u64::from(switches.max(1))
    );
    // A receiver that nobody woke finds the item when its time is up.
    report("a queue wakes its receiver", us < LIMIT_MS * 1000);
    // The threads take turns, so only the last interrupt finds no other thread to switch to. A single
    // lost switch lets one of them end early, and is noticed too.
    report(
        "registers survive a million switches",
        (a, b) == (Ok(0), Ok(0)) && asked == RAISED && switches >= RAISED - 1,
    );
}

/// Fills every free place in the kernel.
const CROWD: usize = MAX_THREADS - 8;
static CROWD_FLAGS: EventFlags = EventFlags::new();
static CROWD_MUTEX: Mutex<u32> = Mutex::new(0);
static CROWD_DONE: Semaphore = Semaphore::new(0);
static CROWD_ROW: Semaphore = Semaphore::new(0);
/// How many have come out of the flags, and out of the semaphore.
static PLACES: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static QUEUED: AtomicU32 = AtomicU32::new(0);
static OUT_OF_ORDER: AtomicU32 = AtomicU32::new(0);

extern "C" fn one_of_many(number: usize) -> ! {
    // SAFETY: the entry function of a thread.
    let cx = unsafe { ThreadCx::new() };
    // The last one waits first, which is the slowest order for the kernel to sort out.
    let turn = (CROWD - 1 - number) as u64;
    cx.sleep(ms(1 + turn));
    CROWD_FLAGS
        .wait(&cx, Wait::Any(1), Deadline::NEVER)
        .unwrap();
    let next = |place: &AtomicU32| {
        if u64::from(place.fetch_add(1, Relaxed)) != turn {
            OUT_OF_ORDER.fetch_add(1, Relaxed);
        }
    };
    next(&PLACES[0]);
    // They come here in the opposite order of their places in the kernel.
    CROWD_ROW.acquire(&cx, Deadline::NEVER).unwrap();
    next(&PLACES[1]);
    // Then all of them wake at the same moment.
    let now = cx.now().as_micros();
    cx.sleep_until(Instant::from_micros((now / 20_000 + 2) * 20_000));
    let turn = QUEUED.fetch_add(1, Relaxed);
    let mut value = CROWD_MUTEX.lock(&cx, Deadline::NEVER).unwrap();
    if *value != turn {
        OUT_OF_ORDER.fetch_add(1, Relaxed);
    }
    *value += 1;
    drop(value);
    CROWD_DONE.release(&cx);
    cx.exit()
}

/// Wakes as many threads at once as the kernel can hold, by flags and by time, and lets
/// all of them wait for one mutex. Returns the longest masked times.
fn crowd(cx: &ThreadCx) -> Longest {
    static STACKS: [Stack<1536>; CROWD] = [const { Stack::new() }; CROWD];
    let mut longest = Longest::default();
    let mut step = |name| {
        let part = take_longest();
        show_longest(name, part);
        longest = longest.max(part);
    };
    let mut ids = [None; CROWD];
    for (number, stack) in STACKS.iter().enumerate() {
        // SAFETY: each stack is a static that only this thread gets, and this runs once.
        let id = unsafe {
            spawn_raw(
                "crowd",
                Priority::new(9),
                core::ptr::from_ref(stack).cast_mut().cast(),
                size_of_val(stack),
                one_of_many,
                number,
            )
        };
        ids[number] = Some(id.unwrap());
    }
    step("a crowd: starting");
    cx.sleep(ms(50));
    step("a crowd: starting to wait");
    let all_wait = || ids.iter().flatten().all(|id| id.is_blocked());
    let mut together = all_wait();
    let value = CROWD_MUTEX.lock(cx, Deadline::NEVER).unwrap();
    CROWD_FLAGS.set(cx, 1);
    step("a crowd: setting flags");
    cx.sleep(ms(5));
    for _ in 0..CROWD {
        CROWD_ROW.release(cx);
    }
    // All of them expire and then wait for the mutex, before this one lets go of it.
    cx.sleep(ms(60));
    step("a crowd: expiring");
    together &= all_wait() && QUEUED.load(Relaxed) == CROWD as u32;
    drop(value);
    step("a crowd: unlocking");
    let ended = (0..CROWD)
        .take_while(|_| CROWD_DONE.acquire(cx, after(cx, 100)).is_ok())
        .count();
    step("a crowd: ending");
    report(
        "a crowd wakes in order",
        ended == CROWD && together && OUT_OF_ORDER.load(Relaxed) == 0,
    );
    longest
}

fn main() -> ! {
    // The bootloader's watchdog gives a program 9 seconds, and this one takes longer.
    watchdog::stop();
    println!("\n{} {}, kernel tests", NAME, VERSION);
    interrupt::set_handler(DEVICE, on_device);
    interrupt::enable(1 << DEVICE);
    static THREADS: [&Thread; 7] = [&TEST, &FILL_A, &FILL_B, &PARTNER, &LOW, &MIDDLE, &HIGH];
    start(&THREADS)
}
