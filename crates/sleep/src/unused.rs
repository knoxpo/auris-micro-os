//! Sleep after a time without use, and what a program may set while it runs. Times are in milliseconds.

use core::fmt;

/// The shortest time without use that can be set.
pub const LEAST_MS: u32 = 10_000;
/// And the longest.
pub const MOST_MS: u32 = 24 * 3_600_000;
/// While the device should be off, it stays on for this long without use, if nothing else is set.
pub const AT_NIGHT_MS: u32 = 60_000;

/// After a wake-up by time that is not use, the device stays awake for at least this long, so that its threads can
/// begin their work or take a wake lock.
pub const BRIEF_MS: u32 = 1_000;

/// How long until the device sleeps by itself, or `None` for never. `idle` is how long ago the last use was,
/// `after` is the setting, and `off` says that the device should be off at this time of day. `brief` says that the
/// time woke it, that this is not use, and that nothing used it since.
pub fn left(idle: u64, after: Option<u32>, off: bool, brief: bool) -> Option<u64> {
    let wait = after.or(off.then_some(AT_NIGHT_MS))?;
    let wait = if brief { BRIEF_MS } else { wait };
    Some(u64::from(wait).saturating_sub(idle))
}

/// Whether a time without use can be set.
pub const fn is_sensible(after_ms: u64) -> bool {
    after_ms >= LEAST_MS as u64 && after_ms <= MOST_MS as u64
}

/// Whether a time of day wakes the device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByClock {
    /// None is set.
    Never,
    Yes,
    /// One is set, but nobody has told the device the time.
    WithoutTime,
}

/// Why the device must not sleep: nothing would wake it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nothing {
    Ever,
    /// Before somebody has told it the time.
    WithoutTime,
}

/// Whether a device can sleep, because something wakes it again. `other` says that a button or a wait does. That is
/// enough while the time is not known: with an empty battery before it, that can be for ever.
pub fn can_wake(other: bool, by_clock: ByClock) -> Result<(), Nothing> {
    match by_clock {
        _ if other => Ok(()),
        ByClock::Yes => Ok(()),
        ByClock::WithoutTime => Err(Nothing::WithoutTime),
        ByClock::Never => Err(Nothing::Ever),
    }
}

/// Why a setting of sleep was not taken. The old one stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WrongSetting {
    /// The time without use has to be from 10 seconds to 24 hours.
    OutOfRange,
    /// There can be 8 times of day.
    TooMany,
    /// The same time of day is there twice.
    Twice,
    /// The device cannot wake at a time at which it should be off.
    WhileOff,
}

impl fmt::Display for WrongSetting {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::OutOfRange => "the time without use has to be from 10 s to 24 h",
            Self::TooMany => "there can be 8 times of day",
            Self::Twice => "the same time of day is there twice",
            Self::WhileOff => "a time to wake lies between the times for off and on",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_sleeps_after_the_time_without_use() {
        assert_eq!(left(0, Some(300_000), false, false), Some(300_000));
        assert_eq!(left(299_999, Some(300_000), false, false), Some(1));
        assert_eq!(left(300_000, Some(300_000), false, false), Some(0));
        assert_eq!(left(u64::MAX, Some(300_000), false, false), Some(0));
        // Nothing is set.
        assert_eq!(left(u64::MAX, None, false, false), None);
    }

    #[test]
    fn at_night_a_minute_is_enough() {
        assert_eq!(left(0, None, true, false), Some(60_000));
        assert_eq!(left(59_000, None, true, false), Some(1_000));
        // Nobody has used it for hours, so it goes off at once.
        assert_eq!(left(7_200_000, None, true, false), Some(0));
        // The setting counts at night too, whether it is shorter or longer.
        assert_eq!(left(0, Some(10_000), true, false), Some(10_000));
        assert_eq!(left(60_000, Some(300_000), true, false), Some(240_000));
    }

    #[test]
    fn a_wake_up_that_is_not_use_is_short() {
        assert_eq!(left(0, Some(300_000), false, true), Some(1_000));
        assert_eq!(left(1_000, Some(300_000), false, true), Some(0));
        assert_eq!(left(0, None, true, true), Some(1_000));
        // It never sleeps by itself, so this changes nothing.
        assert_eq!(left(0, None, false, true), None);
    }

    #[test]
    fn a_button_is_enough_without_the_time() {
        for by_clock in [ByClock::Never, ByClock::Yes, ByClock::WithoutTime] {
            assert_eq!(can_wake(true, by_clock), Ok(()));
        }
        assert_eq!(can_wake(false, ByClock::Yes), Ok(()));
        assert_eq!(
            can_wake(false, ByClock::WithoutTime),
            Err(Nothing::WithoutTime)
        );
        assert_eq!(can_wake(false, ByClock::Never), Err(Nothing::Ever));
    }

    #[test]
    fn from_ten_seconds_to_a_day() {
        for (ms, sensible) in [
            (0, false),
            (9_999, false),
            (10_000, true),
            (86_400_000, true),
            (86_400_001, false),
            (u64::MAX, false),
        ] {
            assert_eq!(is_sensible(ms), sensible, "{ms}");
        }
    }
}
