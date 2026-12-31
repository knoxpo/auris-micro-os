//! Panics while eight PWM outputs are on, and shows what the pins do from then until the next start has
//! set them up again. On a bare board, with nothing wired to pins 4, 12 to 15, 25 to 27 and 33:
//!
//! `scripts/run.sh panic-test 40 "panic tests done"`
//!
//! The processor restarts, so it cannot look by itself. The coprocessor of the chip can: see `watcher`.
//! It looks about every 4 us, and what is shorter can escape it. It only sees some of the pins, and through
//! the whole restart only those whose input is on after a reset: 0, 2, 4 and 12 to 15. Pins 25 to 27 read
//! low then, whatever they are. So the next start looks at these before it sets them up. If the RTC
//! watchdog resets the chip, nothing is seen, because that stops the coprocessor too.
#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]

use core::{
    arch::asm,
    hint::black_box,
    panic::PanicInfo,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use auris_chip_esp32::{
    console::Console,
    pin::Pin,
    pwm::Pwm,
    reg,
    reset::{self, Reset},
    timer, watchdog,
};
use auris_kernel::{Duration, Priority, Stack, Thread, ThreadCx, start};
use auris_kernel_esp32::crash;
use auris_runtime_esp32::println;
use embedded_hal::pwm::SetDutyCycle;

mod watcher;

auris_runtime_esp32::entry!(main);

const fn pin(number: u8) -> Pin {
    Pin::new(number).expect("exists")
}

/// High from just before the panic.
const MARK: Pin = pin(33);

struct Output {
    pin: Pin,
    /// Whether the coprocessor sees it during the restart too.
    seen: bool,
    active_low: bool,
    timer: u8,
    /// In percent.
    duty: u8,
}
const fn output(number: u8, active_low: bool, timer: u8, duty: u8) -> Output {
    Output {
        pin: pin(number),
        seen: number < 16,
        active_low,
        timer,
        duty,
    }
}
const FREQUENCIES_HZ: [u32; 2] = [25_000, 1000];
/// After a reset, the chip itself pulls 4, 12 and 13 down and 14 and 15 up, and lets go of the others.
/// So for 4, 12 and 15 it pulls towards on.
static OUTPUTS: [Output; 8] = [
    output(4, true, 0, 100),
    output(12, true, 0, 100),
    output(13, false, 0, 100),
    output(14, true, 0, 100),
    output(15, false, 0, 100),
    output(25, false, 1, 100),
    output(26, true, 1, 100),
    // This one switches on and off all the time.
    output(27, false, 1, 50),
];

/// The ways to end, one for each start.
const ENDS: [&str; 4] = [
    "a panic in a program with crash records",
    "a panic in a program without them",
    "a panic with all interrupts masked",
    "an exception",
];

/// What stays through the restart.
#[repr(C)]
struct Kept {
    /// Which end this is, plus [`MAGIC`]. Anything else after power came on.
    end: u32,
    failed: u32,
}
const MAGIC: u32 = 0x5AFE_0000;
#[unsafe(link_section = ".rtc_slow.panic_test")]
static mut KEPT: Kept = Kept { end: 0, failed: 0 };

/// The end that this start leads to.
static END: AtomicU32 = AtomicU32::new(0);

fn check(passed: bool, name: &str) {
    println!("{} {name}", if passed { "pass" } else { "FAIL" });
    if !passed {
        // SAFETY: only the one thread uses it.
        unsafe { KEPT.failed += 1 };
    }
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    if END.load(Relaxed) == 1 {
        auris_runtime_esp32::on_panic(info)
    }
    crash::on_panic(info)
}

static TEST_STACK: Stack<8192> = Stack::new();
static TEST: Thread = Thread::new("test", Priority::new(10), &TEST_STACK, test);

fn main() -> ! {
    // The bootloader's watchdog gives a program 9 seconds.
    watchdog::stop();
    println!("\npanic test, {:?}", reset::reason());
    static THREADS: [&Thread; 1] = [&TEST];
    start(&THREADS)
}

/// Whether pins 25 to 27 are off before anybody has set them up. Switches on their inputs and nothing else.
fn others_are_off() -> bool {
    /// Those of pins 25, 26 and 27 follow each other.
    const PADS: usize = 0x3FF4_9024;
    const INPUT_ON: u32 = 1 << 9;
    for pad in 0..3 {
        let at = PADS + 4 * pad;
        // SAFETY: changes nothing but these inputs, before anybody has the pins.
        unsafe { reg::write(at, reg::read(at) | INPUT_ON) };
    }
    let until = timer::now() + 100;
    while timer::now() < until {}
    let mut others = OUTPUTS.iter().filter(|output| !output.seen);
    others.all(|output| output.pin.read() == output.active_low)
}

fn test(cx: ThreadCx) -> ! {
    let others = others_are_off();
    let outputs = core::array::from_fn(|index| {
        let output = &OUTPUTS[index];
        Pwm::new(
            output.pin,
            index as u8,
            output.timer,
            FREQUENCIES_HZ[usize::from(output.timer)],
            output.active_low,
        )
    });
    cx.sleep(Duration::from_millis(2));

    // SAFETY: only this thread uses it, and any content is valid.
    let last = unsafe { KEPT.end };
    let end = if reset::reason() == Reset::Software && last & 0xFFFF_0000 == MAGIC {
        // A last change of the mark. If the coprocessor does not note it, it stopped looking before now.
        MARK.output(false);
        wait_us(20);
        MARK.set(true);
        wait_us(20);
        watcher::stop();
        let end = last - MAGIC;
        look_back(end as usize);
        check(others, "GPIO25 to 27 are off when the next start begins");
        end + 1
    } else {
        // SAFETY: as above.
        unsafe { KEPT.failed = 0 };
        0
    };
    if end as usize == ENDS.len() {
        // SAFETY: as above.
        let failed = unsafe { KEPT.failed };
        // SAFETY: as above.
        unsafe { KEPT.end = 0 };
        match failed {
            0 => println!("panic tests done, all passed"),
            n => println!("panic tests done, FAILED: {n}"),
        }
        loop {
            cx.sleep(Duration::from_millis(1000));
        }
    }
    // SAFETY: as above.
    unsafe { KEPT.end = MAGIC + end };
    END.store(end, Relaxed);
    go(&cx, outputs, end)
}

/// How long the mark is high at first, to find out how long a look takes.
const KNOWN_US: u64 = 5000;

fn wait_us(us: u64) {
    let until = timer::now() + us;
    while timer::now() < until {}
}

/// Switches everything on, and ends.
fn go(cx: &ThreadCx, mut outputs: [Pwm; 8], end: u32) -> ! {
    MARK.output(false);
    watcher::start(OUTPUTS.iter().fold(watcher::bit(MARK), |all, output| {
        all | watcher::bit(output.pin)
    }));
    cx.sleep(Duration::from_millis(1));
    MARK.set(true);
    wait_us(KNOWN_US);
    MARK.set(false);

    for (pwm, output) in outputs.iter_mut().zip(&OUTPUTS) {
        let Ok(()) = pwm.set_duty_cycle_percent(output.duty);
    }
    cx.sleep(Duration::from_millis(5));
    println!("     restarting");
    Console::flush();
    MARK.set(true);
    match end {
        0 | 1 => panic!("on purpose, {}", black_box(end)),
        2 => {
            // SAFETY: masks all interrupts for good. The panic follows at once.
            unsafe { asm!("rsil {0}, 5", out(reg) _) };
            panic!("on purpose, {}", black_box(end))
        }
        _ => {
            // SAFETY: nothing is at this address, so the processor reports the read.
            let nothing = unsafe { black_box(0x8000_0000 as *const u32).read_volatile() };
            unreachable!("read {nothing}")
        }
    }
}

/// Goes through what the coprocessor saw. By now, the pins are set up again.
fn look_back(end: usize) {
    println!("\n{}", ENDS[end]);
    let mark = watcher::bit(MARK);
    let mut before = 0;
    let mut edges = watcher::notes()
        .filter(|(_, levels)| {
            let changed = (levels ^ before) & mark != 0;
            before = *levels;
            changed
        })
        .map(|(look, _)| look);
    let [up, down, panicked] = [(); 3].map(|()| edges.next().unwrap_or(0));
    check(
        up < down && down < panicked,
        "the coprocessor saw the pins and the mark",
    );
    let looks = down.saturating_sub(up).max(1);
    let us =
        |look: u32| (u64::from(look.saturating_sub(panicked)) * KNOWN_US / u64::from(looks)) as u32;
    println!("     a look takes {} ns", KNOWN_US as u32 * 1000 / looks);

    let (last, _) = watcher::notes().last().unwrap_or_default();
    println!(
        "     {} notes, the last one {} us after the mark",
        watcher::notes().count(),
        us(last)
    );
    // The change of the mark that the next start made is the last note. The restart takes longer than
    // 100 ms, so it is not the one from before the panic. A full list may have lost what came later.
    check(
        edges.last() == Some(last)
            && us(last) > 100_000
            && watcher::notes().count() < watcher::NOTES,
        "the coprocessor still looked when the next start had the pins",
    );
    let mut worst = 0;
    let mut quiet = true;
    for output in &OUTPUTS {
        let bit = watcher::bit(output.pin);
        let is_on = |levels: u32| (levels & bit != 0) != output.active_low;
        let was_on = watcher::notes()
            .any(|(look, levels)| (down + 1..panicked).contains(&look) && is_on(levels));
        let (mut off, mut times, mut longest) = (None, 0, 0);
        let mut since = Some(panicked);
        for (look, levels) in watcher::notes().filter(|(look, _)| *look >= panicked) {
            match (since, is_on(levels)) {
                (None, true) => {
                    since = Some(look);
                    times += 1;
                }
                (Some(start), false) => {
                    since = None;
                    if off.is_none() {
                        off = Some(us(look));
                    } else {
                        longest = longest.max(us(look) - us(start));
                    }
                }
                _ => {}
            }
        }
        println!(
            "     GPIO{} active {}: off after {} us",
            output.pin.number(),
            if output.active_low { "low" } else { "high" },
            off.unwrap_or(u32::MAX),
        );
        if output.seen {
            println!("       on again {times} times, for {longest} us at most");
        }
        worst = worst.max(off.unwrap_or(u32::MAX));
        quiet &= was_on && (times == 0 || !output.seen);
    }
    check(worst <= 100, "every output was off within 100 us");
    check(
        quiet,
        "each was on before, and GPIO4 and 12 to 15 stayed off until the next start had them",
    );
}
