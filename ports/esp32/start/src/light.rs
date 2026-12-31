//! Light sleep in the idle time: when no thread has anything to do, the chip sleeps until the next deadline,
//! a level on a pin, or something on the cable. No thread notices it, except by the time that waking takes.

use core::{
    cell::UnsafeCell,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use auris_chip_esp32::{
    console::Console,
    cpu,
    pin::{self, CABLE, Pin},
    radio, reset,
    sleep::{self as chip, Woke},
    timer, watchdog,
};
pub use auris_kernel_esp32::levels::wait as wait_for_level;
use auris_kernel_esp32::{flash::is_writing, idle};
use auris_sleep::{
    Rate,
    light::{Margin, RECOUNT_US, Signal, clock_after, wake_at},
};

use crate::sleep;

/// What the sleeps so far were like.
#[derive(Clone, Copy, Debug)]
pub struct Asleep {
    pub times: u32,
    /// How often a pin ended one, and not the time.
    pub by_pins: u32,
    /// All of them together, in microseconds.
    pub slept: u64,
    /// The longest that a deadline had to wait for the chip, in microseconds.
    pub latest: u32,
    /// How long before a deadline the chip wakes now.
    pub margin: Margin,
    /// The chip did not fall asleep once, and is not asked again.
    pub broken: bool,
}

struct State {
    asleep: Asleep,
    /// `None` if the slow clock could not be counted.
    rate: Option<Rate>,
    /// When that was, in microseconds.
    counted: Option<u64>,
}

struct Shared(UnsafeCell<State>);
// SAFETY: only `with` uses it, with every interrupt masked, and there is one core.
unsafe impl Sync for Shared {}
static STATE: Shared = Shared(UnsafeCell::new(State {
    asleep: Asleep {
        times: 0,
        by_pins: 0,
        slept: 0,
        latest: 0,
        margin: Margin::new(),
        broken: false,
    },
    rate: None,
    counted: None,
}));

fn with<R>(work: impl FnOnce(&mut State) -> R) -> R {
    // SAFETY: see above. No `work` in here calls this again.
    cpu::masked(|| work(unsafe { &mut *STATE.0.get() }))
}

pub fn asleep() -> Asleep {
    with(|state| state.asleep)
}

/// From now on, the idle thread sleeps. In the emulator only with pretended sleep.
pub(crate) fn set_up() {
    if !reset::emulated() || cfg!(feature = "pretended-sleep") {
        idle::set(idle);
    }
}

/// Runs in the idle thread, again and again.
fn idle() {
    sleep::warn();
    // Each look at the system is made with interrupts masked, and either sleeps or waits right after it. So
    // no interrupt can change anything in between and then be waited for.
    let worth_it = cpu::masked(|| {
        let free = with(|state| next_wake(state, timer::now(), 0).is_some());
        if !free {
            look_again();
            idle::wait();
        }
        free
    });
    if !worth_it {
        return;
    }
    // Both take some milliseconds, and anything may interrupt them.
    Console::flush();
    let now = timer::now();
    if with(|state| state.counted.is_none_or(|at| now - at >= RECOUNT_US)) {
        let rate = sleep::count();
        with(|state| (state.rate, state.counted) = (rate, Some(now)));
    }
    cpu::masked(|| {
        // Somebody has printed since then, so do it all again.
        if Console::is_done() && !with(sleep_now) {
            idle::wait();
        }
    });
}

/// While something keeps the device awake, the idle thread looks at it each second, also if no thread ever wants
/// to go on. Otherwise nobody would warn of a lock, and nobody would notice that the time after an input is
/// over. The kernel sets its own alarm again after this one.
fn look_again() {
    let soon = timer::now() + 1_000_000;
    if sleep::stays_awake() && timer::alarm().is_none_or(|at| at > soon) {
        timer::set_alarm(soon);
    }
}

/// The tick that would wake the chip, or `None` if it must not or need not sleep. `now` and `ticks` are the
/// same moment.
fn next_wake(state: &State, now: u64, ticks: u64) -> Option<u64> {
    let stays = state.asleep.broken
        || cpu::interrupt_waits()
        || sleep::stays_awake()
        || is_writing()
        || radio::is_on()
        || auris_chip_esp32::second_core_runs();
    if stays {
        return None;
    }
    // Without a count, this only says if it is worth to count.
    let rate = state.rate.unwrap_or(Rate::nominal(150_000));
    let wake = wake_at(now, ticks, timer::alarm(), state.asleep.margin, rate)?;
    (!pin::any_edges()).then_some(wake)
}

/// Returns whether the chip slept.
fn sleep_now(state: &mut State) -> bool {
    // In this order before and after, so that both take the same time.
    let ticks_before = chip::ticks();
    let before = timer::now();
    let wake = next_wake(state, before, ticks_before);
    let (Some(wake), Some(rate)) = (wake, state.rate) else {
        return false;
    };
    let deadline = timer::alarm();
    // SAFETY: interrupts are masked, and all the rest was looked at above.
    let (woke, ticks, now) = unsafe { sleep_until(wake, (before, ticks_before), rate) };

    let asleep = &mut state.asleep;
    match woke {
        Woke::Never => {
            asleep.broken = true;
            return false;
        }
        Woke::Time => asleep.margin.learn(rate.micros(ticks.saturating_sub(wake))),
        Woke::Pins => {
            asleep.by_pins += 1;
        }
    }
    asleep.times += 1;
    asleep.slept += now - before;
    let late = deadline.map_or(0, |deadline| now.saturating_sub(deadline));
    asleep.latest = asleep.latest.max(u32::try_from(late).unwrap_or(u32::MAX));
    true
}

/// Returns what ended the sleep, and the time on both clocks. `begin` is the moment before it on both of them.
///
/// # Safety
/// As for [`chip::light`].
#[inline(always)]
unsafe fn sleep_until(wake: u64, begin: (u64, u64), rate: Rate) -> (Woke, u64, u64) {
    let deadline = timer::alarm();
    // The manual names no time for the crystal. ESP-IDF gives it 1 ms.
    let crystal_wait = rate.ticks(1_000) as u16;
    // SAFETY: promised by the caller.
    let woke = unsafe { chip::light(wake, crystal_wait) };
    let ticks = chip::ticks();
    let now = clock_after(begin.0, begin.1, ticks, rate);
    // SAFETY: it is the time, and it did not go back. The alarm is set again right after it.
    unsafe { timer::set(now) };
    timer::set_alarm(deadline.unwrap_or(u64::MAX));
    (woke, ticks, now)
}

static LONG_SLEEPS: AtomicU32 = AtomicU32::new(0);

/// How often the device slept through the waits of its threads.
pub fn long_sleeps() -> u32 {
    LONG_SLEEPS.load(Relaxed)
}

/// What ended a long sleep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    Time,
    /// A button or the cable.
    Pins(Signal),
    /// The chip did not fall asleep.
    Never,
}

/// Whether the chip could not sleep before.
pub(crate) fn is_broken() -> bool {
    with(|state| state.asleep.broken)
}

/// Sleeps until `alarm`, a button, or something on the cable. The waits of the threads do not end it. They are
/// over afterwards, all at once.
///
/// # Safety
/// As for [`chip::light`].
pub(crate) unsafe fn long(alarm: u64, rate: Rate, high: u64, low: u64) -> End {
    let watched = watchdog::pause();
    // A thread that waits for one of them has set it up already.
    let mut own = 0;
    let mut arm = |pin: Pin, level: bool| {
        if !pin.is_awaited() {
            pin.await_level(level);
            own |= 1u64 << pin.number();
        }
    };
    for (pins, level) in [(high, true), (low, false)] {
        for pin in (0..40).filter(|pin| pins >> pin & 1 != 0) {
            arm(Pin::new(pin).expect("`auris build` knows it"), level);
        }
    }
    // Without a computer, the line can be low all the time.
    #[cfg(any(
        all(feature = "shell", not(feature = "shell-off")),
        feature = "update",
        feature = "clock"
    ))]
    if crate::cable::is_read() && CABLE.read() {
        arm(CABLE, false);
    }
    let cable = u64::from(CABLE.is_awaited()) << CABLE.number();
    let begin = (timer::now(), chip::ticks());
    // SAFETY: promised by the caller.
    let (woke, _, now) = unsafe { sleep_until(alarm, begin, rate) };
    // This runs in the thread that asked for the sleep, which did nothing meanwhile.
    #[cfg(feature = "task-times")]
    auris_kernel::slept(now - begin.0);
    // The contact of a button can be open again right now, because it bounces.
    let seen = pin::seen_levels() | sleep::held(high, true) | sleep::held(low, false);
    for pin in (0..40).filter(|pin| own >> pin & 1 != 0) {
        match pin == CABLE.number() {
            true => CABLE.ignore(),
            false => Pin::new(pin).expect("it was one before").ignore(),
        }
    }
    watchdog::go_on(watched);
    LONG_SLEEPS.fetch_add(1, Relaxed);
    with(|state| {
        let asleep = &mut state.asleep;
        asleep.broken = woke == Woke::Never;
        asleep.times += 1;
        asleep.by_pins += u32::from(woke == Woke::Pins);
        asleep.slept += now - begin.0;
    });
    match woke {
        Woke::Never => End::Never,
        Woke::Time => End::Time,
        Woke::Pins => End::Pins(Signal::of(seen, high | low, cable)),
    }
}
