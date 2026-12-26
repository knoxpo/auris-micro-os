//! Measures the kernel against its performance targets. `scripts/benchmark.sh` runs it and
//! stores the results.
#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]

use core::{
    arch::asm,
    hint::black_box,
    panic::PanicInfo,
    sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
};

use auris_chip_esp32::{cpu::cycles, watchdog};
use auris_kernel::*;
use auris_kernel_esp32::in_interrupt;
use auris_runtime_esp32::{interrupt, println};

auris_runtime_esp32::entry!(main);

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    auris_runtime_esp32::on_panic(info)
}

const CPU_MHZ: u32 = 240;
/// The processor's own timer 1, which interrupts at level 3.
const TIMER: usize = 15;
const SAMPLES: usize = 10_000;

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

fn on_timer() {
    // Almost 18 seconds away, and the next sample replaces it.
    set_timer(cycles().wrapping_sub(1));
    // SAFETY: this is the handler of a level 3 interrupt.
    unsafe {
        in_interrupt(|isr| {
            RELEASED.release_from_isr(isr);
        })
    };
}

/// Interrupts when the cycle counter gets there. This also clears the last interrupt.
fn set_timer(at: u32) {
    // SAFETY: only this program uses the timer.
    unsafe { asm!("wsr.ccompare1 {0}", "rsync", in(reg) at) };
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
            set_timer(at);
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

fn main() -> ! {
    // The bootloader's watchdog gives a program 9 seconds, and this one takes longer.
    watchdog::stop();
    println!("\n{} {}, benchmark", NAME, VERSION);
    interrupt::set_handler(TIMER, on_timer);
    // The timer already interrupts after a reset, and its handler needs the kernel.
    set_timer(cycles().wrapping_sub(1));
    interrupt::enable(1 << TIMER);
    static THREADS: [&Thread; 3] = [&BENCH, &PEER, &WAITER];
    start(&THREADS)
}
