//! Measures the second core on the board: starting, parking and releasing it, flash windows, a long calculation, and
//! the repair of fault 3.15. Then it tries to raise that fault, without the repair and with it. Nothing has to be wired
//! to the board. It erases the reserved 4 KiB of the flash layout about 1,040 times.
//!
//! `scripts/run.sh second-core-bench 560 "second core bench done"`
//!
//! With the feature `starts`, it only starts core 1 again and again, 1,000 times:
//!
//! `AURIS_FEATURES=example-esp32-second-core-bench/starts scripts/run.sh second-core-bench 1500 "second core tests done"`
//!
//! It crashes on purpose. The script expects that because of these last words.
//!
//! Times from the emulator mean nothing, so this is not for the emulator.
#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]

use core::{
    arch::asm,
    cell::UnsafeCell,
    hint::black_box,
    panic::PanicInfo,
    sync::atomic::{AtomicU32, Ordering::SeqCst},
};

use auris_boot::Flash;
use auris_chip_esp32::{
    TEST_SECTOR, cpu,
    flash::RomFlash,
    interrupt::Source,
    reset::{self, Reset},
    second_core as chip, timer, watchdog,
};
use auris_kernel::*;
use auris_kernel_esp32::{
    crash,
    flash::WindowedFlash,
    second_core::{self, SecondCoreCx, SecondCoreStack},
};
use auris_runtime_esp32::println;

mod collide;
mod label;

use collide::WAYS;
use label::Simulated;

auris_runtime_esp32::entry!(main);

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    crash::on_panic(info)
}

const CYCLES_PER_US: u32 = 240;

/// What core 1 does. The lowest byte is one of these, and the rest goes with [`COLLIDE`].
static ORDER: AtomicU32 = AtomicU32::new(IDLE);
/// Runs a short loop in flash, as core 0 does while it waits. Its code fits into the cache.
const IDLE: u32 = 0;
/// Adds up the times in which it stood still, in [`STILL`].
const LOOK: u32 = 1;
const LABEL: u32 = 2;
/// Misses its cache all the time, as [`WAYS`] says.
const COLLIDE: u32 = 3;
/// Checks a label code, goes through [`collide`], and adds up constants, again and again. All results have to be right.
const CHECK: u32 = 4;
/// The three ways in which core 1 ends the program.
const RESTART: u32 = 5;
const PANIC: u32 = 6;
const HANG: u32 = 7;

static DONE: AtomicU32 = AtomicU32::new(0);
static RESULT: AtomicU32 = AtomicU32::new(0);
/// The cycles of all gaps, the longest one, and how many there were.
static STILL: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
static ROUNDS: AtomicU32 = AtomicU32::new(0);
static LONGEST: AtomicU32 = AtomicU32::new(0);
static FIRST: AtomicU32 = AtomicU32::new(0);
static STACK_1: SecondCoreStack<16384> = SecondCoreStack::new();

/// Flash that only lies in RAM, one for each core.
struct Pretended(UnsafeCell<Simulated>);
// SAFETY: only the core with this number uses it, and only one thread there.
unsafe impl Sync for Pretended {}
static PRETENDED: [Pretended; 2] = [const { Pretended(UnsafeCell::new(Simulated([0; 32768]))) }; 2];

fn label_code() -> u32 {
    // SAFETY: see `Pretended`.
    label::check_code(unsafe { &mut *PRETENDED[cpu::number()].0.get() })
}

fn work(_: SecondCoreCx) -> ! {
    FIRST.store(timer::now() as u32, SeqCst);
    loop {
        let order = ORDER.load(SeqCst);
        match order & 0xFF {
            LABEL => {
                RESULT.store(label_code(), SeqCst);
                ORDER.store(IDLE, SeqCst);
                DONE.fetch_add(1, SeqCst);
            }
            LOOK => {
                let gaps = look(|| ORDER.load(SeqCst) == LOOK);
                STILL
                    .iter()
                    .zip(gaps)
                    .for_each(|(to, n)| to.store(n, SeqCst));
                DONE.fetch_add(1, SeqCst);
            }
            COLLIDE => {
                let way = &WAYS[order as usize >> 8];
                let longest = collide::rounds(1, way, BATCH, 0x5EED_0001 + ROUNDS.load(SeqCst));
                LONGEST.fetch_max(longest, SeqCst);
                ROUNDS.fetch_add(BATCH, SeqCst);
            }
            CHECK => {
                label_code();
                collide::rounds(1, &WAYS[0], BATCH, 1);
                assert!(
                    collide::sum() == collide::SUM,
                    "core 1 read wrong constants"
                );
                DONE.fetch_add(1, SeqCst);
            }
            RESTART => watchdog::reset(),
            PANIC => panic!("core 1 on purpose"),
            HANG => {
                // SAFETY: hangs for good, which is the point.
                unsafe { asm!("rsil {0}, 5", out(reg) _) };
                DONE.fetch_add(1, SeqCst);
                loop {
                    core::hint::spin_loop();
                }
            }
            _ => {}
        }
    }
}

/// Looks at the cycle counter again and again. What takes longer than a few turns of this loop is a gap.
#[inline(never)]
fn look(goes_on: impl Fn() -> bool) -> [u32; 3] {
    let (mut sum, mut longest, mut count) = (0, 0, 0);
    let mut last = cpu::cycles();
    while goes_on() {
        let now = cpu::cycles();
        let gap = now.wrapping_sub(last);
        if gap > 500 {
            sum += gap;
            count += 1;
            longest = longest.max(gap);
        }
        last = now;
    }
    [sum, longest, count]
}

fn tell(what: &str, mut times: impl Iterator<Item = u32>) {
    let first = times.next().unwrap();
    let (mut n, mut sum, mut low, mut high) = (1u32, u64::from(first), first, first);
    for t in times {
        n += 1;
        sum += u64::from(t);
        low = low.min(t);
        high = high.max(t);
    }
    let ns = |cycles: u64| cycles * 1000 / u64::from(CYCLES_PER_US);
    let average = ns(sum / u64::from(n));
    let [low, high] = [low, high].map(|n| ns(u64::from(n)));
    println!("result {what}: {average} ns on average, {low} to {high}, {n} times");
}

fn cycles_of<R>(work: impl FnOnce() -> R) -> u32 {
    let begin = cpu::cycles();
    black_box(work());
    cpu::cycles().wrapping_sub(begin)
}

/// Windows that do nothing, and the four that use flash. `when` says what core 1 does.
#[inline(never)]
fn windows(cx: &ThreadCx, when: &str) {
    println!("     {when}:");
    let mut flash = WindowedFlash::new(cx, unsafe { RomFlash::new() });
    let at = TEST_SECTOR.start;
    let mut page = [0x3C; 256];
    tell(
        "an empty flash window",
        (0..2000).map(|_| cycles_of(|| flash_window(cx, || ()))),
    );
    tell(
        "reading 4 bytes",
        (0..2000).map(|_| cycles_of(|| flash.read(at, &mut page[..4]))),
    );
    tell(
        "reading 256 bytes",
        (0..2000).map(|_| cycles_of(|| flash.read(at, &mut page))),
    );
    tell(
        "erasing 4 KiB",
        (0..20).map(|_| cycles_of(|| flash.erase_sector(at))),
    );
    tell(
        "writing 256 bytes",
        (0..16).map(|n| cycles_of(|| flash.program(at + 256 * n, &page))),
    );
}

/// The work of core 0 beside a long calculation. Code and constants in flash, which fit into the cache.
#[inline(never)]
fn unit(seed: u32) -> u32 {
    static TABLE: [u32; 256] = {
        let mut table = [0x9E37_79B9u32; 256];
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

/// How many units core 0 does while `goes_on`, and in how many microseconds.
fn units(goes_on: impl Fn() -> bool) -> (u32, u32) {
    let begin = timer::now();
    let mut n = 0;
    while goes_on() {
        black_box(unit(n));
        n += 1;
    }
    (n, (timer::now() - begin) as u32)
}

fn per_second((n, us): (u32, u32)) -> u64 {
    u64::from(n) * 1_000_000 / u64::from(us)
}

fn for_ms(ms: u64) -> impl Fn() -> bool {
    let end = timer::now() + ms * 1000;
    move || timer::now() < end
}

/// What core 0 does alone, before core 1 has started.
fn alone(cx: &ThreadCx) {
    windows(cx, "core 1 has not started");
    let took = [(); 3].map(|()| label_code());
    println!("result label code on core 0, core 1 in reset: {took:?} us");
    println!(
        "result work of core 0, core 1 in reset: {} units a second",
        per_second(units(for_ms(1000)))
    );
}

fn together(cx: &ThreadCx) {
    let begin = timer::now() as u32;
    second_core::start(cx, &STACK_1, work);
    let returned = timer::now() as u32;
    println!(
        "result start: core 1 runs the program after {} us, and `start` returns after {} us",
        FIRST.load(SeqCst) - begin,
        returned - begin
    );

    let wrong = [!0, 0].map(fill_old);
    println!(
        "result the ROM's old RAM for core 1, {} bytes: {wrong:?} words wrong at once",
        OLD.1 - OLD.0
    );

    // Alone on core 0, so that only level 4 comes in between.
    let mut parks = [0; 1000];
    let mut goes = [0; 1000];
    for (park, go) in parks.iter_mut().zip(&mut goes) {
        let held = cpu::mask();
        *park = cycles_of(chip::park);
        *go = cycles_of(chip::unpark);
        // SAFETY: from `mask` above.
        unsafe { cpu::restore(held) };
    }
    tell("parking core 1", parks.into_iter());
    tell("releasing core 1", goes.into_iter());
    windows(cx, "core 1 runs from flash");

    let took = [(); 3].map(|()| label_code());
    println!("result label code on core 0, core 1 in a short loop: {took:?} us");
    println!(
        "result work of core 0, core 1 in a short loop: {} units a second",
        per_second(units(for_ms(1000)))
    );
    for _ in 0..3 {
        let before = DONE.load(SeqCst);
        ORDER.store(LABEL, SeqCst);
        let work = units(|| DONE.load(SeqCst) == before);
        println!(
            "result label code on core 1: {} us, meanwhile core 0 did {} units a second",
            RESULT.load(SeqCst),
            per_second(work)
        );
    }
    cost_of_repair();
    signals();
    erases(cx);
    let stack = second_core::stack_use();
    println!("     core 1 used {} of {} bytes", stack.used, stack.size);
    println!(
        "result the ROM's old RAM for core 1: {} words changed since the start of core 1",
        wrong_old(0)
    );
}

/// How long each core stands still for the repair of fault 3.15, in one second with it and one without.
fn cost_of_repair() {
    for on in [false, true] {
        // SAFETY: on core 0, and only for a second.
        unsafe { chip::set_repair(on) };
        let before = DONE.load(SeqCst);
        ORDER.store(LOOK, SeqCst);
        let held = cpu::mask();
        let zero = look(for_ms(1000));
        // SAFETY: from `mask` above.
        unsafe { cpu::restore(held) };
        ORDER.store(IDLE, SeqCst);
        while DONE.load(SeqCst) == before {}
        let one = [0, 1, 2].map(|i| STILL[i].load(SeqCst));
        for (core, [sum, longest, count]) in [zero, one].into_iter().enumerate() {
            println!(
                "result {} the repair, core {core} stood still {count} times in a second, {} us together, {} ns at most",
                if on { "with" } else { "without" },
                sum / CYCLES_PER_US,
                u64::from(longest) * 1000 / u64::from(CYCLES_PER_US),
            );
        }
    }
}

/// Each stop of core 1 is a signal through the registers of fault 3.16. A lost one ends in a panic after 10 ms. Core 0 also
/// uses the registers next to it all the time, and core 1 none of them.
fn signals() {
    const SIGNALS: u32 = 10_000_000;
    const BATCH: u32 = 10_000;
    let begin = timer::now();
    for _ in 0..SIGNALS / BATCH {
        let held = cpu::mask();
        for _ in 0..BATCH {
            Source::SOFTWARE[2].raise();
            chip::park();
            Source::SOFTWARE[2].clear();
            chip::unpark();
        }
        // SAFETY: from `mask` above.
        unsafe { cpu::restore(held) };
        watchdog::feed();
    }
    let ms = (timer::now() - begin) / 1000;
    println!("result {SIGNALS} signals to core 1 in {ms} ms, and none was lost");
}

/// Writes flash again and again, while core 1 calculates with code and constants from flash. A wrong result there ends in
/// a panic.
#[inline(never)]
fn erases(cx: &ThreadCx) {
    const ERASES: u32 = 1000;
    let mut flash = WindowedFlash::new(cx, unsafe { RomFlash::new() });
    let begin = timer::now();
    let before = DONE.load(SeqCst);
    ORDER.store(CHECK, SeqCst);
    let mut wrong = 0;
    let mut read = [0; 256];
    for n in 0..ERASES {
        let at = TEST_SECTOR.start + n % 16 * 256;
        flash.erase_sector(TEST_SECTOR.start).unwrap();
        flash.read(at, &mut read).unwrap();
        wrong += u32::from(read != [0xFF; 256]);
        let data = [n as u8 ^ (n >> 8) as u8 ^ 0x55; 256];
        flash.program(at, &data).unwrap();
        flash.read(at, &mut read).unwrap();
        wrong += u32::from(read != data);
        cx.sleep(Duration::from_millis(1 + u64::from(n % 3)));
        watchdog::feed();
    }
    ORDER.store(IDLE, SeqCst);
    let ms = (timer::now() - begin) / 1000;
    cx.sleep(Duration::from_millis(500));
    println!(
        "result {ERASES} erases and {ERASES} pages in {ms} ms, {wrong} of {} reads wrong, and core 1 was right {} times",
        2 * ERASES,
        DONE.load(SeqCst) - before
    );
}

/// The ROM's old RAM around its stack for core 1.
const OLD: (usize, usize) = (0x3FFE_4350, 0x3FFE_7E30);

/// Fills it, and returns how many words are not right when it reads them again. `flip` is 0, or all bits.
fn fill_old(flip: u32) -> usize {
    for at in (OLD.0..OLD.1).step_by(4) {
        // SAFETY: core 1 has left the ROM, and we use only a part of it, for a report of a crash.
        unsafe { (at as *mut u32).write_volatile(old_pattern(at) ^ flip) };
    }
    wrong_old(flip)
}
fn wrong_old(flip: u32) -> usize {
    (OLD.0..OLD.1)
        .step_by(4)
        // SAFETY: data RAM can always be read.
        .filter(|&at| unsafe { (at as *const u32).read_volatile() } != old_pattern(at) ^ flip)
        .count()
}
fn old_pattern(at: usize) -> u32 {
    (at as u32).wrapping_mul(0x9E37_79B9)
}

const BATCH: u32 = 1000;
const COLLIDE_S: u64 = 20;

/// This memory keeps its contents through a restart.
#[repr(C)]
struct Kept {
    /// The next try, or 0 for the measurements.
    next: u32,
    rounds: u32,
    /// Starts that did not come after the right end of the program.
    wrong: u32,
}
#[unsafe(link_section = ".rtc_slow.second_core_bench")]
static mut KEPT: Kept = Kept {
    next: 0,
    rounds: 0,
    wrong: 0,
};

fn way_and_repair(number: u32) -> (usize, bool) {
    ((number as usize - 1) / 2, number % 2 == 0)
}

/// Both cores miss in the same set of their caches all the time, and core 0 masks its interrupts. If they lock up, the
/// watchdog resets the chip. With the repair, a round would take up to 20 ms longer instead.
fn collide_all(cx: &ThreadCx, first: u32) {
    for number in first..=2 * WAYS.len() as u32 {
        let (way, on) = way_and_repair(number);
        // SAFETY: only this thread writes it, and any content is valid.
        unsafe { (&raw mut KEPT.next).write_volatile(number) };
        cx.sleep(Duration::from_millis(100));
        watchdog::start(3);
        // SAFETY: on core 0. Without the repair, the watchdog ends a lock-up.
        unsafe { chip::set_repair(on) };
        let [before, missed] = chip::repairs();
        ROUNDS.store(0, SeqCst);
        LONGEST.store(0, SeqCst);
        ORDER.store(COLLIDE | (way as u32) << 8, SeqCst);
        let end = timer::now() + COLLIDE_S * 1_000_000;
        let (mut mine, mut longest, mut sum) = (0u32, 0, 0u64);
        while timer::now() < end {
            let held = cpu::mask();
            let begin = cpu::cycles();
            longest = longest.max(collide::rounds(0, &WAYS[way], BATCH, mine ^ 0x1234_5671));
            sum += u64::from(cpu::cycles().wrapping_sub(begin));
            // SAFETY: from `mask` above.
            unsafe { cpu::restore(held) };
            mine += BATCH;
            // SAFETY: as above.
            unsafe { (&raw mut KEPT.rounds).write_volatile(mine) };
            watchdog::feed();
        }
        ORDER.store(IDLE, SeqCst);
        // SAFETY: on core 0.
        unsafe { chip::set_repair(true) };
        watchdog::start(9);
        let [after, missed_after] = chip::repairs();
        println!(
            "result {} the repair, {}: no lock-up in {COLLIDE_S} s. {mine} and {} rounds of 4 lines of code and 4 of \
             constants, {} cycles each, the longest {} and {} us, {} repairs, {} missed",
            if on { "with" } else { "without" },
            WAYS[way].name,
            ROUNDS.load(SeqCst),
            sum / u64::from(mine),
            longest / CYCLES_PER_US,
            LONGEST.load(SeqCst) / CYCLES_PER_US,
            after - before,
            missed_after - missed,
        );
    }
}

const STARTS: u32 = 1000;

/// How the program ends at each start: mostly a restart by one core, while both run from flash and miss their caches.
#[derive(Clone, Copy, PartialEq, Debug)]
enum End {
    Restart(usize),
    Panic(usize),
    BothHang,
}
fn end(start: u32) -> End {
    match start % 50 {
        0 => End::BothHang,
        n @ (1 | 2) => End::Panic(n as usize - 1),
        n => End::Restart(n as usize % 2),
    }
}

/// Starts core 1, and ends the program. The next start looks at how that went.
fn starts(cx: &ThreadCx, start: u32, record: Option<&auris_crash::Record>) -> ! {
    if start > 0 {
        let ended = end(start - 1);
        let kind = record.map(|r| r.kind);
        let reason = reset::reason();
        let ok = match ended {
            End::Restart(_) => reason == Reset::Software && kind.is_none(),
            End::Panic(_) => reason == Reset::Software && kind == Some(auris_crash::Kind::Panic),
            End::BothHang => reason == Reset::RtcWatchdog,
        };
        if !ok {
            println!("     start {start}: wrong after {ended:?}, {reason:?}, {kind:?}");
            // SAFETY: only this thread uses it, and any content is valid.
            unsafe {
                (&raw mut KEPT.wrong).write_volatile((&raw const KEPT.wrong).read_volatile() + 1)
            };
        }
    }
    if start == STARTS {
        // SAFETY: as above.
        let wrong = unsafe { (&raw const KEPT.wrong).read_volatile() };
        let count = |of: fn(End) -> bool| (0..STARTS).filter(|&n| of(end(n))).count();
        println!(
            "result {STARTS} starts of core 1 in a row, after {} restarts, {} panics and {} hangs of both cores: {wrong} wrong",
            count(|end| matches!(end, End::Restart(_))),
            count(|end| matches!(end, End::Panic(_))),
            count(|end| end == End::BothHang),
        );
        finish(
            cx,
            if wrong == 0 {
                "second core tests done, all passed"
            } else {
                "second core tests done, FAILED"
            },
        );
    }
    if start.is_multiple_of(100) {
        println!("     start {start}");
    }
    // SAFETY: as above.
    unsafe { (&raw mut KEPT.next).write_volatile(start + 1) };
    // It panics if core 1 does not come.
    second_core::start(cx, &STACK_1, work);
    ORDER.store(COLLIDE, SeqCst);
    while ROUNDS.load(SeqCst) == 0 {}
    // At another moment of its round each time.
    let until = timer::now() + u64::from(start * 7 % 97);
    while timer::now() < until {}
    match end(start) {
        End::Restart(0) => watchdog::reset(),
        End::Panic(0) => panic!("core 0 on purpose"),
        End::Restart(_) => ORDER.store(RESTART, SeqCst),
        End::Panic(_) => ORDER.store(PANIC, SeqCst),
        End::BothHang => {
            watchdog::start(1);
            let before = DONE.load(SeqCst);
            ORDER.store(HANG, SeqCst);
            while DONE.load(SeqCst) == before {}
            // SAFETY: as on core 1.
            unsafe { asm!("rsil {0}, 5", out(reg) _) };
        }
    }
    loop {
        collide::rounds(0, &WAYS[0], BATCH, 1);
    }
}

fn finish(cx: &ThreadCx, words: &str) -> ! {
    watchdog::stop();
    println!("{words}");
    loop {
        cx.sleep(Duration::from_millis(1000));
    }
}

static BENCH: Thread = {
    static STACK: Stack<24576> = Stack::new();
    Thread::new("bench", Priority::new(5), &STACK, bench)
};

fn bench(cx: ThreadCx) -> ! {
    // SAFETY: only this thread uses it from here on, and any content is valid.
    let next = unsafe { (&raw const KEPT.next).read_volatile() };
    if cfg!(feature = "starts") {
        // SAFETY: `main` has written it before the kernel started, and nobody writes it now.
        let record = unsafe { (*(&raw const RECORD)).as_ref() };
        starts(&cx, next, record);
    }
    if next == 0 {
        println!(
            "settings second-core-bench, flash with two data lines at 40 MHz, both cores at 240 MHz"
        );
        alone(&cx);
        watchdog::start(9);
        together(&cx);
        collide_all(&cx, 1);
    } else {
        let (way, on) = way_and_repair(next);
        // SAFETY: as above.
        let rounds = unsafe { (&raw const KEPT.rounds).read_volatile() };
        println!(
            "result {} the repair, {}: LOCK-UP after {rounds} rounds, reset by {:?}",
            if on { "with" } else { "without" },
            WAYS[way].name,
            reset::reason()
        );
        second_core::start(&cx, &STACK_1, work);
        collide_all(&cx, next + 1);
    }
    finish(&cx, "second core bench done");
}

static mut RECORD: Option<auris_crash::Record> = None;

fn main() -> ! {
    watchdog::start(9);
    // SAFETY: nothing else uses flash commands, and the kernel has not started.
    unsafe { RECORD = crash::collect(&mut RomFlash::new()).unwrap() };
    if reset::reason() == Reset::PowerOn {
        // SAFETY: no thread runs yet.
        unsafe {
            (&raw mut KEPT.next).write_volatile(0);
            (&raw mut KEPT.wrong).write_volatile(0);
        }
    }
    static THREADS: [&Thread; 1] = [&BENCH];
    start(&THREADS)
}
