//! Waking, going off and coming on by the time of day: where its state is kept. The rules are in `auris-clock`.

use core::{
    cell::UnsafeCell,
    fmt::{self, Write},
    sync::atomic::AtomicU32,
};

use auris_chip_esp32::{cpu, reset};
pub use auris_clock::TimeOfDay;
use auris_clock::{Due, SCHEDULE_LEN, Schedule, Times, Utc, Zone};
use auris_kernel_esp32::crash;
use auris_runtime_esp32::println;
use auris_sleep::{
    kept::{self, HEAD},
    unused::{ByClock, WrongSetting},
};

use crate::{clock, sleep};

#[derive(Clone, Copy)]
struct State {
    times: Times,
    schedule: Schedule,
    /// Goes up with each change, as that of the clock does.
    changes: u32,
    has_begun: bool,
    /// What the last sleep was for, if the time ended it.
    woke_for: Option<Due>,
}

struct Cell(UnsafeCell<State>);
// SAFETY: only `with` uses it, with every interrupt masked, and there is one core.
unsafe impl Sync for Cell {}
static STATE: Cell = Cell(UnsafeCell::new(State {
    times: Times::NONE,
    schedule: Schedule::NEW,
    changes: 0,
    has_begun: false,
    woke_for: None,
}));

fn with<R>(work: impl FnOnce(&mut State) -> R) -> R {
    // SAFETY: see above. No `work` in here calls this again.
    cpu::masked(|| work(unsafe { &mut *STATE.0.get() }))
}

const WORDS: usize = HEAD + SCHEDULE_LEN.div_ceil(4);
#[unsafe(link_section = ".rtc_slow.schedule")]
static KEPT: [[AtomicU32; WORDS]; 2] = [const { [const { AtomicU32::new(0) }; WORDS] }; 2];

fn save(schedule: &Schedule) {
    let bytes = schedule.to_bytes();
    // No other thread gets in between.
    cpu::masked(|| kept::write([&KEPT[0], &KEPT[1]], &crash::running_build(), &bytes));
}

/// What the last start left, if there is a time that it can go on with.
fn last() -> Option<Schedule> {
    if reset::slow_clock_restarted() {
        return None;
    }
    let mut bytes = [0; SCHEDULE_LEN];
    // Without this, the compiler could count on the zeros above.
    let kept = core::hint::black_box(&KEPT);
    kept::read([&kept[0], &kept[1]], &crash::running_build(), &mut bytes)
        .then(|| Schedule::from_bytes(&bytes))
}

/// The time and the zone, if both are known.
fn now() -> Option<(Utc, Zone)> {
    Some((clock::now()?, clock::zone()?))
}

/// Goes on with what the last start left.
#[inline(never)]
fn begin() {
    if with(|state| state.has_begun) {
        return;
    }
    let mut schedule = last().unwrap_or(Schedule::NEW);
    let by_time = sleep::woken_from_deep().is_some_and(|(by_time, _)| by_time);
    let due = woke(&mut schedule, by_time);
    with(|state| {
        // Two threads can get here, and only one of them counts.
        if !state.has_begun {
            state.has_begun = true;
            state.schedule = schedule;
            state.woke_for = due;
        }
    });
}

/// Takes note of what the device woke for, and keeps it at once. So it does not run again if the program crashes
/// after this.
fn woke(schedule: &mut Schedule, by_time: bool) -> Option<Due> {
    let due = match (by_time, now()) {
        (true, Some((now, zone))) => schedule.woke(now, &zone),
        _ => {
            schedule.forget_alarm();
            None
        }
    };
    save(schedule);
    due
}

/// The board module calls this after the clock is there.
pub fn set_up(wake_at: &[TimeOfDay], off_on: Option<(TimeOfDay, TimeOfDay)>) {
    let times = Times::NONE.with_off_on(off_on);
    let times = times.and_then(|times| times.with_wake_at(wake_at));
    set(times.expect("`auris build` checks these times"));
    // After deep sleep, the start before has said it.
    if now().is_none() && sleep::woken_from_deep().is_none() {
        println!(
            "nobody has told the device the time yet. Until then, no time of day wakes it or switches it off"
        );
    }
}

fn set(times: Times) {
    begin();
    with(|state| state.times = times);
    follow();
}

pub fn set_wake_at(times: &[TimeOfDay]) -> Result<(), WrongSetting> {
    begin();
    set(self::times().with_wake_at(times)?);
    Ok(())
}

pub fn set_off_on(off_on: Option<(TimeOfDay, TimeOfDay)>) -> Result<(), WrongSetting> {
    begin();
    set(times().with_off_on(off_on)?);
    Ok(())
}

fn times() -> Times {
    with(|state| state.times)
}

/// The settings or the time have changed. What is new counts only from now on.
#[inline(never)]
pub(crate) fn follow() {
    begin();
    let Some((now, zone)) = now() else { return };
    loop {
        let State {
            times,
            mut schedule,
            changes,
            ..
        } = with(|state| *state);
        let is_new = schedule.follow(&times, now, &zone);
        let is_mine = with(|state| {
            let is_mine = state.changes == changes;
            if is_mine {
                state.schedule = schedule;
                state.changes = changes.wrapping_add(1);
            }
            is_mine
        });
        if is_mine {
            if is_new {
                save(&schedule);
            }
            return;
        }
    }
}

/// Whether a time of day can wake it.
pub(crate) fn wakes() -> ByClock {
    match times().is_empty() {
        true => ByClock::Never,
        false if now().is_some() => ByClock::Yes,
        false => ByClock::WithoutTime,
    }
}

/// Whether it should be off now. Never on a guess.
pub(crate) fn is_off() -> bool {
    begin();
    let state = with(|state| *state);
    now().is_some_and(|(now, zone)| state.schedule.is_off(&state.times, now, &zone))
}

/// In how many milliseconds it goes off next.
pub(crate) fn off_in() -> Option<u64> {
    let (now, zone) = now()?;
    let off = Schedule::next_off(&times(), now, &zone)?;
    Some(off.as_millis() - now.as_millis())
}

/// For how long to sleep, from how long that is without the time of day. The caller has masked the interrupts.
pub(crate) fn plan(other: Option<u64>, goes_off: bool) -> Option<u64> {
    let Some((now, zone)) = now() else {
        return other;
    };
    with(|state| {
        let times = state.times;
        let wait = state.schedule.plan(&times, now, &zone, other, goes_off);
        save(&state.schedule);
        state.changes = state.changes.wrapping_add(1);
        wait
    })
}

/// After a long light sleep. Returns whether it woke only to go off in another way.
#[cfg(feature = "light-sleep")]
pub(crate) fn woke_light(by_time: bool) -> bool {
    let mut schedule = with(|state| state.schedule);
    let due = woke(&mut schedule, by_time);
    with(|state| {
        state.schedule = schedule;
        state.woke_for = due;
        state.changes = state.changes.wrapping_add(1);
    });
    due == Some(Due::OffAt)
}

/// Whether it came on for `on_at`.
pub(crate) fn came_on() -> bool {
    begin();
    with(|state| state.woke_for) == Some(Due::OnAt)
}

pub(crate) fn missed() -> u32 {
    begin();
    with(|state| state.schedule.missed)
}

/// What `auris inspect power` says about it.
#[cfg_attr(any(not(feature = "shell"), feature = "shell-off"), expect(dead_code))]
#[inline(never)]
pub(crate) fn show(out: &mut dyn Write) -> fmt::Result {
    begin();
    let state = with(|state| *state);
    let light = sleep::settings().light_when_off;
    let goes_off = sleep::settings().light && !light;
    state
        .schedule
        .show(out, &state.times, now(), light, goes_off)
}
