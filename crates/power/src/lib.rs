//! Decides from the voltage of a battery whether there is enough power, for example for an update.
//! Knows no chip and no clock: the caller brings the voltage and the time.
//!
//! This never says how full a battery is. The voltage alone does not tell, so that needs a fuel gauge
//! or a tested model of the battery.
#![no_std]
#![forbid(unsafe_code)]

use core::{
    fmt::{Debug, Result as Done, Write},
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

/// For this long, every reading has to be high enough. A battery recovers for a moment when a load
/// goes away.
pub const HOLD_US: u64 = 10_000_000;
/// An answer counts for this long after its reading.
pub const MAX_AGE_S: u32 = 30;

const SECOND_US: u64 = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// No voltage yet, not for long enough, or the last reading failed.
    Unknown,
    Low,
    Enough,
}

/// The rules for one battery.
#[derive(Debug)]
pub struct Battery {
    low_mv: u32,
    enough_mv: u32,
    level: Level,
    /// Time of the last reading.
    last: u64,
    /// Since when every reading was high enough.
    high_since: Option<u64>,
}

impl Battery {
    /// Below `low_mv` there is not enough, and from `enough_mv` on there is again. In between, the
    /// answer stays as it was.
    ///
    /// # Panics
    /// If `low_mv` is not below `enough_mv`.
    pub const fn new(low_mv: u32, enough_mv: u32) -> Self {
        assert!(low_mv < enough_mv, "low_mv has to be below enough_mv");
        Self {
            low_mv,
            enough_mv,
            level: Level::Unknown,
            last: 0,
            high_since: None,
        }
    }

    /// Takes a reading, or `None` for one that failed, and the time in microseconds.
    pub fn update(&mut self, now_us: u64, millivolts: Option<u32>) -> Level {
        // Nobody knows what the battery did in a long gap.
        if now_us.saturating_sub(self.last) > u64::from(MAX_AGE_S) * SECOND_US {
            self.forget();
        }
        self.last = now_us;
        match millivolts {
            None => self.forget(),
            Some(mv) if mv >= self.enough_mv => {
                let since = *self.high_since.get_or_insert(now_us);
                if now_us.saturating_sub(since) >= HOLD_US {
                    self.level = Level::Enough;
                }
            }
            Some(mv) => {
                self.high_since = None;
                if mv < self.low_mv || self.level == Level::Unknown {
                    self.level = Level::Low;
                }
            }
        }
        self.level
    }

    fn forget(&mut self) {
        self.level = Level::Unknown;
        self.high_since = None;
    }
}

/// The last answer, for other threads. It wears off, so that a thread that stopped measuring leaves no
/// old yes behind.
#[derive(Debug)]
pub struct Latest {
    /// In seconds. One number, so that nobody can see half of a change.
    enough_until: AtomicU32,
}

impl Latest {
    #[expect(clippy::new_without_default, reason = "it is for a static")]
    pub const fn new() -> Self {
        Self {
            enough_until: AtomicU32::new(0),
        }
    }

    /// Keeps the level of a reading that was taken at this time.
    pub fn set(&self, now_us: u64, level: Level) {
        let until = match level {
            Level::Enough => seconds(now_us).saturating_add(MAX_AGE_S),
            Level::Unknown | Level::Low => 0,
        };
        self.enough_until.store(until, Relaxed);
    }

    pub fn is_enough(&self, now_us: u64) -> bool {
        seconds(now_us) < self.enough_until.load(Relaxed)
    }
}

/// What `auris inspect power` says about the last reading, which was taken at `at_us`. Its voltage is in
/// millivolts, with whether it is calibrated, or why there is none.
pub fn show(
    out: &mut dyn Write,
    voltage: Result<(u32, bool), &dyn Debug>,
    level: Level,
    at_us: u64,
    now_us: u64,
) -> Done {
    match voltage {
        Ok((millivolts, calibrated)) => {
            let not = if calibrated { "" } else { "not " };
            write!(out, "battery    {millivolts} mV, {not}calibrated")?;
        }
        Err(why) => write!(out, "battery    no voltage: {why:?}")?,
    }
    // The rule of the program, but only with what stands here. A reading that comes meanwhile does not matter.
    let latest = Latest::new();
    latest.set(at_us, level);
    let answer = match level {
        _ if latest.is_enough(now_us) => "yes",
        Level::Low => "no, it was too low, and has to be high enough for 10 s",
        Level::Enough => "no, the last reading is too old",
        Level::Unknown if voltage.is_ok() => "no, not high enough for 10 s yet",
        Level::Unknown => "no, without a voltage",
    };
    writeln!(
        out,
        ", {} s ago\nenough     {answer}",
        seconds(now_us.saturating_sub(at_us))
    )
}

/// Enough for 136 years.
fn seconds(us: u64) -> u32 {
    u32::try_from(us / SECOND_US).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests;
