//! For a measurement of a project: a whole program in `benches/`, which `auris bench` builds, puts on
//! the board and reads.
//!
//! ```ignore
//! use auris::{ThreadCx, bench};
//!
//! #[auris::main(priority = 5, stack = 8192)]
//! fn main(cx: ThreadCx) -> ! {
//!     bench::run("reading the clock", 10_000, || {
//!         core::hint::black_box(cx.now());
//!     });
//!     bench::done()
//! }
//! ```
//!
//! Times are counted in cycles of the processor, which runs at 240 MHz, and include interrupts and
//! other threads that run meanwhile, and the few cycles of the counting. The median and the 99% are
//! rounded up, by at most 1/32. One sample has to be shorter
//! than 17 seconds. [`run`] keeps about 2 KB on the stack of the thread.

mod histogram;

use histogram::Histogram;

const CPU_MHZ: u64 = 240;

/// Calls `sample` this many times, and prints one line with the median, the time that 99% stay below,
/// and the longest.
pub fn run(name: &str, samples: u16, mut sample: impl FnMut()) {
    let mut times = Histogram::new();
    for _ in 0..samples {
        let start = auris_start_esp32::cycles();
        sample();
        times.add(auris_start_esp32::cycles().wrapping_sub(start));
    }
    let ns = |cycles: u32| u64::from(cycles) * 1000 / CPU_MHZ;
    crate::println!(
        "result {name}: median {} ns, 99% {} ns, longest {} ns",
        ns(times.below(50)),
        ns(times.below(99)),
        ns(times.longest())
    );
}

/// Ends the measurement: switches the outputs off, says so and waits. Call it from a thread, and once.
pub fn done() -> ! {
    auris_start_esp32::outputs_off();
    crate::println!("bench done");
    crate::wait()
}
