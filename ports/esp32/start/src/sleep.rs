//! Deep sleep for programs: what has to be true before, when the chip wakes, and what it says then. And what
//! keeps the device awake, for light sleep too.

use core::{
    convert::Infallible,
    ptr::null_mut,
    sync::atomic::{AtomicPtr, AtomicU32, Ordering::Relaxed},
};

use auris_boot::Slot;
use auris_chip_esp32::{
    LAYOUT,
    console::Console,
    cpu,
    flash::{RomFlash, running_slot},
    pin::Pin,
    radio, reset,
    sleep::{self as chip, Ways},
    timer,
};
use auris_kernel::{Deadline, Mutex, ThreadCx};
pub use auris_kernel_esp32::awake;
use auris_kernel_esp32::{
    crash,
    flash::{WindowedFlash, is_writing},
};
use auris_runtime_esp32::println;
use auris_sleep::{
    Moment, Rate, Steps,
    kept::{self, HEAD},
    locks::Lock,
};

/// From `auris.toml` and the board file. Pins have one bit each.
#[derive(Debug)]
pub struct Settings {
    /// In microseconds, or 0.
    pub wake_every: u64,
    /// These wake the chip when they are high.
    pub high: u64,
    /// And these when they are low.
    pub low: u64,
    /// Outputs that keep their level.
    pub keep: u64,
    /// Whether it sleeps in the idle time by itself.
    pub light: bool,
}

static NONE: Settings = Settings {
    wake_every: 0,
    high: 0,
    low: 0,
    keep: 0,
    light: false,
};
static SETTINGS: AtomicPtr<Settings> = AtomicPtr::new(null_mut());

/// The board module calls this before the program gets the board.
pub fn set_up(settings: &'static Settings) {
    SETTINGS.store(core::ptr::from_ref(settings).cast_mut(), Relaxed);
    #[cfg(feature = "light-sleep")]
    if settings.light {
        crate::light::set_up();
    }
}

pub fn settings() -> &'static Settings {
    // SAFETY: only `set_up` writes it, with one that nobody changes. Nothing else has to be seen first.
    unsafe { SETTINGS.load(Relaxed).as_ref() }.unwrap_or(&NONE)
}

/// In milliseconds, or 0.
static WAKE_IN: AtomicU32 = AtomicU32::new(0);

/// For the next sleep only. At most 30 days.
pub fn wake_in(us: u64) {
    let ms = us.min(auris_sleep::LONGEST_US).div_ceil(1000).max(1);
    WAKE_IN.store(ms as u32, Relaxed);
}

/// Until when an update keeps the device awake, in seconds since the start.
static UPDATE_UNTIL: AtomicU32 = AtomicU32::new(0);
/// A lost connection comes back within this time, or the rest of the update has to wait anyway.
#[cfg(feature = "update")]
const AFTER_UPDATE_SECONDS: u32 = 30;

/// The same for the cable, since when something came over it.
static CABLE_UNTIL: AtomicU32 = AtomicU32::new(0);
/// Somebody who types, or `auris`, goes on within this time. What comes while the chip sleeps gets lost.
const AFTER_CABLE_SECONDS: u32 = 30;

/// Something came over the cable.
#[cfg(any(feature = "shell", feature = "update", feature = "clock"))]
pub(crate) fn note_cable() {
    CABLE_UNTIL.store(seconds() + AFTER_CABLE_SECONDS, Relaxed);
}

/// Whether a lock holds the device awake.
#[cfg(feature = "light-sleep")]
pub(crate) fn stays_awake() -> bool {
    let now = seconds();
    now < UPDATE_UNTIL.load(Relaxed)
        || now < CABLE_UNTIL.load(Relaxed)
        || awake::with(|locks| !locks.is_free())
}

/// Says it once if a lock is held for longer than its time. It still holds.
pub(crate) fn warn() {
    while let Some(lock) = awake::with(|locks| locks.too_long(awake::now_ms())) {
        too_long(&lock);
    }
}

/// By itself, because the idle thread has a small stack.
#[inline(never)]
fn too_long(lock: &Lock) {
    let Lock { name, limit, .. } = lock;
    println!(
        "the wake lock {name} is held for more than its {limit} ms, and the device cannot sleep"
    );
}

/// Calls `each` with everything that keeps the device awake, for how long it already does, and for how long it
/// should at most, in milliseconds. Its own locks come first. A time that is not known is 0.
pub fn locks(each: &mut dyn FnMut(&str, u32, u32)) {
    let now = awake::now_ms();
    for place in 0.. {
        // One after the other, because `each` may take its time.
        let Some(lock) = awake::with(|locks| locks.iter().nth(place)) else {
            break;
        };
        each(lock.name, lock.held(now), lock.limit);
    }
    for _ in 0..awake::with(|locks| locks.nameless()) {
        each(NAMELESS, 0, 0);
    }
    for (name, until, after) in [
        ("update", &UPDATE_UNTIL, 30_000),
        ("cable", &CABLE_UNTIL, AFTER_CABLE_SECONDS * 1000),
    ] {
        let left = until.load(Relaxed).saturating_sub(seconds()) * 1000;
        if left != 0 {
            each(name, after.max(left) - left, after);
        }
    }
    if radio::is_on() {
        each("radio", 0, 0);
    }
}

/// One of more locks than have a place for their name.
const NAMELESS: &str = "a lock without a name";

fn seconds() -> u32 {
    (timer::now() / 1_000_000) as u32
}

/// An update asked for something, or waits for its restart.
#[cfg(feature = "update")]
pub(crate) fn note_update() {
    UPDATE_UNTIL.store(seconds() + AFTER_UPDATE_SECONDS, Relaxed);
}

/// Why the device does not sleep now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NoWakeUp,
    Trial,
    Update,
    Flash,
    /// One bit for each pin.
    Held(u64),
    Radio,
    Emulator,
    /// A wake lock, or something on the cable.
    Lock(&'static str),
}

/// What the next start has to know. The crash records are before it, and what the program keeps after it.
#[unsafe(link_section = ".rtc_slow.sleep")]
static STATE: [[AtomicU32; HEAD + Steps::LEN.div_ceil(4)]; 2] =
    [const { [const { AtomicU32::new(0) }; HEAD + Steps::LEN.div_ceil(4)] }; 2];

/// What the last start left, if the slow clock has gone on since then.
fn last_steps() -> Option<Steps> {
    if reset::slow_clock_restarted() {
        return None;
    }
    let mut bytes = [0; Steps::LEN];
    // Without this, the compiler could count on the zeros above.
    let state = core::hint::black_box(&STATE);
    kept::read([&state[0], &state[1]], &crash::build(), &mut bytes)
        .then(|| Steps::from_bytes(&bytes))
}

fn keep_steps(steps: &Steps) {
    kept::write([&STATE[0], &STATE[1]], &crash::build(), &steps.to_bytes());
}

/// How many steps of `wake_every` passed before the last sleep, because the device was still awake.
pub fn missed() -> u32 {
    last_steps().map_or(0, |steps| steps.missed)
}

/// Whether the time woke the device, and a bit for each pin that did. `None` if this start is no wake-up.
pub fn woken() -> Option<(bool, u64)> {
    chip::woken().map(|_| chip::cause())
}

/// The start of the hash of this program, for data that survives.
pub fn mark() -> kept::Mark {
    crash::build()
}

/// 7 ms on the crystal.
const COUNTED_TICKS: u16 = 1024;

/// Counts the slow clock. `None` if that did not work, also because another thread did it meanwhile.
pub fn count() -> Option<Rate> {
    static COUNTS: AtomicU32 = AtomicU32::new(0);
    let own = COUNTS.fetch_add(1, Relaxed) + 1;
    let cycles = chip::count(COUNTED_TICKS)?;
    let rate = Rate::counted(cycles, chip::CRYSTAL_MHZ, COUNTED_TICKS.into());
    rate.filter(|_| COUNTS.load(Relaxed) == own)
}

/// Sends the chip to deep sleep. With `off`, only the reset pin or power brings it back. It never waits for
/// something that keeps the device awake, because a thread that waits in here could not check in with the
/// supervisor.
pub fn sleep(cx: &ThreadCx, off: bool) -> Result<Infallible, Refusal> {
    // Only one thread can count the slow clock.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _one = ONE_AT_A_TIME.lock(cx, Deadline::NEVER);

    let settings = if off { &NONE } else { settings() };
    let every = Some(settings.wake_every).filter(|&every| every != 0);
    let wake_in = match WAKE_IN.load(Relaxed) {
        ms if ms == 0 || off => None,
        ms => Some(u64::from(ms) * 1000),
    };
    let ways = Ways::new(settings.high, settings.low);
    let ways = ways.expect("`auris build` checks these pins");
    if !off && every.is_none() && wake_in.is_none() && ways == Ways::default() {
        return Err(Refusal::NoWakeUp);
    }
    if reset::emulated() && !cfg!(feature = "pretended-sleep") {
        return Err(Refusal::Emulator);
    }
    if radio::is_on() {
        return Err(Refusal::Radio);
    }
    // The bootloader takes any start before the confirmation for a failed one, and goes back.
    let slot = running_slot().unwrap_or(Slot::A);
    // SAFETY: every other user of flash goes through a `WindowedFlash` too.
    let mut flash = WindowedFlash::new(cx, unsafe { RomFlash::new() });
    if auris_boot::on_trial(&mut flash, &LAYOUT, slot).unwrap_or(true) {
        return Err(Refusal::Trial);
    }

    warn();
    let rate = count().unwrap_or(Rate::nominal(150_000));
    // Not below, because the first use of the clock can take 7 ms.
    #[cfg(feature = "clock")]
    crate::clock::begin();
    let last = last_steps();
    let woke_by_time = woken().is_some_and(|(time, _)| time);
    // What other threads have printed. Little can come after it.
    Console::flush();
    cpu::masked(|| {
        // From here on, no other thread can begin anything.
        if is_writing() {
            return Err(Refusal::Flash);
        }
        if seconds() < UPDATE_UNTIL.load(Relaxed) {
            return Err(Refusal::Update);
        }
        if seconds() < CABLE_UNTIL.load(Relaxed) {
            return Err(Refusal::Lock("cable"));
        }
        if let Some(name) = awake::with(|locks| match locks.is_free() {
            true => None,
            false => Some(locks.iter().next().map_or(NAMELESS, |lock| lock.name)),
        }) {
            return Err(Refusal::Lock(name));
        }
        match held(settings.high, true) | held(settings.low, false) {
            0 => {}
            pins => return Err(Refusal::Held(pins)),
        }
        let now = Moment {
            ticks: chip::ticks(),
            rate,
            awake: timer::now(),
            woke_by_time,
        };
        let mut alarm = None;
        if !off {
            let (wake, steps) = auris_sleep::plan(last, now, every, wake_in);
            alarm = wake;
            keep_steps(&steps);
            #[cfg(feature = "clock")]
            crate::clock::last_save(Some(rate));
        }
        Console::flush();
        // SAFETY: all of this was checked above, and interrupts are masked.
        unsafe {
            chip::enter(chip::Sleep {
                slot,
                alarm,
                ways,
                keep: settings.keep,
            })
        }
    })
}

/// Which of these pins have this level now.
fn held(pins: u64, high: bool) -> u64 {
    let has_it = |number: &u8| {
        pins >> number & 1 != 0 && Pin::new(*number).is_some_and(|pin| pin.read() == high)
    };
    (0..40).filter(has_it).fold(0, |all, pin| all | 1 << pin)
}
