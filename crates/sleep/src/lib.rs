//! The rules of sleep: when the device wakes, how long that is on the slow clock, which data survives, and
//! what keeps it awake. Knows no chip and no thread: the caller brings the clocks and the memory.
//!
//! Only the slow clock counts during sleep. It differs from chip to chip and with the temperature, so it
//! is counted against the crystal first, and [`Rate`] is the result.
#![no_std]
#![deny(unsafe_code)]

#[cfg(test)]
extern crate std;

pub mod kept;
pub mod light;
pub mod locks;
pub mod place;
pub mod unused;

/// How long one tick of the slow clock takes, in microseconds with 19 bits behind the point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rate(u32);

impl Rate {
    const BITS: u32 = 19;
    /// In ticks per second. Anything else is a failed count, not a slow clock. The one of the ESP32 has
    /// about 150,000 and after some resets more than twice as many.
    const SENSIBLE: [u64; 2] = [50_000, 500_000];

    /// For a clock with this many ticks per second.
    pub const fn nominal(ticks_per_second: u32) -> Self {
        Self(((1_000_000u64 << Self::BITS) / ticks_per_second as u64) as u32)
    }

    /// From a count: this many cycles of a crystal went by during these ticks. `None` if that cannot be.
    pub fn counted(cycles: u32, crystal_mhz: u32, ticks: u32) -> Option<Self> {
        let (cycles, mhz, ticks) = (u64::from(cycles), u64::from(crystal_mhz), u64::from(ticks));
        let per_second = (ticks * mhz * 1_000_000).checked_div(cycles)?;
        let [least, most] = Self::SENSIBLE;
        (least..=most)
            .contains(&per_second)
            .then(|| Self(((cycles << Self::BITS) / (mhz * ticks)) as u32))
    }

    /// From two clocks that ran side by side: this many microseconds went by during these ticks. For a long
    /// time, that is better than [`counted`](Self::counted), and nobody has to wait for it.
    pub fn compared(us: u64, ticks: u64) -> Option<Self> {
        let [least, most] = Self::SENSIBLE;
        let per_second = ticks.checked_mul(1_000_000)?.checked_div(us)?;
        let rate = us.checked_mul(1 << Self::BITS)? / ticks.max(1);
        (least..=most)
            .contains(&per_second)
            .then_some(Self(rate as u32))
    }

    /// To keep it, for [`from_bits`](Self::from_bits).
    pub const fn to_bits(self) -> u32 {
        self.0
    }

    pub const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    pub fn micros(self, ticks: u64) -> u64 {
        // In two parts, so that no number of ticks of a 48-bit counter overflows.
        let (high, low) = (
            ticks >> Self::BITS,
            ticks & u64::from(u32::MAX >> (32 - Self::BITS)),
        );
        high * u64::from(self.0) + ((low * u64::from(self.0)) >> Self::BITS)
    }

    /// Up to [`LONGEST_US`].
    pub fn ticks(self, micros: u64) -> u64 {
        (micros.min(LONGEST_US) << Self::BITS) / u64::from(self.0)
    }
}

/// 30 days. A longer sleep ends then.
pub const LONGEST_US: u64 = 30 * 24 * 3600 * 1_000_000;
/// The alarm has to lie ahead when the chip falls asleep, or it would never wake.
pub const SHORTEST_US: u64 = 20_000;

/// What the next start has to know to go on with the steps of `wake_every`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Steps {
    /// A moment on the slow clock: the alarm if there was one, or else when the chip fell asleep.
    ticks: u64,
    /// How long after the first start that is, in microseconds.
    elapsed: u64,
    /// The step that comes next. The first start is step 0.
    next: u64,
    /// Whether the alarm was for that step, and not only for a `wake_in`.
    for_step: bool,
    /// How many steps were left out before this sleep, because the device was still awake.
    pub missed: u32,
}

impl Steps {
    pub const LEN: usize = 29;

    pub fn to_bytes(&self) -> [u8; Self::LEN] {
        let mut bytes = [0; Self::LEN];
        bytes[..8].copy_from_slice(&self.ticks.to_le_bytes());
        bytes[8..16].copy_from_slice(&self.elapsed.to_le_bytes());
        bytes[16..24].copy_from_slice(&self.next.to_le_bytes());
        bytes[24..28].copy_from_slice(&self.missed.to_le_bytes());
        bytes[28] = u8::from(self.for_step);
        bytes
    }

    pub fn from_bytes(bytes: &[u8; Self::LEN]) -> Self {
        let long = |at: usize| u64::from_le_bytes(core::array::from_fn(|i| bytes[at + i]));
        Self {
            ticks: long(0),
            elapsed: long(8),
            next: long(16),
            missed: u32::from_le_bytes(core::array::from_fn(|i| bytes[24 + i])),
            for_step: bytes[28] != 0,
        }
    }
}

/// The moment in which the device wants to sleep.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    /// Of the slow clock.
    pub ticks: u64,
    pub rate: Rate,
    /// Microseconds since this start.
    pub awake: u64,
    /// Whether the time ended the last sleep, and not a button.
    pub woke_by_time: bool,
}

/// When to wake, as a tick of the slow clock, and what to keep. `None` if no time wakes it.
///
/// `every` and `wake_in` are in microseconds. Whichever comes first counts. The steps count from the first
/// start and not from now, so the time of the work does not add up.
///
/// `by_clock` gets the time until then, and gives back the one that the time of day makes of it: a shorter one if
/// something is due before, or a longer one if the device should be off then. Without the time of day, it gives
/// back what it gets. A step that the device sleeps through in that way is left out, and is not counted as missed.
pub fn plan(
    last: Option<Steps>,
    now: Moment,
    every: Option<u64>,
    wake_in: Option<u64>,
    by_clock: impl FnOnce(Option<u64>) -> Option<u64>,
) -> (Option<u64>, Steps) {
    let elapsed = match last {
        // After a wake-up by a button, the alarm is still ahead.
        Some(last) if now.ticks < last.ticks => last
            .elapsed
            .saturating_sub(now.rate.micros(last.ticks - now.ticks)),
        Some(last) => last.elapsed + now.rate.micros(now.ticks - last.ticks),
        None => now.awake,
    };
    let mut keep = Steps {
        ticks: now.ticks,
        elapsed,
        ..Steps::default()
    };
    let every = every.filter(|&every| every > 0);
    let step = every.map(|every| {
        let due = elapsed / every + 1;
        // The first of them that has not run.
        let expected = last.map_or(1, |last| {
            last.next + u64::from(last.for_step && now.woke_by_time)
        });
        keep.next = due;
        keep.missed = u32::try_from(due.saturating_sub(expected)).unwrap_or(u32::MAX);
        due * every - elapsed
    });
    let first = step.into_iter().chain(wake_in).min();
    let Some(wait) = by_clock(first) else {
        return (None, keep);
    };
    keep.for_step = step == Some(wait);
    if let (Some(every), Some(step)) = (every, step)
        && wait > step
    {
        keep.next = (elapsed + wait) / every + 1;
    }
    let wait = wait.clamp(SHORTEST_US, LONGEST_US);
    keep.ticks += now.rate.ticks(wait);
    keep.elapsed += wait;
    (Some(keep.ticks), keep)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: u64 = 60_000_000;
    const RATE: Rate = Rate::nominal(150_000);

    fn at(ticks: u64, awake: u64, woke_by_time: bool) -> Moment {
        Moment {
            ticks,
            rate: RATE,
            awake,
            woke_by_time,
        }
    }

    /// Without the time of day.
    fn plan(
        last: Option<Steps>,
        now: Moment,
        every: Option<u64>,
        wake_in: Option<u64>,
    ) -> (Option<u64>, Steps) {
        super::plan(last, now, every, wake_in, |wait| wait)
    }

    #[test]
    fn a_count_gives_the_rate() {
        // 1024 ticks at 150 kHz, on a crystal of 40 MHz.
        let rate = Rate::counted(273_067, 40, 1024).unwrap();
        assert!(rate.micros(150_000).abs_diff(1_000_000) < 5);
        assert!(rate.ticks(1_000_000).abs_diff(150_000) < 2);
        // Nothing, far too slow, and far too fast.
        assert_eq!(Rate::counted(0, 40, 1024), None);
        assert_eq!(Rate::counted(1_000_000, 40, 1024), None);
        assert_eq!(Rate::counted(50_000, 40, 1024), None);
        // More than twice as fast, as after some resets, is a rate like any other.
        assert!(Rate::counted(120_000, 40, 1024).is_some());
    }

    #[test]
    fn two_clocks_side_by_side_give_the_rate() {
        for hours in [1, 24, 24 * 365] {
            let us = hours * 3600 * 1_000_000;
            let rate = Rate::compared(us, us / 1_000_000 * 151_000).unwrap();
            assert!(rate.micros(151_000).abs_diff(1_000_000) < 5, "{hours}");
            assert_eq!(Rate::from_bits(rate.to_bits()), rate);
        }
        for (us, ticks) in [
            (0, 0),
            (0, 5),
            (5_000_000, 0),
            (1_000_000, 49_000),
            (1_000_000, 501_000),
        ] {
            assert_eq!(Rate::compared(us, ticks), None);
        }
        assert_eq!(Rate::compared(u64::MAX, u64::MAX), None);
    }

    #[test]
    fn long_times_do_not_overflow() {
        for ticks in [0, 1, (1 << 19) - 1, 1 << 19, 1 << 30, (1 << 48) - 1] {
            let exact = (u128::from(ticks) * u128::from(RATE.0)) >> 19;
            assert!(u128::from(RATE.micros(ticks)).abs_diff(exact) <= 1);
        }
        let slowest = Rate(u32::MAX);
        slowest.micros((1 << 48) - 1);
        let ticks = RATE.ticks(LONGEST_US);
        assert!(RATE.micros(ticks).abs_diff(LONGEST_US) < 10);
        assert_eq!(RATE.ticks(u64::MAX), ticks);
    }

    /// Two minutes of work in every quarter of an hour, a hundred times. The clock of the work does not
    /// push the steps away.
    #[test]
    fn the_time_of_the_work_does_not_add_up() {
        let every = Some(15 * MINUTE);
        let (mut wake, mut keep) = plan(None, at(0, 2 * MINUTE, false), every, None);
        assert!(RATE.micros(wake.unwrap()).abs_diff(13 * MINUTE) < 10);
        for step in 2..100u64 {
            let ticks = wake.unwrap() + RATE.ticks(2 * MINUTE);
            (wake, keep) = plan(Some(keep), at(ticks, 0, true), every, None);
            assert_eq!((keep.next, keep.missed), (step, 0));
            assert_eq!(keep.elapsed, step * 15 * MINUTE);
        }
    }

    /// The alarm can come a moment early for the rate that is counted later. The step must not run twice.
    #[test]
    fn a_step_that_ran_does_not_run_again() {
        let every = Some(MINUTE);
        let (wake, keep) = plan(None, at(0, 0, false), every, None);
        let mut moment = at(wake.unwrap(), 0, true);
        for rate in [140_000, 150_000, 160_000] {
            moment.rate = Rate::nominal(rate);
            let (again, next) = plan(Some(keep), moment, every, None);
            assert_eq!((next.next, next.missed), (2, 0));
            let wait = moment.rate.micros(again.unwrap() - moment.ticks);
            assert!(wait.abs_diff(MINUTE) < 10, "{wait}");
        }
    }

    #[test]
    fn steps_during_the_work_are_left_out_and_counted() {
        let every = Some(MINUTE);
        // Before the first sleep, too: one minute has passed, and nothing slept through it.
        let (_, keep) = plan(None, at(0, MINUTE + 5, false), every, None);
        assert_eq!((keep.next, keep.missed), (2, 1));
        // Step 2 ran, and took until after step 5.
        let ticks = keep.ticks + RATE.ticks(3 * MINUTE + 1_000_000);
        let (_, keep) = plan(Some(keep), at(ticks, 0, true), every, None);
        assert_eq!((keep.next, keep.missed), (6, 3));
        // On time again.
        let (_, keep) = plan(Some(keep), at(keep.ticks + 100, 0, true), every, None);
        assert_eq!((keep.next, keep.missed), (7, 0));
    }

    #[test]
    fn a_button_does_not_move_the_steps() {
        let every = Some(10 * MINUTE);
        let (wake, keep) = plan(None, at(0, 0, false), every, None);
        // After 4 minutes, a button.
        let (again, next) = plan(
            Some(keep),
            at(RATE.ticks(4 * MINUTE), 0, false),
            every,
            None,
        );
        assert!(again.unwrap().abs_diff(wake.unwrap()) < 5);
        assert_eq!((next.next, next.missed), (1, 0));
        // It is used until after the step. That one did not run.
        let (_, next) = plan(
            Some(keep),
            at(RATE.ticks(12 * MINUTE), 0, false),
            every,
            None,
        );
        assert_eq!((next.next, next.missed), (2, 1));
    }

    /// The program woke for step 1, and restarted before it slept. The start after that is no wake-up.
    #[test]
    fn a_step_that_ends_in_a_restart_counts_as_missed() {
        let every = Some(MINUTE);
        let (wake, keep) = plan(None, at(0, 0, false), every, None);
        let ticks = wake.unwrap() + RATE.ticks(1_000_000);
        let (_, keep) = plan(Some(keep), at(ticks, 500_000, false), every, None);
        assert_eq!((keep.next, keep.missed), (2, 1));
        let (_, keep) = plan(Some(keep), at(keep.ticks, 0, true), every, None);
        assert_eq!((keep.next, keep.missed), (3, 0));
    }

    #[test]
    fn the_earlier_time_counts() {
        let every = Some(10 * MINUTE);
        let (wake, keep) = plan(None, at(0, 0, false), every, Some(MINUTE));
        assert!(RATE.micros(wake.unwrap()).abs_diff(MINUTE) < 10);
        // That was not the step, so it still comes.
        let (_, keep) = plan(Some(keep), at(wake.unwrap(), 0, true), every, None);
        assert_eq!((keep.next, keep.missed), (1, 0));
        let (wake, _) = plan(None, at(0, 0, false), every, Some(11 * MINUTE));
        assert!(RATE.micros(wake.unwrap()).abs_diff(10 * MINUTE) < 10);
    }

    #[test]
    fn the_alarm_always_lies_ahead() {
        // The step is due in one microsecond.
        let (wake, _) = plan(None, at(77, MINUTE - 1, false), Some(MINUTE), None);
        assert_eq!(wake, Some(77 + RATE.ticks(SHORTEST_US)));
        let (wake, _) = plan(None, at(77, 0, false), None, Some(0));
        assert_eq!(wake, Some(77 + RATE.ticks(SHORTEST_US)));
        let (wake, keep) = plan(None, at(0, 0, false), None, Some(u64::MAX));
        assert_eq!(wake, Some(RATE.ticks(LONGEST_US)));
        assert_eq!(keep.elapsed, LONGEST_US);
        assert_eq!(plan(None, at(77, 0, false), None, None).0, None);
    }

    /// Every quarter of an hour, and off from the second to the sixth of them.
    #[test]
    fn steps_that_the_device_sleeps_through_are_not_missed() {
        let every = Some(15 * MINUTE);
        let (_, keep) = plan(None, at(0, 0, false), every, None);
        let ticks = keep.ticks;
        // Until 90 minutes and 10 seconds after the start, in place of 30.
        let night = 75 * MINUTE + 10_000_000;
        let (wake, keep) =
            super::plan(Some(keep), at(ticks, 0, true), every, None, |_| Some(night));
        assert!(RATE.micros(wake.unwrap() - ticks).abs_diff(night) < 10);
        assert_eq!((keep.next, keep.missed, keep.for_step), (7, 0, false));
        // The next one is on the old steps, and nothing was missed.
        let (wake, keep) = plan(Some(keep), at(wake.unwrap(), 0, true), every, None);
        assert_eq!((keep.next, keep.missed), (7, 0));
        assert!(RATE.micros(wake.unwrap()).abs_diff(105 * MINUTE) < 50);
        // One that passes while the device is awake after the night still counts.
        let ticks = wake.unwrap() + RATE.ticks(16 * MINUTE);
        let (_, keep) = plan(Some(keep), at(ticks, 0, true), every, None);
        assert_eq!((keep.next, keep.missed), (9, 1));
    }

    /// Something is due 4 minutes from now. It is not the step, and the step still comes.
    #[test]
    fn a_time_of_day_before_the_step_does_not_move_it() {
        let every = Some(10 * MINUTE);
        let by_clock = |wait: Option<u64>| wait.into_iter().chain([4 * MINUTE]).min();
        let (wake, keep) = super::plan(None, at(0, 0, false), every, None, by_clock);
        assert!(RATE.micros(wake.unwrap()).abs_diff(4 * MINUTE) < 10);
        assert_eq!((keep.next, keep.for_step), (1, false));
        let (wake, keep) = plan(Some(keep), at(wake.unwrap(), 0, true), every, None);
        assert!(RATE.micros(wake.unwrap()).abs_diff(10 * MINUTE) < 20);
        assert_eq!((keep.next, keep.missed, keep.for_step), (1, 0, true));
        // Without steps, only the time of day.
        let (wake, keep) = super::plan(None, at(0, 0, false), None, None, by_clock);
        assert!(RATE.micros(wake.unwrap()).abs_diff(4 * MINUTE) < 10);
        assert!(!keep.for_step);
    }

    #[test]
    fn steps_survive_as_bytes() {
        let steps = Steps {
            ticks: 0x0102_0304_0506,
            elapsed: 0x1112_1314_1516_1718,
            next: 0x2122_2324_2526_2728,
            for_step: true,
            missed: 0x3132_3334,
        };
        assert_eq!(Steps::from_bytes(&steps.to_bytes()), steps);
        let steps = Steps {
            for_step: false,
            ..steps
        };
        assert_eq!(Steps::from_bytes(&steps.to_bytes()), steps);
    }
}
