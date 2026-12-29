//! What the two cores decide without a register, so that a test on this computer can try it.

use core::sync::atomic::{AtomicU32, Ordering::SeqCst};

/// What core 0 and core 1 write when they crash or restart the chip. Not small numbers, because the crash may have
/// come from overwritten memory.
pub(crate) const MARKS: [u32; 2] = [0xE4D0_C0E0, 0xE4D1_C0E1];

/// Marks the end of the program as that of `core`. False if the other core was first. May be called again.
#[inline(always)]
pub(crate) fn claim(ending: &AtomicU32, core: usize) -> bool {
    ending.compare_exchange(0, MARKS[core], SeqCst, SeqCst) != Err(MARKS[1 - core])
}

/// Whether core 1 must not use what is made for core 0. It may once the end is its own: it stops core 0 before
/// anything else. If core 0 was first, it may still be in the middle of something.
#[inline(always)]
pub(crate) fn is_refused(ending: u32) -> bool {
    ending != MARKS[1]
}

/// Puts a time together from two halves, while the other core can copy a later time to them between any two reads.
/// The halves belong together if the upper one is the same before and after the lower one.
#[inline(always)]
pub(crate) fn whole_time(high: impl Fn() -> u32, low: impl Fn() -> u32) -> u64 {
    let mut before = high();
    loop {
        let part = low();
        let after = high();
        if after == before {
            return u64::from(before) << 32 | u64::from(part);
        }
        before = after;
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::{cell::Cell, sync::Barrier, thread};

    use super::*;

    /// Every way in which the other core copies the time between the reads, with the lower half close to its wrap.
    #[test]
    fn a_time_is_whole_wherever_the_other_core_copies_it() {
        const WRAP: u64 = 1 << 32;
        const STEPS: [u64; 4] = [0, 1, 3, 100];
        // More reads than one try takes. Later ones find the time as it is.
        const READS: u32 = 7;
        for start in [WRAP - 2, WRAP - 1, WRAP, 2 * WRAP - 1] {
            for choice in 0..STEPS.len().pow(READS) {
                let (time, left) = (Cell::new(start), Cell::new(choice));
                let read = || {
                    let now = time.get();
                    time.set(now + STEPS[left.get() % STEPS.len()]);
                    left.set(left.get() / STEPS.len());
                    now
                };
                let got = whole_time(|| (read() >> 32) as u32, || read() as u32);
                assert!(
                    (start..=time.get()).contains(&got),
                    "{got:#x} from {start:#x}, choice {choice}"
                );
            }
        }
    }

    #[test]
    fn one_core_ends_the_program_and_the_other_waits() {
        for _ in 0..2_000 {
            let (ending, both) = (AtomicU32::new(0), Barrier::new(2));
            let won: std::vec::Vec<bool> = thread::scope(|scope| {
                [0, 1]
                    .map(|core| {
                        let (ending, both) = (&ending, &both);
                        scope.spawn(move || {
                            both.wait();
                            // A crash calls it more than once, and the answer has to stay.
                            let first = claim(ending, core);
                            assert_eq!(claim(ending, core), first);
                            first
                        })
                    })
                    .into_iter()
                    .map(|thread| thread.join().unwrap())
                    .collect()
            });
            assert_ne!(won[0], won[1]);
        }
    }

    #[test]
    fn core_1_is_refused_until_the_end_is_its_own() {
        assert!(is_refused(0));
        assert!(is_refused(MARKS[0]));
        assert!(!is_refused(MARKS[1]));
    }
}
