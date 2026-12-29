//! The rules: which reading counts, how far off the clock can be by now, and what it learns about itself.

use auris_sleep::{Rate, kept::Mark};

use crate::Utc;

/// Who brings the time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Source {
    /// Over the cable.
    Computer = 1,
    /// Over Bluetooth, after its proof.
    Phone = 2,
    /// A chip on the board that has a cell of its own.
    ClockPart = 3,
    /// Wi-Fi, Zigbee and the like.
    Network = 4,
    /// The program itself, from wherever it has the time.
    Program = 5,
}

impl Source {
    const ALL: [Self; 5] = [
        Self::Computer,
        Self::Phone,
        Self::ClockPart,
        Self::Network,
        Self::Program,
    ];

    /// As it goes into a sentence.
    pub fn name(self) -> &'static str {
        match self {
            Self::Computer => "a computer",
            Self::Phone => "a phone",
            Self::ClockPart => "the clock part",
            Self::Network => "a network",
            Self::Program => "the program",
        }
    }

    fn numbered(number: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|s| *s as u8 == number)
    }

    /// Whether it wins if it says something else than the clock, and whether the clock learns its drift from it.
    fn wins(self) -> bool {
        matches!(self, Self::Computer | Self::Phone | Self::Network)
    }
}

/// What a source says.
#[derive(Clone, Copy, Debug)]
pub struct Reading {
    pub utc: Utc,
    /// When that was right, in microseconds since this start.
    pub taken: u64,
    /// How far off it can be, in milliseconds.
    pub within_ms: u32,
    pub source: Source,
}

/// What a reading changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The time was not known before.
    First,
    /// By 2 seconds at most.
    Corrected,
    /// Nothing. The clock is as exact as the reading.
    Kept,
    /// By more than 2 seconds.
    Jumped(Jump),
}

/// The time was set to another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Jump {
    /// What the clock said before.
    pub from: Utc,
    /// What it was set to, at the same moment.
    pub to: Utc,
    /// Who set it.
    pub source: Source,
}

/// Why a reading does not count. The clock stays as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Before 2026 or after 2099. A computer or a clock part that lost its own time says such a thing.
    OutOfRange,
    /// It was taken later than now.
    NotYet,
    /// The clock says something else, and this source does not win against it.
    Disagrees,
}

/// How good the time is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    pub source: Source,
    /// How long ago that source set it.
    pub ago_ms: u64,
    /// How far off it can be now.
    pub within_ms: u64,
}

/// Two counters of this start, in microseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moment {
    /// Since the start, with light sleep.
    pub since_start: u64,
    /// How much of it was light sleep, when only the slow clock ran.
    pub slept: u64,
}

/// How far a clock of the device runs wrong, in millionths. A positive one runs too slow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Drift {
    by: i32,
    /// The rest that is not known.
    within: u32,
}

/// The two clocks: the crystal while the device is awake, and the slow clock while it sleeps.
const AWAKE: usize = 0;
const SLOW: usize = 1;
/// Before anything is measured. **Both numbers are chosen, and no device was measured for them.**
const ASSUMED: [Drift; 2] = [
    Drift { by: 0, within: 100 },
    Drift {
        by: 0,
        within: 50_000,
    },
];
/// How much a clock can change after it was measured, because it is warmer or colder. Chosen too.
const CHANGES: [u32; 2] = [10, 5_000];
/// The slow clock runs faster between a reset and the first code of the bootloader. Chosen too.
const START_US: u64 = 200_000;

const DAY_MS: u64 = 86_400_000;
/// A longer stretch gives a better value. After this, a new one begins, because the clocks change.
const STRETCH_MS: u64 = 7 * DAY_MS;
/// The start of 2026 and of 2100.
const POSSIBLE: core::ops::Range<u64> = 1_767_225_600_000..4_102_444_800_000;
/// A larger difference is a jump.
const CORRECTION_MS: u64 = 2_000;

/// From one trusted setting to a later one, to see how fast the clocks of the device run.
#[derive(Clone, Copy, Debug)]
struct Stretch {
    began: u64,
    within_ms: u16,
    /// What each clock has counted since, in microseconds, without correction.
    counted: [u64; 2],
}

/// The time of day, as far as it is known.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    set: Option<Set>,
    drift: [Drift; 2],
    stretch: Option<Stretch>,
    jump: Option<Jump>,
    /// The program does not know of the jump yet.
    is_news: bool,
}

#[derive(Clone, Copy, Debug)]
struct Set {
    /// The time in microseconds since 1970, at this moment, and how far off it can be.
    utc_us: u64,
    within_us: u64,
    at: Moment,
    source: Source,
    /// When it was set, in milliseconds.
    when: u64,
}

/// What [`Clock::keep`] writes.
pub const LEN: usize = 64;
/// Not that of one program, as other data that survives has it. So the time stays through an update. The last
/// byte is the version of the format.
pub const MARK: Mark = *b"AurisUt\x01";

impl Clock {
    pub const UNKNOWN: Self = Self {
        set: None,
        drift: ASSUMED,
        stretch: None,
        jump: None,
        is_news: false,
    };

    pub fn is_known(&self) -> bool {
        self.set.is_some()
    }

    /// The time now. It can go back a little when it is corrected.
    pub fn now(&self, now: Moment) -> Option<Utc> {
        Some(Utc::from_millis(self.set_at(now)?.utc_us / 1000))
    }

    #[inline(never)]
    fn set_at(&self, now: Moment) -> Option<Set> {
        let mut then = *self;
        then.go_on(now);
        then.set
    }

    /// The time at another moment of this start, in microseconds since the start.
    pub fn at(&self, moment: u64, now: Moment) -> Option<Utc> {
        let millis = self.now(now)?.as_millis();
        let ago = now.since_start as i64 - moment as i64;
        let ago = ago + scaled(ago, self.drift[AWAKE].by);
        Some(Utc::from_millis(
            millis.saturating_add_signed(-ago.div_euclid(1000)),
        ))
    }

    pub fn state(&self, now: Moment) -> Option<State> {
        let set = self.set_at(now)?;
        Some(State {
            source: set.source,
            ago_ms: (set.utc_us / 1000).saturating_sub(set.when),
            within_ms: set.within_us.div_ceil(1000),
        })
    }

    /// The last jump.
    pub fn jump(&self) -> Option<Jump> {
        self.jump
    }

    /// The last jump, if there was one since the last question.
    pub fn changed(&mut self) -> Option<Jump> {
        core::mem::take(&mut self.is_news)
            .then_some(self.jump)
            .flatten()
    }

    /// Moves everything to this moment.
    pub fn go_on(&mut self, now: Moment) {
        let Some(set) = &mut self.set else { return };
        let all = now.since_start.saturating_sub(set.at.since_start);
        let slept = now.slept.saturating_sub(set.at.slept).min(all);
        set.at = now;
        self.pass([all - slept, slept]);
    }

    /// This much passed on the two clocks.
    fn pass(&mut self, us: [u64; 2]) {
        let Some(set) = &mut self.set else { return };
        for (us, drift) in us.into_iter().zip(self.drift) {
            set.utc_us = (set.utc_us + us).saturating_add_signed(scaled(us as i64, drift.by));
            set.within_us += part(us, drift.within);
        }
        if let Some(stretch) = &mut self.stretch {
            stretch.counted[AWAKE] += us[AWAKE];
            stretch.counted[SLOW] += us[SLOW];
        }
    }

    /// Takes the time from a source, or says why not. A connection has checked before that the source is who
    /// it says.
    pub fn offer(&mut self, reading: Reading, now: Moment) -> Result<Change, Refused> {
        let waited = now.since_start.checked_sub(reading.taken);
        let waited = waited.ok_or(Refused::NotYet)?;
        if !POSSIBLE.contains(&reading.utc.as_millis()) {
            return Err(Refused::OutOfRange);
        }
        let source = reading.source;
        let utc_us = reading.utc.as_millis() * 1000 + waited;
        // Nobody knows on which clock it waited.
        let within_us = u64::from(reading.within_ms) * 1000 + part(waited, ASSUMED[SLOW].within);
        let new = Set {
            utc_us,
            within_us,
            at: now,
            source,
            when: utc_us / 1000,
        };
        self.go_on(now);
        let Some(old) = self.set else {
            self.set = Some(new);
            self.begin_stretch(&new);
            return Ok(Change::First);
        };
        let off_us = utc_us.abs_diff(old.utc_us);
        if off_us <= old.within_us + within_us {
            if source.wins() {
                self.learn(&new);
            }
            // Not each minute because of a few milliseconds, or the clock would follow every small mistake.
            if old.within_us <= 2 * within_us {
                return Ok(Change::Kept);
            }
        } else {
            if !source.wins() {
                return Err(Refused::Disagrees);
            }
            // One of the two is wrong, so this says nothing about how fast the clocks run. They may have
            // changed more than was thought, too.
            for (drift, assumed) in self.drift.iter_mut().zip(ASSUMED) {
                drift.within = assumed.within;
            }
            self.begin_stretch(&new);
        }
        self.set = Some(new);
        if off_us <= CORRECTION_MS * 1000 {
            return Ok(Change::Corrected);
        }
        let jump = Jump {
            from: Utc::from_millis(old.utc_us / 1000),
            to: Utc::from_millis(utc_us / 1000),
            source,
        };
        (self.jump, self.is_news) = (Some(jump), true);
        Ok(Change::Jumped(jump))
    }

    #[inline(never)]
    fn begin_stretch(&mut self, new: &Set) {
        self.stretch = u16::try_from(new.within_us.div_ceil(1000))
            .ok()
            .filter(|_| new.source.wins())
            .map(|within_ms| Stretch {
                began: new.when,
                within_ms,
                counted: [0; 2],
            });
    }

    /// Compares the clocks of the device with a trusted time that agrees with them.
    fn learn(&mut self, new: &Set) {
        let Some(stretch) = self.stretch else {
            return self.begin_stretch(new);
        };
        let passed_ms = new.when.saturating_sub(stretch.began);
        if passed_ms < DAY_MS {
            return;
        }
        let [awake, slow] = stretch.counted;
        // A reading that allows for a day of error agrees with anything.
        if awake + slow < DAY_MS * 1000 / 2 {
            return self.begin_stretch(new);
        }
        // Which of the two counted nearly all of it?
        let mostly = |part: u64| part >= (awake + slow) / 10 * 9;
        let main = match (mostly(awake), mostly(slow)) {
            (true, _) => AWAKE,
            (_, true) => SLOW,
            _ => return self.begin_stretch(new),
        };
        let (counted, rest) = (stretch.counted[main], stretch.counted[1 - main]);
        let other = self.drift[1 - main];
        let by_clocks = (awake + slow) as i64 + scaled(rest as i64, other.by);
        let off = (passed_ms * 1000) as i64 - by_clocks;
        let unknown =
            u64::from(stretch.within_ms) * 1000 + new.within_us + part(rest, other.within);
        let found = Drift {
            by: (off * MILLION as i64 / counted as i64) as i32,
            within: (unknown * MILLION / counted) as u32 + CHANGES[main],
        };
        // Only a better value, or one that is as good and newer.
        let old = self.drift[main].within;
        if found.within <= old + old / 8 {
            self.drift[main] = found;
        }
        if passed_ms >= STRETCH_MS {
            self.begin_stretch(new);
        }
    }

    /// Everything that has to survive, at this moment. `ticks` is the same moment on the slow clock, which goes
    /// on in deep sleep and through a restart. `None` if there is nothing to keep.
    pub fn keep(&mut self, now: Moment, ticks: u64, rate: Rate) -> Option<[u8; LEN]> {
        self.go_on(now);
        let set = self.set?;
        let seconds = |utc: Utc| utc.as_millis() / 1000;
        let jump = self.jump;
        let stretch = self.stretch.map(|s| (s, s.counted.map(|us| us / 1000)));
        let stretch = stretch.filter(|(_, ms)| ms.iter().all(|&ms| ms < u64::from(u32::MAX)));

        let mut bytes = [0; LEN];
        let mut at = 0;
        let mut put = |length, value| put(&mut bytes, &mut at, length, value);
        put(8, ticks);
        put(8, set.utc_us);
        put(4, rate.to_bits().into());
        let within_ms = set.within_us.div_ceil(1000);
        put(4, within_ms.min(u32::MAX.into()));
        put(4, set.when / 1000);
        let jumped = jump.map_or(0, |jump| jump.source as u8);
        put(1, (set.source as u8 | jumped << 4).into());
        put(1, self.is_news.into());
        let (began, stretch_within, ms) =
            stretch.map_or((0, 0, [0; 2]), |(s, ms)| (s.began, s.within_ms, ms));
        put(2, stretch_within.into());
        for (drift, unit) in self.drift.into_iter().zip(UNIT) {
            put(2, (drift.by / unit) as u64);
            put(2, drift.within.div_ceil(unit as u32).into());
        }
        put(8, began);
        put(4, ms[0]);
        put(4, ms[1]);
        put(4, jump.map_or(0, |jump| seconds(jump.from)));
        put(4, jump.map_or(0, |jump| seconds(jump.to)));
        Some(bytes)
    }

    /// Goes on after a restart or deep sleep, with what [`keep`](Self::keep) wrote. `now` and `ticks` are
    /// one moment of this start. `rate` is `None` if nobody has counted yet. The result is unknown if the slow clock
    /// has begun anew since then.
    pub fn resume(bytes: &[u8; LEN], now: Moment, ticks: u64, rate: Option<Rate>) -> Self {
        let mut at = 0;
        let mut number = |length| number(bytes, &mut at, length);
        let before = number(8);
        let utc_us = number(8);
        let old_rate = Rate::from_bits(number(4) as u32);
        let within_ms = number(4);
        let when = number(4) * 1000;
        let sources = number(1) as u8;
        let is_news = number(1) != 0;
        let stretch_within = number(2) as u16;
        let drift = UNIT.map(|unit| Drift {
            by: i32::from(number(2) as u16 as i16) * unit,
            within: number(2) as u32 * unit as u32,
        });
        let began = number(8);
        let counted = [number(4) * 1000, number(4) * 1000];
        let jump = [number(4) * 1000, number(4) * 1000];

        let (Some(passed), Some(source)) =
            (ticks.checked_sub(before), Source::numbered(sources & 15))
        else {
            return Self::UNKNOWN;
        };
        let mut clock = Self {
            set: Some(Set {
                utc_us,
                within_us: within_ms * 1000 + START_US,
                at: now,
                source,
                when,
            }),
            drift,
            stretch: (began != 0).then_some(Stretch {
                began,
                within_ms: stretch_within,
                counted,
            }),
            jump: Source::numbered(sources >> 4).map(|source| Jump {
                from: Utc::from_millis(jump[0]),
                to: Utc::from_millis(jump[1]),
                source,
            }),
            is_news,
        };
        // The slow clock changes with the temperature, so the truth is between both.
        let us = [old_rate, rate.unwrap_or(old_rate)].map(|rate| rate.micros(passed));
        clock.pass([0, us[0] / 2 + us[1] / 2]);
        clock
    }
}

/// What one step of a kept drift is worth.
const UNIT: [i32; 2] = [1, 4];
const MILLION: u64 = 1_000_000;

#[inline(never)]
fn scaled(us: i64, millionths: i32) -> i64 {
    us * i64::from(millionths) / MILLION as i64
}

/// The same for how far off something can be, so rounded up.
#[inline(never)]
fn part(us: u64, millionths: u32) -> u64 {
    (us * u64::from(millionths)).div_ceil(MILLION)
}

/// Writes the low bytes of a number at `at`, and moves that on. Both are kept out of their callers, or this and
/// the next one would be in the program about twenty times.
#[inline(never)]
fn put(bytes: &mut [u8; LEN], at: &mut usize, length: usize, value: u64) {
    bytes[*at..*at + length].copy_from_slice(&value.to_le_bytes()[..length]);
    *at += length;
}

#[inline(never)]
fn number(bytes: &[u8; LEN], at: &mut usize, length: usize) -> u64 {
    let part = &bytes[*at..*at + length];
    *at += length;
    let add = |all, &byte| all << 8 | u64::from(byte);
    part.iter().rev().fold(0, add)
}
