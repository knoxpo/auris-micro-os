//! How long the radio had no interrupt. All times are in microseconds, and start again after 71 minutes. So a pause
//! has to be shorter than that.

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

pub(crate) struct Pauses {
    last: AtomicU32,
    longest: AtomicU32,
}

impl Pauses {
    pub const fn new() -> Self {
        Self {
            last: AtomicU32::new(0),
            longest: AtomicU32::new(0),
        }
    }

    /// Only in the handlers of the radio, which cannot interrupt each other.
    pub fn interrupt(&self, now: u32) {
        let pause = now.wrapping_sub(self.last.load(Relaxed));
        self.last.store(now, Relaxed);
        if pause > self.longest.load(Relaxed) {
            self.longest.store(pause, Relaxed);
        }
    }

    /// The longest pause since the last call, or the one that lasts now if that is longer. In a thread.
    pub fn take(&self, now: impl FnOnce() -> u32) -> u32 {
        // An interrupt can come between any two lines. Whatever it writes down is either in this answer or in the
        // next one. The clock has to be the last, or the pause that lasts now could begin in the future.
        let longest = self.longest.swap(0, Relaxed);
        let last = self.last.load(Relaxed);
        longest.max(now().wrapping_sub(last))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_longest_pause_since_the_last_question() {
        let pauses = Pauses::new();
        [100, 130, 200, 210]
            .into_iter()
            .for_each(|now| pauses.interrupt(now));
        assert_eq!(pauses.take(|| 215), 100, "from the start");
        [220, 250, 260]
            .into_iter()
            .for_each(|now| pauses.interrupt(now));
        assert_eq!(pauses.take(|| 265), 30);
        assert_eq!(pauses.take(|| 270), 10, "it lasts now");
    }

    #[test]
    fn a_pause_over_two_questions_counts_whole_in_the_second() {
        let pauses = Pauses::new();
        pauses.interrupt(1_000);
        pauses.take(|| 1_000);
        assert_eq!(pauses.take(|| 1_400), 400);
        pauses.interrupt(1_700);
        assert_eq!(pauses.take(|| 1_710), 700);
    }

    #[test]
    fn the_clock_starts_again() {
        let pauses = Pauses::new();
        pauses.interrupt(u32::MAX - 9);
        pauses.take(|| u32::MAX);
        pauses.interrupt(20);
        assert_eq!(pauses.take(|| 25), 30);
    }

    #[test]
    fn an_interrupt_in_the_middle_of_a_question() {
        let pauses = Pauses::new();
        pauses.interrupt(1_000);
        pauses.take(|| 1_000);
        let during = || {
            // Too late for this answer, except as far as the pause has lasted.
            pauses.interrupt(1_500);
            1_501
        };
        assert_eq!(pauses.take(during), 501);
        assert_eq!(pauses.take(|| 1_502), 500);
    }
}
