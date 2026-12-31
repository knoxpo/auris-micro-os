//! How often each time came, in steps that are a fixed share of the time: 32 for each power of two. So
//! one very long sample does not change what the others say. tests/bench.rs tests it on the computer.

/// How many steps each power of two has.
const PARTS: u32 = 32;
/// Every `u32` has a step: those below 32 have one each, and 27 powers of two follow.
const STEPS: usize = 28 * PARTS as usize;

pub struct Histogram {
    counts: [u16; STEPS],
    longest: u32,
}

impl Histogram {
    pub const fn new() -> Self {
        Self {
            counts: [0; STEPS],
            longest: 0,
        }
    }

    /// Takes at most 65,535 samples.
    pub fn add(&mut self, time: u32) {
        let step = match time.checked_sub(PARTS) {
            None => time,
            Some(_) => {
                let shift = time.ilog2() - PARTS.ilog2();
                shift * PARTS + (time >> shift)
            }
        };
        self.counts[step as usize] += 1;
        self.longest = self.longest.max(time);
    }

    pub fn longest(&self) -> u32 {
        self.longest
    }

    /// The time that this share of the samples does not go above, to the end of its step.
    pub fn below(&self, percent: u32) -> u32 {
        let all: u32 = self.counts.iter().map(|&count| u32::from(count)).sum();
        let wanted = (all * percent).div_ceil(100);
        let mut seen = 0;
        for (step, &count) in self.counts.iter().enumerate() {
            seen += u32::from(count);
            if seen >= wanted {
                return end_of(step as u32).min(u64::from(self.longest)) as u32;
            }
        }
        self.longest
    }
}

/// The first time above those of a step.
fn end_of(step: u32) -> u64 {
    match step.checked_sub(PARTS) {
        None => u64::from(step) + 1,
        Some(above) => u64::from(PARTS + above % PARTS + 1) << (above / PARTS),
    }
}
