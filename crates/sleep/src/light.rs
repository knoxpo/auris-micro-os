//! Light sleep in the idle time: until when the chip can sleep, how early it has to wake, and what the
//! clock says afterwards.
//!
//! The clock of the system stands still in light sleep, and only the slow clock goes on. So the time that
//! passed comes from there, with a [`Rate`] that is counted anew after [`RECOUNT_US`].

use crate::Rate;

/// A rate that is older than this is not used, because the slow clock changes with the temperature. So this
/// is also the longest sleep.
pub const RECOUNT_US: u64 = 10_000_000;
/// A shorter sleep is not worth the way there and back. The chip sleeps for 128 ticks at least.
pub const SHORTEST_US: u64 = 2_000;

/// The tick of the slow clock that wakes the chip, or `None` if it is not worth it. `now` and `ticks` are the
/// same moment on both clocks, and `deadline` is the next one of any thread.
pub fn wake_at(
    now: u64,
    ticks: u64,
    deadline: Option<u64>,
    margin: Margin,
    rate: Rate,
) -> Option<u64> {
    let free = deadline.map_or(RECOUNT_US, |at| at.saturating_sub(now));
    let sleep = free.min(RECOUNT_US).checked_sub(margin.micros())?;
    (sleep >= SHORTEST_US).then(|| ticks + rate.ticks(sleep))
}

/// What the clock has to say after a sleep that began at `before`. It never goes back.
pub fn clock_after(before: u64, ticks_before: u64, ticks: u64, rate: Rate) -> u64 {
    let ticks = ticks.saturating_sub(ticks_before);
    // To the nearest one. Always down would add up over many sleeps.
    let (high, low) = (ticks >> Rate::BITS, ticks & ((1 << Rate::BITS) - 1));
    let rate = u64::from(rate.0);
    before + high * rate + ((low * rate + (1 << (Rate::BITS - 1))) >> Rate::BITS)
}

/// What on the pins ended a light sleep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// One bit for each button.
    Buttons(u64),
    Cable,
    /// It was over before the chip could look, and more than one of them can have been it.
    Unknown,
}

impl Signal {
    /// `seen` has the pins on which the chip still saw a signal when it was awake. A button bounces, and a short
    /// press or the bits on the cable can be over by then. `buttons` and `cable` have the pins that could wake it.
    pub fn of(seen: u64, buttons: u64, cable: u64) -> Self {
        if seen & buttons != 0 {
            Self::Buttons(seen & buttons)
        } else if seen & cable != 0 || buttons == 0 && cable != 0 {
            Self::Cable
        } else if cable == 0 && buttons.count_ones() == 1 {
            Self::Buttons(buttons)
        } else {
            Self::Unknown
        }
    }
}

/// How long before a deadline the chip has to wake. It learns that from how long the way back took.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Margin(u32);

impl Margin {
    /// More than the chip needs by its manual.
    const START: u32 = 3_000;
    const LEAST: u32 = 300;
    /// If the way back takes longer, deadlines are late, and the greatest delay says so.
    const MOST: u32 = 20_000;

    #[expect(clippy::new_without_default, reason = "it is a first guess")]
    pub const fn new() -> Self {
        Self(Self::START)
    }

    pub const fn micros(self) -> u64 {
        self.0 as u64
    }

    /// From the tick that woke the chip until the clock was right again, in microseconds.
    pub fn learn(&mut self, took_us: u64) {
        let took = took_us.min(u64::from(Self::MOST)) as u32;
        let wanted = (took + took / 4 + 200).clamp(Self::LEAST, Self::MOST);
        self.0 = if wanted > self.0 {
            // At once, because the next deadline would be late.
            wanted
        } else {
            self.0 - (self.0 - wanted).div_ceil(8)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: Rate = Rate::nominal(150_000);

    #[test]
    fn it_wakes_before_the_deadline_and_by_the_margin() {
        let margin = Margin::new();
        let wake = wake_at(1_000, 500, Some(1_001_000), margin, RATE).unwrap();
        let slept = RATE.micros(wake - 500);
        assert!(slept <= 1_000_000 - margin.micros());
        assert!(slept + 10 > 1_000_000 - margin.micros());
    }

    #[test]
    fn a_signal_that_is_over_is_never_taken_for_another_one() {
        const CABLE: u64 = 1 << 3;
        let (one, two) = (1 << 32, 1 << 32 | 1 << 4);
        for (seen, buttons, cable, signal) in [
            // Still pressed.
            (one, two, CABLE, Signal::Buttons(one)),
            (two, two, 0, Signal::Buttons(two)),
            (one | CABLE, two, CABLE, Signal::Buttons(one)),
            (CABLE, two, CABLE, Signal::Cable),
            // Over already. Only one thing can have been it.
            (0, one, 0, Signal::Buttons(one)),
            (0, 0, CABLE, Signal::Cable),
            // Or not.
            (0, two, 0, Signal::Unknown),
            (0, one, CABLE, Signal::Unknown),
            // A pin that could not wake it.
            (1 << 5, two, 0, Signal::Unknown),
            (CABLE, two, 0, Signal::Unknown),
            (0, 0, 0, Signal::Unknown),
        ] {
            let found = Signal::of(seen, buttons, cable);
            assert_eq!(found, signal, "{seen:#x}, {buttons:#x}, {cable:#x}");
        }
    }

    #[test]
    fn a_wait_that_is_too_short_is_no_sleep() {
        let margin = Margin::new();
        let least = margin.micros() + SHORTEST_US;
        let wake = |deadline| wake_at(5_000, 0, Some(deadline), margin, RATE);
        assert_eq!(wake(5_000 + least - 1), None);
        assert!(wake(5_000 + least).is_some());
        // Due now, and overdue.
        assert_eq!((wake(5_000), wake(0)), (None, None));
    }

    #[test]
    fn without_a_deadline_it_wakes_to_count_again() {
        for deadline in [None, Some(u64::MAX), Some(RECOUNT_US * 5)] {
            let wake = wake_at(0, 7, deadline, Margin::new(), RATE).unwrap();
            assert!(RATE.micros(wake - 7) <= RECOUNT_US);
        }
    }

    /// Against the exact number, for many lengths and speeds.
    #[test]
    fn the_clock_is_right_to_a_microsecond() {
        for hertz in [50_000, 149_000, 150_000, 151_357, 340_000] {
            let rate = Rate::nominal(hertz);
            for ticks in (0..3_000_000).step_by(9_973) {
                let after = clock_after(1_000, 70, 70 + ticks, rate);
                let exact = 1_000.0 + ticks as f64 * f64::from(rate.0) / f64::from(1 << 19);
                assert!((after as f64 - exact).abs() <= 0.5, "{hertz} {ticks}");
            }
        }
    }

    /// Each sleep loses less than a microsecond, and in both directions, so a day of them does not add up.
    #[test]
    fn many_sleeps_do_not_add_up() {
        let rate = Rate::nominal(151_357);
        let (mut clock, mut ticks) = (0, 0);
        for turn in 0..1_000_000u64 {
            let next = ticks + 700 + turn * 7_919 % 997;
            clock = clock_after(clock, ticks, next, rate);
            ticks = next;
        }
        let exact = rate.micros(ticks);
        assert!(clock.abs_diff(exact) < 2_000, "{clock} {exact}");
    }

    #[test]
    fn the_clock_never_goes_back() {
        assert_eq!(clock_after(900, 50, 50, RATE), 900);
        assert_eq!(clock_after(900, 50, 49, RATE), 900);
        clock_after(0, 0, (1 << 48) - 1, Rate(u32::MAX));
    }

    #[test]
    fn the_margin_covers_what_it_has_seen() {
        let mut margin = Margin::new();
        margin.learn(5_000);
        assert!(margin.micros() > 5_000);
        // One slow way back is not forgotten at once.
        margin.learn(1_000);
        assert!(margin.micros() > 5_000);
        for _ in 0..100 {
            margin.learn(1_000);
            assert!(margin.micros() > 1_000);
        }
        assert_eq!(margin.micros(), 1_450);
        margin.learn(u64::MAX);
        assert_eq!(margin.micros(), u64::from(Margin::MOST));
        for _ in 0..200 {
            margin.learn(0);
        }
        assert_eq!(margin.micros(), u64::from(Margin::LEAST));
    }
}
