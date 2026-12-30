use std::{collections::BTreeSet, string::ToString, vec::Vec};

use auris_sleep::unused::WrongSetting;

use super::{BERLIN, Random, utc, wall};
use crate::{Due, MOST_TIMES, Night, SCHEDULE_LEN, Schedule, TimeOfDay, Times, Utc, Zone};

const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

const fn at(hour: u8, minute: u8) -> TimeOfDay {
    TimeOfDay::new(hour, minute)
}

fn times(wake_at: &[TimeOfDay], off_on: Option<(TimeOfDay, TimeOfDay)>) -> Times {
    let times = Times::NONE.with_off_on(off_on).unwrap();
    times.with_wake_at(wake_at).unwrap()
}

fn later(utc: Utc, ms: u64) -> Utc {
    Utc::from_millis(utc.as_millis() + ms)
}

fn earlier(utc: Utc, ms: u64) -> Utc {
    Utc::from_millis(utc.as_millis() - ms)
}

/// A moment, given as the clock in Berlin shows it in winter.
fn winter(day: u8, hour: u64, minute: u64) -> Utc {
    earlier(utc(2026, 1, day, hour, minute), HOUR)
}

/// As a device does it: sleeps, and wakes by its alarm. The state goes through its bytes, as in deep sleep.
struct Device {
    times: Times,
    schedule: Schedule,
    now: Utc,
    /// Another time than the one of day that would wake it, in milliseconds from the start of the sleep.
    other: Option<u64>,
    goes_off: bool,
}

impl Device {
    fn new(times: Times, now: Utc) -> Self {
        let mut schedule = Schedule::NEW;
        schedule.follow(&times, now, &BERLIN);
        Self {
            times,
            schedule,
            now,
            other: None,
            goes_off: false,
        }
    }

    fn plan(&mut self) -> Option<u64> {
        let other = self.other.map(|ms| ms * 1000);
        let wait = self
            .schedule
            .plan(&self.times, self.now, &BERLIN, other, self.goes_off)?;
        self.schedule = Schedule::from_bytes(&self.schedule.to_bytes());
        assert_eq!(wait % 1000, 0);
        Some(wait / 1000)
    }

    /// Returns what woke it, and when that is on the wall.
    fn sleep(&mut self) -> (Due, std::string::String) {
        let wait = self.plan().expect("something wakes it");
        self.now = later(self.now, wait);
        let due = self.schedule.woke(self.now, &BERLIN).unwrap();
        (due, wall(&BERLIN, self.now))
    }

    fn is_off(&self) -> bool {
        self.schedule.is_off(&self.times, self.now, &BERLIN)
    }
}

#[test]
fn times_of_day_are_read_and_written() {
    for minute in 0..1440u16 {
        let time = TimeOfDay::new((minute / 60) as u8, (minute % 60) as u8);
        assert_eq!(TimeOfDay::parse(&time.to_string()), Some(time));
        assert_eq!(
            (u16::from(time.hour()) * 60 + u16::from(time.minute())),
            minute
        );
    }
    assert_eq!(at(6, 5).to_string(), "06:05");
    for wrong in [
        "", ":", "6:30", "06:3", "24:00", "06:60", "0630", "06:30 ", "+6:30", "06:30:00", "-1:00",
        "ab:cd",
    ] {
        assert_eq!(TimeOfDay::parse(wrong), None, "{wrong}");
    }
}

#[test]
fn wrong_times_are_refused() {
    let night = Some((at(22, 0), at(7, 0)));
    let base = Times::NONE.with_off_on(night).unwrap();
    for wrong in [at(22, 0), at(23, 59), at(0, 0), at(6, 59), at(7, 0)] {
        assert_eq!(base.with_wake_at(&[wrong]), Err(WrongSetting::WhileOff));
        let times = Times::NONE.with_wake_at(&[at(12, 0), wrong]).unwrap();
        assert_eq!(times.with_off_on(night), Err(WrongSetting::WhileOff));
    }
    assert!(base.with_wake_at(&[at(7, 1), at(21, 59)]).is_ok());
    // Off at noon.
    let day = Times::NONE
        .with_off_on(Some((at(9, 0), at(17, 0))))
        .unwrap();
    assert!(day.with_wake_at(&[at(8, 59), at(17, 1), at(0, 0)]).is_ok());
    assert_eq!(day.with_wake_at(&[at(12, 0)]), Err(WrongSetting::WhileOff));
    let same = Some((at(7, 0), at(7, 0)));
    assert_eq!(Times::NONE.with_off_on(same), Err(WrongSetting::Twice));
    let twice = [at(1, 0), at(2, 0), at(1, 0)];
    assert_eq!(Times::NONE.with_wake_at(&twice), Err(WrongSetting::Twice));
    let nine: Vec<_> = (0..9).map(|hour| at(hour, 0)).collect();
    assert_eq!(Times::NONE.with_wake_at(&nine), Err(WrongSetting::TooMany));
    assert!(Times::NONE.with_wake_at(&nine[..MOST_TIMES]).is_ok());
}

#[test]
fn it_goes_off_at_night_and_comes_on() {
    let mut device = Device::new(times(&[], Some((at(22, 0), at(7, 0)))), winter(5, 21, 59));
    assert!(!device.is_off());
    for day in 6..20 {
        device.now = winter(day - 1, 22, 0);
        assert!(device.is_off());
        let morning = std::format!("2026-01-{day:02} 07:00:00");
        assert_eq!(device.sleep(), (Due::OnAt, morning));
        assert!(!device.is_off());
    }
}

#[test]
fn a_sleep_in_the_day_ends_at_on_at_too() {
    let mut device = Device::new(times(&[], Some((at(22, 0), at(7, 0)))), winter(5, 12, 0));
    assert_eq!(device.sleep(), (Due::OnAt, "2026-01-06 07:00:00".into()));
    // In light sleep, it wakes to go off in another way.
    device.now = winter(6, 12, 0);
    device.goes_off = true;
    assert_eq!(device.sleep(), (Due::OffAt, "2026-01-06 22:00:00".into()));
    assert!(device.is_off());
    assert_eq!(device.sleep(), (Due::OnAt, "2026-01-07 07:00:00".into()));
}

#[test]
fn nothing_else_wakes_it_while_it_is_off() {
    let set = times(&[at(21, 30), at(7, 30)], Some((at(22, 0), at(7, 0))));
    let mut device = Device::new(set, winter(5, 21, 0));
    // Every 40 minutes.
    device.other = Some(40 * MINUTE);
    assert_eq!(device.sleep(), (Due::WakeAt, "2026-01-05 21:30:00".into()));
    // The next one would be at 22:10.
    assert_eq!(device.sleep(), (Due::OnAt, "2026-01-06 07:00:00".into()));
    assert_eq!(device.sleep(), (Due::WakeAt, "2026-01-06 07:30:00".into()));
    assert_eq!(device.sleep(), (Due::Other, "2026-01-06 08:10:00".into()));
    // Somebody wakes it at night.
    device.now = winter(6, 23, 10);
    assert_eq!(device.sleep(), (Due::OnAt, "2026-01-07 07:00:00".into()));
}

/// The slow clock woke it early, or a connection moves the time back a little.
#[test]
fn a_clock_that_goes_back_a_little_runs_nothing_twice() {
    let set = times(&[at(12, 0)], Some((at(22, 0), at(7, 0))));
    for back in [1, 10_000, 59 * MINUTE] {
        let mut device = Device::new(set, winter(5, 22, 0));
        assert_eq!(device.sleep().0, Due::OnAt);
        device.now = earlier(device.now, back);
        assert!(!device.is_off(), "it just came on");
        assert_eq!(device.sleep(), (Due::WakeAt, "2026-01-06 12:00:00".into()));
        device.now = earlier(device.now, back);
        assert_eq!(device.sleep(), (Due::OnAt, "2026-01-07 07:00:00".into()));
        // Also if it is told only at the wake-up.
        device.now = winter(7, 11, 0);
        let wait = device.plan().unwrap();
        device.now = later(device.now, wait - back.min(30 * MINUTE));
        assert_eq!(device.schedule.woke(device.now, &BERLIN), Some(Due::WakeAt));
        assert_eq!(device.sleep(), (Due::OnAt, "2026-01-08 07:00:00".into()));
    }
}

/// Then the device is off again for hours, and it has to come back.
#[test]
fn a_clock_that_goes_back_far_into_the_night_comes_on_again() {
    let mut device = Device::new(times(&[], Some((at(22, 0), at(7, 0)))), winter(5, 22, 0));
    assert_eq!(device.sleep().0, Due::OnAt);
    device.now = winter(6, 3, 0);
    assert!(device.is_off());
    assert_eq!(device.sleep(), (Due::OnAt, "2026-01-06 07:00:00".into()));
}

#[test]
fn a_jump_forward_runs_once_and_counts_the_others() {
    let set = times(&[at(6, 0), at(12, 0), at(18, 0)], None);
    let mut device = Device::new(set, winter(5, 5, 0));
    // Over two.
    device.now = winter(5, 13, 0);
    assert_eq!(device.sleep(), (Due::WakeAt, "2026-01-05 13:00:00".into()));
    assert_eq!(device.schedule.missed, 1);
    assert_eq!(device.sleep(), (Due::WakeAt, "2026-01-05 18:00:00".into()));
    assert_eq!(device.schedule.missed, 0);
    // Over three days, with three each.
    device.now = winter(8, 18, 30);
    assert_eq!(device.sleep().0, Due::WakeAt);
    assert_eq!(device.schedule.missed, 8);
    assert_eq!(device.sleep(), (Due::WakeAt, "2026-01-09 06:00:00".into()));
}

/// It goes off then, and `on_at` is not the time that was passed. So all of them are missed.
#[test]
fn a_jump_into_the_night_counts_what_it_passed() {
    let set = times(&[at(18, 0), at(21, 0)], Some((at(22, 0), at(7, 0))));
    let mut device = Device::new(set, winter(5, 17, 0));
    device.now = winter(5, 23, 0);
    assert!(device.is_off());
    assert_eq!(device.sleep(), (Due::OnAt, "2026-01-06 07:00:00".into()));
    assert_eq!(device.schedule.missed, 2);
    assert_eq!(device.sleep(), (Due::WakeAt, "2026-01-06 18:00:00".into()));
    assert_eq!(device.schedule.missed, 0);
}

#[test]
fn a_button_before_the_alarm_changes_nothing() {
    let mut device = Device::new(times(&[at(12, 0)], None), winter(5, 11, 0));
    device.plan();
    device.now = winter(5, 11, 30);
    device.schedule.forget_alarm();
    assert_eq!(device.schedule.woke(device.now, &BERLIN), None);
    // It is used over the time, which runs after that.
    device.now = winter(5, 12, 5);
    assert_eq!(device.sleep(), (Due::WakeAt, "2026-01-05 12:05:00".into()));
    assert_eq!(device.schedule.missed, 0);
    assert_eq!(device.sleep(), (Due::WakeAt, "2026-01-06 12:00:00".into()));
}

#[test]
fn a_new_time_catches_nothing_up() {
    let mut device = Device::new(times(&[at(12, 0)], None), winter(5, 13, 0));
    let more = [at(6, 0), at(12, 0), at(13, 30)];
    device.times = times(&more, None);
    assert!(device.schedule.follow(&device.times, device.now, &BERLIN));
    assert!(!device.schedule.follow(&device.times, device.now, &BERLIN));
    assert_eq!(device.sleep(), (Due::WakeAt, "2026-01-05 13:30:00".into()));
    // One that was there keeps its day, also at another place.
    device.now = winter(6, 11, 0);
    device.times = times(&[at(18, 0), at(12, 0)], None);
    device.now = winter(6, 12, 30);
    assert_eq!(device.sleep(), (Due::WakeAt, "2026-01-06 12:30:00".into()));
    device.times = Times::NONE;
    assert_eq!(device.plan(), None);
    assert_eq!(device.schedule.alarm(), None);
}

/// Looks at the wall minute by minute, which is slow and simple. `now` is a whole minute.
fn find(times: &Times, now: Utc, zone: &Zone, other: Option<u64>) -> (Due, Utc) {
    let minute = |utc| {
        let local = zone.local(utc);
        TimeOfDay::new(local.hour, local.minute)
    };
    let night = times.off_on.map(|(off, on)| Night {
        begins: u16::from(off.hour()) * 60 + u16::from(off.minute()),
        ends: u16::from(on.hour()) * 60 + u16::from(on.minute()),
    });
    let is_night = |utc| night.is_some_and(|night| night.holds(utc, zone));
    let day = |utc| zone.local(utc).to_string()[..10].to_string();
    // Every minute that it showed on each day, also those that summer time skips.
    let mut shown = BTreeSet::new();
    let mut before = earlier(now, 2 * DAY);
    let mut look = now;
    let comes = |time: TimeOfDay, before: Utc, utc: Utc, shown: &BTreeSet<_>| {
        let skipped = day(before) == day(utc) && minute(before) < time && time < minute(utc);
        (minute(utc) == time || skipped) && !shown.contains(&(day(utc), time))
    };
    let mut utc = before;
    loop {
        utc = later(utc, MINUTE);
        let all = times.wake_at.iter().flatten().copied();
        let all: Vec<_> = all.chain(times.off_on.map(|(_, on)| on)).collect();
        let come: Vec<_> = all
            .into_iter()
            .filter(|time| comes(*time, before, utc, &shown))
            .collect();
        shown.extend(come.iter().map(|time| (day(utc), *time)));
        if utc > now {
            look = utc;
            if come
                .iter()
                .any(|time| times.off_on.is_some_and(|(_, on)| on == *time))
            {
                return (Due::OnAt, look);
            }
            if !is_night(now) && !is_night(utc) {
                if !come.is_empty() {
                    return (Due::WakeAt, look);
                }
                if other.is_some_and(|other| later(now, other) <= utc) {
                    return (Due::Other, look);
                }
            }
        }
        before = utc;
        assert!(utc < later(now, 4 * DAY), "{times:?} {look}");
    }
}

/// A year of sleeps with random settings, over both changes of summer time.
#[test]
fn every_alarm_is_the_one_of_a_slow_look_at_the_wall() {
    let mut random = Random(0x0123_4567_89AB_CDEF);
    let time = |random: &mut Random| at(random.below(24) as u8, 15 * random.below(4) as u8);
    for (month, day) in [(1, 10), (3, 28), (10, 24)] {
        for _ in 0..10 {
            let mut set = Times::NONE;
            if random.below(3) > 0 {
                let (off, on) = (time(&mut random), time(&mut random));
                set = set.with_off_on(Some((off, on))).unwrap_or(set);
            }
            let wake: Vec<_> = (0..random.below(4)).map(|_| time(&mut random)).collect();
            set = set.with_wake_at(&wake).unwrap_or(set);
            let mut device = Device::new(set, utc(2026, month, day, random.below(24), 0));
            device.other = Some((1 + random.below(600)) * MINUTE);
            for _ in 0..12 {
                let expected = find(&set, device.now, &BERLIN, device.other);
                let (due, _) = device.sleep();
                assert_eq!((due, device.now), expected, "{set:?}");
                // It works for some minutes.
                device.now = later(device.now, MINUTE * random.below(3));
                assert_eq!(device.schedule.missed, 0);
            }
        }
    }
}

/// Any jumps and any buttons. Each time of each day runs at most once, and with those that are reported as missed,
/// none is left out.
#[test]
fn nothing_runs_twice_whatever_the_clock_does() {
    let mut random = Random(0xFEDC_BA98_7654_3210);
    for _ in 0..200 {
        let wake = [at(6, 0), at(12, 0), at(18, 30)];
        let set = times(&wake, Some((at(22, 0), at(5, 0))));
        let begin = winter(5, 8, 0);
        let mut device = Device::new(set, begin);
        let (mut ran, mut latest) = (0, begin);
        for _ in 0..300 {
            let wait = device.plan().unwrap();
            if random.below(4) == 0 {
                // A button, or something else.
                device.now = later(device.now, random.below(wait + 1));
                device.schedule.forget_alarm();
            } else {
                device.now = later(device.now, wait);
                let due = device.schedule.woke(device.now, &BERLIN).unwrap();
                ran += u32::from(due == Due::WakeAt) + device.schedule.missed;
            }
            device.now = later(device.now, random.below(HOUR));
            latest = latest.max(device.now);
            device.now = match random.below(10) {
                0 => later(device.now, random.below(2 * DAY)),
                // Never more than a day behind the latest time.
                1 => earlier(device.now, random.below(DAY / 2)),
                _ => device.now,
            };
            latest = latest.max(device.now);
            device.now = device.now.max(earlier(latest, DAY - 1));
        }
        // What is still due runs now, or counts as missed after the night.
        device.now = later(latest, 1);
        if device.plan().unwrap() == 0 || device.is_off() {
            let due = device.sleep().0;
            ran += u32::from(due == Due::WakeAt) + device.schedule.missed;
        }
        let all = (0..400).flat_map(|day| {
            let midnight = later(winter(5, 0, 0), day * DAY);
            wake.map(|time| {
                let hours = u64::from(time.hour()) * HOUR;
                later(midnight, hours + u64::from(time.minute()) * MINUTE)
            })
        });
        // The zone of Berlin moves an hour in summer, and these runs are long enough for it.
        let summer = |utc: Utc| BERLIN.offset(utc) == 7200;
        let expected = all
            .map(|utc| if summer(utc) { earlier(utc, HOUR) } else { utc })
            .filter(|utc| begin < *utc && *utc <= later(latest, 1))
            .count();
        assert_eq!(ran as usize, expected);
    }
}

#[test]
fn it_survives_as_bytes() {
    let set = times(&[at(6, 0), at(23, 59)], None);
    let mut schedule = Schedule::NEW;
    assert_eq!(Schedule::from_bytes(&schedule.to_bytes()), schedule);
    schedule.follow(&set, winter(5, 7, 0), &BERLIN);
    schedule.plan(&set, winter(5, 7, 0), &BERLIN, None, false);
    schedule.missed = 0x0102_0304;
    assert_eq!(Schedule::from_bytes(&schedule.to_bytes()), schedule);
    assert!(schedule.alarm().is_some());
    for due in [Due::Other, Due::WakeAt, Due::OnAt, Due::OffAt] {
        let mut bytes = schedule.to_bytes();
        bytes[SCHEDULE_LEN - 5] = due as u8 + 1;
        assert_eq!(Schedule::from_bytes(&bytes).alarm().unwrap().1, due);
    }
    // Any noise is a schedule, and nothing panics.
    let mut random = Random(77);
    for _ in 0..1000 {
        let bytes = core::array::from_fn(|_| random.below(256) as u8);
        let mut schedule = Schedule::from_bytes(&bytes);
        schedule.woke(winter(5, 7, 0), &BERLIN);
        schedule.plan(&set, winter(5, 7, 0), &BERLIN, Some(5), true);
    }
}

#[test]
fn it_says_what_is_set_and_what_comes_next() {
    let show = |set: Times, now: Option<Utc>, goes_off| {
        let mut schedule = Schedule::NEW;
        if let Some(now) = now {
            schedule.follow(&set, now, &BERLIN);
        }
        let mut text = std::string::String::new();
        let now = now.map(|now| (now, BERLIN));
        let done = schedule.show(&mut text, &set, now, false, goes_off);
        done.unwrap();
        text
    };
    assert_eq!(show(Times::NONE, None, false), "");
    let set = times(&[at(8, 5), at(18, 0)], Some((at(22, 0), at(7, 0))));
    let head = "off        from 22:00 to 07:00, and sleeps deep then\nwakes at   08:05 18:00\n";
    for (now, goes_off, next) in [
        (None, false, "unknown, as the time is"),
        (
            Some(winter(5, 18, 30)),
            false,
            "2026-01-06 07:00:00, to come on",
        ),
        (
            Some(winter(5, 18, 30)),
            true,
            "2026-01-05 22:00:00, to go off",
        ),
        (Some(winter(5, 7, 30)), true, "2026-01-05 08:05:00, to wake"),
    ] {
        assert_eq!(
            show(set, now, goes_off),
            std::format!("{head}next       {next}\n")
        );
    }
}

/// A step of `wake_every` can end in the same millisecond, and then the device still learns that it came on.
#[test]
fn coming_on_wins_against_a_step_at_the_same_moment() {
    let set = times(&[], Some((at(22, 0), at(7, 0))));
    let mut schedule = Schedule::NEW;
    let now = winter(5, 6, 0);
    let mut before = schedule;
    // In the evening, a step of 11 hours ends at 7:00.
    let evening = winter(4, 20, 0);
    let hours = |hours: u64| hours * 3_600_000_000;
    let wait = before.plan(&set, evening, &BERLIN, Some(hours(11)), false);
    assert_eq!(wait, Some(hours(11)));
    assert_eq!(before.woke(winter(5, 7, 0), &BERLIN), Some(Due::OnAt));
    // An alarm counts once.
    schedule.plan(&set, now, &BERLIN, None, false);
    assert_eq!(schedule.woke(winter(5, 7, 0), &BERLIN), Some(Due::OnAt));
    assert_eq!(schedule.woke(winter(5, 7, 1), &BERLIN), None);
}
