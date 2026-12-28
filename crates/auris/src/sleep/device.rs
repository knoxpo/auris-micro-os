//! What only works on a chip.

use core::convert::Infallible;

use auris_kernel::{Deadline, Mutex};
use auris_start_esp32::sleep::awake;
pub use auris_start_esp32::sleep::missed;
use auris_start_esp32::sleep::{self, Refusal};
/// Keeps the device awake as long as it exists. [`stay_awake`] makes it.
#[derive(Debug)]
#[must_use = "it ends as soon as nobody has it any more, so give it a name such as _awake"]
pub struct Awake(#[expect(dead_code, reason = "only its end matters")] awake::Awake);

/// Only for the code that `board!` makes.
#[doc(hidden)]
pub use auris_start_esp32::sleep::{Settings as __Settings, set_up as __set_up};

use super::{Keep, Kept};
use crate::{Duration, ThreadCx, wiring::Button};

/// Why the device woke up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Wake {
    /// `wake_every` or [`wake_in`].
    Time,
    /// One or several buttons, also if the time came with them.
    Buttons(Buttons),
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
    /// that on purpose, there is [`off`]. With `mode = "light"`, only [`wake_in`] counts here.
    NoWakeUp,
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
    /// This lock is held: one of [`stay_awake`], or one of the system. `i2c` is a transfer, and `cable` means
    /// that something came over the cable during the last 30 seconds.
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
    sleep::sleep(cx, false).map_err(why)
}

/// Switches the device off, for storage and transport. **No time and no button brings it back,** only the
/// reset pin, or the power off and on.
pub fn off(cx: &ThreadCx) -> Result<Infallible, StaysAwake> {
    sleep::sleep(cx, true).map_err(why)
}

fn why(refusal: Refusal) -> StaysAwake {
    match refusal {
        Refusal::NoWakeUp => StaysAwake::NoWakeUp,
        Refusal::Trial => StaysAwake::Trial,
        Refusal::Update => StaysAwake::Update,
        Refusal::Flash => StaysAwake::Flash,
        Refusal::Held(pins) => StaysAwake::Pressed(Buttons(pins)),
        Refusal::Radio => StaysAwake::Radio,
        Refusal::Emulator => StaysAwake::Emulator,
        Refusal::Lock(name) => StaysAwake::Lock(name),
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
pub fn woken() -> Option<Wake> {
    sleep::woken().map(|(_, pins)| match pins {
        0 => Wake::Time,
        pins => Wake::Buttons(Buttons(pins)),
    })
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
