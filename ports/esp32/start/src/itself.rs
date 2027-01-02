//! Sleep that no program asks for: after a time without use, and while the device should be off.
//!
//! A thread of the system does it. It has the lowest priority, so a thread that never waits keeps the device awake.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use auris_chip_esp32::timer;
use auris_kernel::{Duration, Priority, Stack, ThreadCx, spawn_raw};
use auris_runtime_esp32::println;
use auris_sleep::unused::{self, WrongSetting};

use crate::sleep::{self, How, Refusal};

/// What the last use was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// The start of the program, or that it woke.
    Start,
    /// The time woke it, and the settings say that this is not use.
    TimedWake,
    /// Something came over the cable.
    Cable,
    /// The program said so.
    Program,
    /// The time was set for the first time, or jumped.
    Time,
    Pin(u8),
}

/// In seconds since the start, rounded up.
static LAST_USE: AtomicU32 = AtomicU32::new(0);
static LAST_BY: AtomicU32 = AtomicU32::new(0);
/// In milliseconds, or 0.
static AFTER: AtomicU32 = AtomicU32::new(0);

/// Somebody uses the device, so the time begins anew.
pub fn used(by: By) {
    LAST_USE.store(timer::now().div_ceil(1_000_000) as u32, Relaxed);
    LAST_BY.store(
        match by {
            By::Start => 0,
            By::Cable => 1,
            By::Program => 2,
            By::Time => 3,
            By::TimedWake => 4,
            By::Pin(pin) => 0x100 | u32::from(pin),
        },
        Relaxed,
    );
}

/// How many milliseconds ago the last use was, and what it was.
pub(crate) fn last_use() -> (u64, By) {
    let by = match LAST_BY.load(Relaxed) {
        0 => By::Start,
        1 => By::Cable,
        2 => By::Program,
        3 => By::Time,
        4 => By::TimedWake,
        pin => By::Pin(pin as u8),
    };
    let at = u64::from(LAST_USE.load(Relaxed)) * 1000;
    ((timer::now() / 1000).saturating_sub(at), by)
}

pub(crate) fn after() -> Option<u32> {
    Some(AFTER.load(Relaxed)).filter(|&ms| ms != 0)
}

pub(crate) fn set_up(after_ms: u32) {
    AFTER.store(after_ms, Relaxed);
}

/// `None` for never.
pub fn set_after(ms: Option<u64>) -> Result<(), WrongSetting> {
    let ms = match ms {
        None => 0,
        Some(ms) if unused::is_sensible(ms) => ms as u32,
        Some(_) => return Err(WrongSetting::OutOfRange),
    };
    AFTER.store(ms, Relaxed);
    if ms != 0 {
        start();
    }
    Ok(())
}

/// Also what the program gives to `sleep::before` runs on it.
const STACK: usize = 4096;

/// Starts the thread, once.
pub fn start() {
    static THREAD: Stack<STACK> = Stack::new();
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Relaxed) {
        return;
    }
    // SAFETY: only this thread gets the stack, because this happens once.
    unsafe {
        spawn_raw(
            "auris sleep",
            Priority::new(1),
            core::ptr::from_ref(&THREAD).cast_mut().cast(),
            STACK,
            run,
            0,
        )
    }
    .expect("the program leaves room for a thread of the system");
}

/// It looks at least this often, because the time can jump and settings can change. In light sleep, the chip wakes
/// as often anyway, to count its slow clock.
const LOOK_AGAIN_MS: u64 = 10_000;
/// After something kept the device awake.
const TRY_AGAIN: Duration = Duration::from_millis(1000);

extern "C" fn run(_: usize) -> ! {
    // SAFETY: the entry function of a thread.
    let cx = unsafe { ThreadCx::new() };
    // The reason that it has said last. Another one is worth a line too.
    let mut said = None;
    loop {
        // Also long before it is time to sleep.
        sleep::warn();
        let (is_off, off_in) = by_clock();
        let settings = sleep::settings();
        let (idle, by) = last_use();
        match unused::left(idle, after(), is_off, by == By::TimedWake) {
            Some(0) => {
                let light = match is_off {
                    true => settings.light_when_off,
                    false => settings.light,
                };
                match sleep::sleep(&cx, if light { How::Light } else { How::Deep }) {
                    Ok(()) => said = None,
                    Err(why) => {
                        if said != Some(why) {
                            said = Some(why);
                            match why {
                                Refusal::Held(pins) => println!(
                                    "it is time to sleep, but the button on GPIO {} is pressed",
                                    pins.trailing_zeros()
                                ),
                                _ => println!(
                                    "it is time to sleep, but the device stays awake: {why:?}"
                                ),
                            }
                        }
                        cx.sleep(TRY_AGAIN);
                    }
                }
            }
            left => {
                said = None;
                let next = left.into_iter().chain(off_in).min();
                let ms = next.unwrap_or(u64::MAX).clamp(1, LOOK_AGAIN_MS);
                cx.sleep(Duration::from_millis(ms));
            }
        }
    }
}

#[cfg(feature = "schedule")]
fn by_clock() -> (bool, Option<u64>) {
    (crate::schedule::is_off(), crate::schedule::off_in())
}
#[cfg(not(feature = "schedule"))]
fn by_clock() -> (bool, Option<u64>) {
    (false, None)
}
