//! Measures the kernel against its performance targets. `scripts/benchmark.sh` runs it and
//! stores the results.
#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]

use core::{
    arch::asm,
    hint::black_box,
    sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
};

use auris_chip_esp32::console::Console;
use auris_kernel::*;
use auris_kernel_esp32::in_interrupt;
use esp_backtrace as _;
use esp_hal::{clock::CpuClock, main};
use esp_println::println;

esp_bootloader_esp_idf::esp_app_desc!();

const CPU_MHZ: u32 = 240;
/// The processor's own timer 1, which interrupts at level 3.
const TIMER: u32 = 1 << 15;
const SAMPLES: usize = 10_000;

fn cycles() -> u32 {
    let n: u32;
    // SAFETY: reads the cycle counter.
    unsafe { asm!("rsr.ccount {0}", out(reg) n) };
    n
}

/// Times in steps of 0.1 us, up to 100 us.
struct Histogram {
    counts: [u16; 1000],
    longest: u32,
}

impl Histogram {
    const fn new() -> Self {
        Self {
            counts: [0; 1000],
            longest: 0,
        }
    }
    fn add(&mut self, cycles: u32) {
        let step = (cycles / (CPU_MHZ / 10)) as usize;
        self.counts[step.min(999)] += 1;
        self.longest = self.longest.max(cycles);
    }
    /// The time that this share of the samples stays below, in nanoseconds.
    fn below(&self, percent: usize) -> u32 {
        let wanted = SAMPLES * percent / 100;
        let mut seen = 0;
        for (step, &count) in self.counts.iter().enumerate() {
            seen += usize::from(count);
            if seen >= wanted {
                return (step as u32 + 1) * 100;
            }
        }
        u32::MAX
    }
}

fn run(name: &str, limit_ns: Option<u32>, mut sample: impl FnMut() -> u32) {
    let mut times = Histogram::new();
    for _ in 0..SAMPLES {
        times.add(sample());
    }
    let (half, most) = (times.below(50), times.below(99));
    let longest = u64::from(times.longest) * 1000 / u64::from(CPU_MHZ);
    let verdict = match limit_ns {
        None => "",
        Some(limit) if most <= limit => ", target met",
        Some(_) => ", TARGET MISSED",
    };
    println!("result {name}: median {half} ns, 99% {most} ns, longest {longest} ns{verdict}");
}

static STOP: AtomicBool = AtomicBool::new(false);
static STAMP: AtomicU32 = AtomicU32::new(0);
static RELEASED: Semaphore = Semaphore::new(0);
static WAITING: Semaphore = Semaphore::new(0);

#[unsafe(no_mangle)]
extern "C" fn Timer1() {
    // SAFETY: a new time clears the interrupt. This one is almost 18 seconds away, and the
    // next sample replaces it. This is the handler of a level 3 interrupt.
    unsafe {
        asm!("wsr.ccompare1 {0}", "rsync", in(reg) cycles().wrapping_sub(1));
        in_interrupt(|isr| {
            RELEASED.release_from_isr(isr);
        });
    }
}

fn give_way_back(cx: ThreadCx) -> ! {
    while !STOP.load(Relaxed) {
        cx.give_way();
    }
    cx.exit()
}

fn wait(cx: ThreadCx) -> ! {
    loop {
        WAITING.acquire(&cx, Deadline::NEVER).unwrap();
        STAMP.store(cycles(), Relaxed);
    }
}

fn bench(cx: ThreadCx) -> ! {
    println!("settings chip: ESP32 at {CPU_MHZ} MHz, one core");
    println!(
        "settings build: {}",
        option_env!("AURIS_BUILD_ID").unwrap_or("unknown")
    );

    // There and back again, so two switches.
    run("thread switch", Some(5_000), || {
        let start = cycles();
        cx.give_way();
        cycles().wrapping_sub(start) / 2
    });
    // The next one needs an idle system.
    STOP.store(true, Relaxed);
    cx.give_way();

    run(
        "interrupt to waiting thread, idle system",
        Some(20_000),
        || {
            // Different distances, so that nothing falls into step.
            let at = cycles().wrapping_add(24_000 + cycles() % 997);
            // SAFETY: sets the timer whose handler is above.
            unsafe { asm!("wsr.ccompare1 {0}", "rsync", in(reg) at) };
            RELEASED.acquire(&cx, Deadline::NEVER).unwrap();
            cycles().wrapping_sub(at)
        },
    );
    run("semaphore release to more urgent thread", None, || {
        let start = cycles();
        WAITING.release(&cx);
        STAMP.load(Relaxed).wrapping_sub(start)
    });
    static FREE: Mutex<u32> = Mutex::new(0);
    run("mutex lock and unlock, free", None, || {
        let start = cycles();
        *black_box(FREE.lock(&cx, Deadline::NEVER).unwrap()) += 1;
        cycles().wrapping_sub(start)
    });
    run("reading the clock", None, || {
        let start = cycles();
        black_box(cx.now());
        cycles().wrapping_sub(start)
    });
    println!("benchmark done");
    loop {
        cx.sleep(Duration::from_millis(1000));
    }
}

macro_rules! thread {
    ($thread:ident, $name:literal, $priority:literal, $entry:expr) => {
        static $thread: Thread = {
            static STACK: Stack<8192> = Stack::new();
            Thread::new($name, Priority::new($priority), &STACK, $entry)
        };
    };
}
thread!(BENCH, "bench", 10, bench);
thread!(PEER, "peer", 10, give_way_back);
thread!(WAITER, "waiter", 12, wait);

#[main]
fn main() -> ! {
    let config = esp_hal::Config::default().with_cpu_clock(CpuClock::max());
    let _peripherals = esp_hal::init(config);
    Console::set_clock(80_000_000);
    println!("\n{} {}, benchmark", NAME, VERSION);
    // SAFETY: `Timer1` above handles this interrupt.
    unsafe {
        asm!("rsr.intenable {0}", "or {0}, {0}, {1}", "wsr.intenable {0}", "rsync", out(reg) _, in(reg) TIMER)
    };
    static THREADS: [&Thread; 3] = [&BENCH, &PEER, &WAITER];
    start(&THREADS)
}
