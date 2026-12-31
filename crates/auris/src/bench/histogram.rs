//! How often each time came, in steps that grow wider as the longest sample needs it. tests/bench.rs
//! tests it on the computer.

const STEPS: usize = 1000;

pub struct Histogram {
    counts: [u16; STEPS],
    /// Of one step.
    width: u32,
    longest: u32,
}

impl Histogram {
    /// `width` is that of one step until a longer sample comes. It must not be 0.
    pub const fn new(width: u32) -> Self {
        Self {
            counts: [0; STEPS],
            width,
            longest: 0,
        }
    }

    /// Takes at most 65,535 samples.
    pub fn add(&mut self, time: u32) {
        while (time / self.width) as usize >= STEPS {
            // Each pair of steps becomes one of twice the width.
            for i in 0..STEPS / 2 {
                self.counts[i] = self.counts[2 * i] + self.counts[2 * i + 1];
            }
            self.counts[STEPS / 2..].fill(0);
            self.width *= 2;
        }
        self.counts[(time / self.width) as usize] += 1;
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
                return (step as u32 + 1)
                    .saturating_mul(self.width)
                    .min(self.longest);
            }
        }
        self.longest
    }
}
