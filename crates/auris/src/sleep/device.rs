//! What only works on a chip.

use core::convert::Infallible;

use auris_kernel::{Deadline, Mutex};
use auris_start_esp32::sleep::awake;
pub use auris_start_esp32::sleep::missed;
use auris_start_esp32::{
    itself::{self, By},
    sleep::{self, Refusal, Woken},
};
/// Keeps the device awake as long as it exists. [`stay_awake`] makes it.
#[derive(Debug)]
#[must_use = "it ends as soon as nobody has it any more, so give it a name such as _awake"]
pub struct Awake(#[expect(dead_code, reason = "only its end matters")] awake::Awake);

pub use auris_sleep::unused::WrongSetting;
#[cfg(feature = "schedule")]
#[doc(hidden)]
pub use auris_start_esp32::schedule::set_up as __set_times;
/// Only for the code that `board!` makes.
#[doc(hidden)]
pub use auris_start_esp32::{
    itself::start as __by_itself,
    sleep::{Settings as __Settings, set_up as __set_up},
};

use super::{Keep, Kept};
use crate::{Duration, ThreadCx, wiring::Button};

/// Why the device woke up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Wake {
    /// `wake_every`, `wake_at` or [`wake_in`].
    Time,
    /// `on_at`: the device was off, and comes on again.
    OnTime,
    /// One or several buttons, also if the time came with them.
    Buttons(Buttons),
    /// Something came over the cable. Only from light sleep.
    Cable,
    /// A button or the cable, and the device cannot tell which. Only from light sleep. The signal was over before the
    /// chip was awake: a very short press, or a few characters. If only one of them could wake it, it says that one.
    Unknown,
}

/// Some of the buttons that can wake the device.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Buttons(u64);

impl Buttons {
    pub fn has(&self, button: &Button) -> bool {
        self.0 >> button.pin & 1 != 0
    }
}

impl core::fmt::Debug for Buttons {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        f.write_str("on GPIO ")?;
        let pins = (0..64).filter(|pin| self.0 >> pin & 1 != 0);
        f.debug_list().entries(pins).finish()
    }
}

/// Why the device stays awake. Most of them pass, so try again later, for example after a second.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum StaysAwake {
    /// Nothing would ever wake it: no `wake_every`, no button with `wake = true`, and no [`wake_in`]. For
    /// that on purpose, there is [`off`]. With `mode = "light"`, no button counts here, unless `off_mode` is
    /// `"deep"`.
    NoWakeUp,
    /// Only a time of day would wake it, and nobody has told the device the time yet.
    NoTime,
    /// A new version has not shown yet that it works. The bootloader would take the wake-up for a failed
    /// start, and go back to the old version.
    Trial,
    /// An update came in during the last 30 seconds, or waits for its restart.
    Update,
    /// Another thread writes to flash at this moment.
    Flash,
    /// These buttons are pressed, and would wake it at once.
    Pressed(Buttons),
    /// The radio is on. Sleep beside it is planned.
    Radio,
    /// The emulator cannot sleep.
    Emulator,
    /// This lock is held: one of [`stay_awake`], or one of the system. `i2c` is a transfer, `cable` means that
    /// something came over the cable during the last 30 seconds, and `command` that a command of the shell runs.
    Lock(&'static str),
}

/// The same as [`deep`]. With `mode = "light"`, the device sleeps by itself while all threads wait, and needs
/// neither of the two for it.
///
/// It does not wait for anything, so an error comes back at once.
pub fn now(cx: &ThreadCx) -> Result<Infallible, StaysAwake> {
    deep(cx)
}

/// Sends the device to deep sleep, until a time or a button wakes it. Then the program starts from its
/// top.
///
/// Outputs go to the level that switches them off, or stay as they are with `in_sleep = "keep"` in the
/// board file. They keep that level until the program takes the board again. After an error, nothing has
/// changed.
pub fn deep(cx: &ThreadCx) -> Result<Infallible, StaysAwake> {
    sleep::deep(cx, false).map_err(why)
}

/// Switches the device off, for storage and transport. **No time and no button brings it back,** only the
/// reset pin, or the power off and on.
pub fn off(cx: &ThreadCx) -> Result<Infallible, StaysAwake> {
    sleep::deep(cx, true).map_err(why)
}

fn why(refusal: Refusal) -> StaysAwake {
    match refusal {
        Refusal::NoWakeUp => StaysAwake::NoWakeUp,
        Refusal::NoTime => StaysAwake::NoTime,
        Refusal::Trial => StaysAwake::Trial,
        Refusal::Update => StaysAwake::Update,
        Refusal::Flash => StaysAwake::Flash,
        Refusal::Held(pins) => StaysAwake::Pressed(Buttons(pins)),
        Refusal::Radio => StaysAwake::Radio,
        Refusal::Emulator => StaysAwake::Emulator,
        Refusal::Lock(name) => StaysAwake::Lock(name),
        // Only light sleep has these.
        Refusal::Busy | Refusal::Broken => StaysAwake::Lock("light sleep"),
    }
}

/// Keeps the device awake until the result goes away, also if the function returns early. Several locks can be
/// held at once, and the device sleeps after the last one.
///
/// `limit` is the time that the work should not exceed. **After it, the lock still holds,** and the device
/// prints a warning with the name, once. `auris inspect power` shows it too. 8 locks can have a name at a time.
/// More of them hold as well, without one.
///
/// ```ignore
/// let _awake = sleep::stay_awake("calibration", Duration::from_millis(120_000));
/// ```
pub fn stay_awake(name: &'static str, limit: Duration) -> Awake {
    let limit = u32::try_from(limit.as_micros() / 1000).unwrap_or(u32::MAX);
    Awake(awake::Awake::new(awake::Owner::Program, name, limit))
}

/// Wakes the device this long after it falls asleep, for the next sleep only. A step of `wake_every`
/// that comes earlier still counts. The longest is 30 days.
pub fn wake_in(time: Duration) {
    sleep::wake_in(time.as_micros());
}

/// Whether `auris.toml` has `mode = "light"`.
#[cfg(feature = "light-sleep")]
pub(crate) fn is_light() -> bool {
    sleep::settings().light
}

/// Why this start of the program is a wake-up. `None` after power on, a restart, an update or a crash.
///
/// Light sleep needs no new start. If the device slept light after a time without use, or while it was off, this
/// says from then on what ended the last of those sleeps. The short ones in the idle time do not count.
pub fn woken() -> Option<Wake> {
    sleep::woken().map(|woken| match woken {
        Woken::Time => Wake::Time,
        Woken::OnTime => Wake::OnTime,
        Woken::Pins(pins) => Wake::Buttons(Buttons(pins)),
        Woken::Cable => Wake::Cable,
        Woken::Unknown => Wake::Unknown,
    })
}

/// Somebody uses the device, so the time of `after` begins anew. Buttons of the board file, the cable and updates
/// say so by themselves, as soon as a thread looks at the button. This is for everything else, such as a sensor that
/// sees movement. With `timed_wake_is_use = false`, a wake-up by time does not count, and a program that wants to stay
/// awake after one calls this.
pub fn used() {
    itself::used(By::Program);
}

/// A button, by its pin.
pub(crate) fn used_by(pin: u8) {
    itself::used(By::Pin(pin));
}

/// Calls `work` before each deep sleep, before [`off`], and before the long light sleep after a time without use. It
/// can store data and switch parts off. Before the short sleeps in the idle time, it does not run.
///
/// **It may take one second.** After that, the device says so, and still waits for it. It runs on the thread that
/// asked for the sleep, or on one of the system with 4 KiB of stack. If something else keeps the device awake at the
/// last moment, the device does not sleep, and `work` runs again before the next try.
///
/// ```ignore
/// sleep::before(|cx| COUNT.set(cx, &TURNS.load(Relaxed)));
/// ```
pub fn before(work: fn(&ThreadCx)) {
    sleep::before(work);
}

/// Changes `after`: the device sleeps by itself when nothing used it for this long, from 10 seconds to 24 hours.
/// `None` is never. It lasts until the next start, also after deep sleep, and then `auris.toml` counts again. A program
/// that lets people choose keeps the value in its storage, and calls this at each start after `Board::take`.
///
/// It sleeps as `mode` says.
pub fn set_after(time: Option<Duration>) -> Result<(), WrongSetting> {
    itself::set_after(time.map(|time| time.as_micros() / 1000))
}

/// Changes `wake_at`, until the next start, as [`set_after`] does. There can be 8. For a time that is new, only
/// what lies ahead counts. Needs the feature `schedule`, which `auris build` turns on for a project with `wake_at` or
/// `off_at`.
#[cfg(feature = "schedule")]
pub fn set_wake_at(times: &[crate::clock::TimeOfDay]) -> Result<(), WrongSetting> {
    auris_start_esp32::schedule::set_wake_at(times)
}

/// Changes `off_at` and `on_at`, until the next start, as [`set_after`] does. `None` is never off. Needs the feature
/// `schedule` too.
#[cfg(feature = "schedule")]
pub fn set_off(
    off_on: Option<(crate::clock::TimeOfDay, crate::clock::TimeOfDay)>,
) -> Result<(), WrongSetting> {
    auris_start_esp32::schedule::set_off_on(off_on)?;
    if off_on.is_some() {
        itself::start();
    }
    Ok(())
}

/// The other threads wait while one reads or writes.
static IN_USE: Mutex<()> = Mutex::new(());
/// Where that memory is.
const MEMORY: core::ops::Range<usize> = 0x5000_0000..0x5000_2000;

impl<T: Keep> Kept<T> {
    /// The last value that this program has set. `None` if there is none, or if it is damaged.
    ///
    /// # Panics
    /// If the static has no `#[auris::kept]`.
    pub fn get(&'static self, cx: &ThreadCx) -> Option<T> {
        self.check();
        let _alone = IN_USE.lock(cx, Deadline::NEVER);
        self.0.read(&sleep::mark())
    }

    /// The old value stays until the new one is complete, also if the device restarts meanwhile.
    ///
    /// # Panics
    /// As [`get`](Self::get) does.
    pub fn set(&'static self, cx: &ThreadCx, value: &T) {
        self.check();
        let _alone = IN_USE.lock(cx, Deadline::NEVER);
        self.0.write(&sleep::mark(), value);
    }

    fn check(&self) {
        assert!(
            MEMORY.contains(&self.0.address()),
            "a static with the type Kept needs #[auris::kept] in front of it"
        );
    }
}
