//! Deep sleep for programs: what has to be true before, when the chip wakes, and what it says then. And what
//! keeps the device awake, for light sleep too.

use core::{
    convert::Infallible,
    ptr::null_mut,
    sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering::Relaxed},
};

use auris_boot::Slot;
#[cfg(feature = "light-sleep")]
use auris_chip_esp32::pwm;
use auris_chip_esp32::{
    LAYOUT,
    console::Console,
    cpu,
    flash::{RomFlash, running_slot},
    pin::Pin,
    radio, reset,
    sleep::{self as chip, Ways},
    timer, uart,
};
use auris_kernel::{Deadline, Mutex, ThreadCx};
pub use auris_kernel_esp32::awake;
use auris_kernel_esp32::{
    crash,
    flash::{WindowedFlash, is_writing},
};
use auris_runtime_esp32::println;
#[cfg(not(feature = "schedule"))]
use auris_sleep::unused::ByClock;
use auris_sleep::{
    Moment, Rate, Steps,
    kept::{self, HEAD},
    locks::Lock,
    unused::{self, Nothing},
};

use crate::itself;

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
    /// All buttons, by the level that a pressed one has. They end a long light sleep.
    pub buttons_high: u64,
    pub buttons_low: u64,
    /// Whether it sleeps in the idle time by itself.
    pub light: bool,
    /// How it sleeps while it should be off.
    pub light_when_off: bool,
    /// How long after the last use it sleeps, in milliseconds, or 0.
    pub after: u32,
    /// Whether a wake-up by time keeps it awake for that long too.
    pub timed_wake_is_use: bool,
}

static NONE: Settings = Settings {
    wake_every: 0,
    high: 0,
    low: 0,
    keep: 0,
    buttons_high: 0,
    buttons_low: 0,
    light: false,
    light_when_off: false,
    after: 0,
    timed_wake_is_use: true,
};
static SETTINGS: AtomicPtr<Settings> = AtomicPtr::new(null_mut());

/// The board module calls this before the program gets the board.
pub fn set_up(settings: &'static Settings) {
    // Before the first light sleep, which writes over it.
    let woken = woken_from_deep();
    SETTINGS.store(core::ptr::from_ref(settings).cast_mut(), Relaxed);
    itself::set_up(settings.after);
    // The time alone. Otherwise the start is use, as it is without this.
    if woken == Some((true, 0)) {
        itself::used(by_time(Woken::Time));
    }
    #[cfg(feature = "light-sleep")]
    if settings.light {
        crate::light::set_up();
    }
}

/// What a wake-up that no button and no cable made counts as. If it is not clear what it was, it is use.
fn by_time(woken: Woken) -> itself::By {
    match woken {
        Woken::Time | Woken::OnTime if !settings().timed_wake_is_use => itself::By::TimedWake,
        _ => itself::By::Start,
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
#[cfg(any(
    all(feature = "shell", not(feature = "shell-off")),
    feature = "update",
    feature = "clock"
))]
pub(crate) fn note_cable() {
    CABLE_UNTIL.store(seconds() + AFTER_CABLE_SECONDS, Relaxed);
    itself::used(itself::By::Cable);
}

/// Hold it while the shell runs a command. That can take longer than the time after an input, and a command that
/// never ends gets a warning, as every lock.
#[cfg(all(feature = "shell", not(feature = "shell-off")))]
pub(crate) fn command() -> awake::Awake {
    awake::Awake::for_system("command", AFTER_CABLE_SECONDS * 1000)
}

/// Whether a lock holds the device awake.
#[cfg(feature = "light-sleep")]
pub(crate) fn stays_awake() -> bool {
    let now = seconds();
    now < UPDATE_UNTIL.load(Relaxed)
        || now < CABLE_UNTIL.load(Relaxed)
        || awake::with(|locks| !locks.is_free())
        || drivers(true) != [None; 2]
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
        let limit = if lock.limit == awake::NO_LIMIT {
            0
        } else {
            lock.limit
        };
        each(lock.name, lock.held(now), limit);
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
            each(name, after - left, after);
        }
    }
    for name in drivers(settings().light).into_iter().flatten() {
        each(name, 0, 0);
    }
    // Sleep would miss them.
    #[cfg(feature = "light-sleep")]
    if settings().light && auris_chip_esp32::pin::any_edges() {
        each("edges", 0, 0);
    }
    if radio::is_on() {
        each("radio", 0, 0);
    }
}

/// The drivers that work at this moment without a lock: UART, and for light sleep PWM. Deep sleep switches PWM off,
/// and ends each driver with the program. Light sleep must not, because the program goes on.
fn drivers(light: bool) -> [Option<&'static str>; 2] {
    #[cfg(feature = "light-sleep")]
    let stop = || [uart::any_receives(), pwm::any_on()];
    #[cfg(not(feature = "light-sleep"))]
    let stop = || [false; 2];
    // A thread could end a port meanwhile.
    cpu::masked(|| {
        let [receives, has_pwm] = if light { stop() } else { [false; 2] };
        [
            (receives || uart::any_sends()).then_some("uart"),
            has_pwm.then_some("pwm"),
        ]
    })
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
    itself::used(itself::By::Cable);
}

/// Why the device does not sleep now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NoWakeUp,
    /// Only a time of day would wake it, and it does not know the time.
    NoTime,
    Trial,
    Update,
    Flash,
    /// One bit for each pin.
    Held(u64),
    Radio,
    Emulator,
    /// A wake lock, or something on the cable.
    Lock(&'static str),
    /// Another thread or an interrupt wants to run. Only for light sleep.
    Busy,
    /// The chip did not fall asleep once.
    Broken,
}

/// The kinds of sleep that somebody asks for. The short ones of the idle time are not among them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// Until a time or a button wakes the device. Then the program starts anew.
    Deep,
    /// Only the reset pin or power brings it back.
    Off,
    /// Through the waits of all threads. Then the program goes on.
    Light,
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
    kept::read([&state[0], &state[1]], &crash::running_build(), &mut bytes)
        .then(|| Steps::from_bytes(&bytes))
}

fn keep_steps(steps: &Steps) {
    kept::write(
        [&STATE[0], &STATE[1]],
        &crash::running_build(),
        &steps.to_bytes(),
    );
}

/// How many steps of `wake_every` passed before the last sleep, because the device was still awake, and how many
/// times of `wake_at` ran together with another one.
///
/// A step also counts if the program restarted in it, before the device slept again.
pub fn missed() -> u32 {
    let steps = last_steps().map_or(0, |steps| steps.missed);
    #[cfg(feature = "schedule")]
    let steps = steps.saturating_add(crate::schedule::missed());
    steps
}

/// Whether the time ended the last deep sleep, and a bit for each pin that did. `None` if this start is no wake-up.
///
/// Each light sleep writes a new cause into the same register, so only the first call reads it.
pub(crate) fn woken_from_deep() -> Option<(bool, u64)> {
    /// The two halves of the pins, and whether it was the time.
    static CAUSE: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
    static IS_READ: AtomicBool = AtomicBool::new(false);
    chip::woken()?;
    cpu::masked(|| {
        if !IS_READ.swap(true, Relaxed) {
            let (by_time, pins) = chip::cause();
            let words = [pins as u32, (pins >> 32) as u32, by_time.into()];
            for (place, word) in CAUSE.iter().zip(words) {
                place.store(word, Relaxed);
            }
        }
    });
    let [low, high, by_time] = CAUSE.each_ref().map(|word| word.load(Relaxed));
    Some((by_time != 0, u64::from(high) << 32 | u64::from(low)))
}

/// What ended the last sleep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Woken {
    Time,
    /// `on_at`.
    OnTime,
    /// A bit for each of them.
    Pins(u64),
    /// Only from light sleep.
    Cable,
    /// A button or the cable, also only from light sleep. The signal was over before the chip could look.
    Unknown,
}

/// `None` if this start is no wake-up, and there was no long light sleep since then.
pub fn woken() -> Option<Woken> {
    #[cfg(feature = "light-sleep")]
    let last = light_woken();
    #[cfg(not(feature = "light-sleep"))]
    let last = None;
    last.or_else(|| woken_from_deep().map(|(_, pins)| by(pins)))
}

/// Buttons come before the time.
fn by(pins: u64) -> Woken {
    #[cfg(feature = "schedule")]
    if pins == 0 && crate::schedule::came_on() {
        return Woken::OnTime;
    }
    match pins {
        0 => Woken::Time,
        pins => Woken::Pins(pins),
    }
}

/// The start of the hash of this program, for data that survives.
pub fn mark() -> kept::Mark {
    crash::running_build()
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

/// What a program wants to do right before each sleep.
static BEFORE: AtomicPtr<()> = AtomicPtr::new(null_mut());
/// It may take this long, in milliseconds.
const BEFORE_LIMIT: u32 = 1000;

pub fn before(work: fn(&ThreadCx)) {
    BEFORE.store(work as *mut (), Relaxed);
}

/// Sends the chip to sleep. It never waits for something that keeps the device awake, because a thread that waits
/// in here could not check in with the supervisor. Only light sleep comes back without an error.
pub fn sleep(cx: &ThreadCx, how: How) -> Result<(), Refusal> {
    // Before a lock refuses it. In deep sleep, nothing else looks for one that somebody has forgotten.
    warn();
    let work = BEFORE.load(Relaxed);
    if !work.is_null() {
        // Not for nothing. While it runs, somebody can still press a button, so it is all looked at again.
        may_sleep(how)?;
        on_trial(cx)?;
        let awake = awake::Awake::for_system("before", BEFORE_LIMIT);
        // SAFETY: only `before` writes it, with a function of this type.
        unsafe { core::mem::transmute::<*mut (), fn(&ThreadCx)>(work)(cx) };
        warn();
        drop(awake);
    }
    fall_asleep(cx, how)
}

/// Every thread that sleeps comes back only if it did not.
pub fn deep(cx: &ThreadCx, off: bool) -> Result<Infallible, Refusal> {
    sleep(cx, if off { How::Off } else { How::Deep })?;
    // A new start took the place of this one.
    loop {
        core::hint::spin_loop();
    }
}

/// How long it sleeps without the time of day. Zero is no time.
fn relative() -> (Option<u64>, Option<u64>) {
    let every = Some(settings().wake_every).filter(|&every| every != 0);
    let wake_in = match WAKE_IN.load(Relaxed) {
        0 => None,
        ms => Some(u64::from(ms) * 1000),
    };
    (every, wake_in)
}

/// Whether something could wake it.
fn wakes(how: How) -> Result<(), Refusal> {
    let Settings {
        high,
        low,
        buttons_high,
        buttons_low,
        ..
    } = *settings();
    let has_pins = match how {
        How::Off => return Ok(()),
        How::Deep => high | low != 0,
        How::Light => buttons_high | buttons_low != 0 || cable_is_read(),
    };
    let has_wait = relative() != (None, None);
    #[cfg(feature = "schedule")]
    let by_clock = crate::schedule::wakes();
    #[cfg(not(feature = "schedule"))]
    let by_clock = ByClock::Never;
    unused::can_wake(has_pins || has_wait, by_clock).map_err(|nothing| match nothing {
        Nothing::Ever => Refusal::NoWakeUp,
        Nothing::WithoutTime => Refusal::NoTime,
    })
}

fn cable_is_read() -> bool {
    #[cfg(all(
        feature = "light-sleep",
        any(
            all(feature = "shell", not(feature = "shell-off")),
            feature = "update",
            feature = "clock"
        )
    ))]
    return crate::cable::is_read();
    #[cfg(not(all(
        feature = "light-sleep",
        any(
            all(feature = "shell", not(feature = "shell-off")),
            feature = "update",
            feature = "clock"
        )
    )))]
    false
}

/// Everything that can be told without the flash. Other threads can change it at any time, unless the interrupts
/// are masked.
fn may_sleep(how: How) -> Result<(), Refusal> {
    wakes(how)?;
    if reset::emulated() && !cfg!(feature = "pretended-sleep") {
        return Err(Refusal::Emulator);
    }
    if radio::is_on() {
        return Err(Refusal::Radio);
    }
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
    if let Some(name) = drivers(how == How::Light).into_iter().flatten().next() {
        return Err(Refusal::Lock(name));
    }
    let settings = settings();
    let (high, low) = match how {
        How::Off => (0, 0),
        How::Deep => (settings.high, settings.low),
        How::Light => (settings.buttons_high, settings.buttons_low),
    };
    match held(high, true) | held(low, false) {
        0 => Ok(()),
        pins => Err(Refusal::Held(pins)),
    }
}

/// The bootloader takes any start before the confirmation for a failed one, and goes back. Light sleep needs no new
/// start, but a long one leaves the self-test no time.
fn on_trial(cx: &ThreadCx) -> Result<Slot, Refusal> {
    let slot = running_slot().unwrap_or(Slot::A);
    // SAFETY: every other user of flash goes through a `WindowedFlash` too.
    let mut flash = WindowedFlash::new(cx, unsafe { RomFlash::new() });
    match auris_boot::on_trial(&mut flash, &LAYOUT, slot).unwrap_or(true) {
        true => Err(Refusal::Trial),
        false => Ok(slot),
    }
}

fn fall_asleep(cx: &ThreadCx, how: How) -> Result<(), Refusal> {
    // Only one thread can count the slow clock.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _one = ONE_AT_A_TIME.lock(cx, Deadline::NEVER);

    let settings = if how == How::Off { &NONE } else { settings() };
    let ways = Ways::new(settings.high, settings.low);
    let ways = ways.expect("`auris build` checks these pins");
    may_sleep(how)?;
    let slot = on_trial(cx)?;
    #[cfg(feature = "light-sleep")]
    if how == How::Light && crate::light::is_broken() {
        return Err(Refusal::Broken);
    }

    let rate = count().unwrap_or(Rate::nominal(150_000));
    // Not below, because the first use of the clock can take 7 ms.
    #[cfg(feature = "clock")]
    crate::clock::begin();
    let last = last_steps();
    #[cfg(feature = "light-sleep")]
    let after_light = light_woken().map(|woken| matches!(woken, Woken::Time | Woken::OnTime));
    #[cfg(not(feature = "light-sleep"))]
    let after_light: Option<bool> = None;
    let woke_by_time = after_light.unwrap_or_else(|| woken_from_deep().is_some_and(|w| w.0));
    // What other threads have printed. Little can come after it.
    Console::flush();
    cpu::masked(|| {
        // From here on, no other thread can begin anything.
        may_sleep(how)?;
        // What the log still holds would be gone with the memory. Nothing comes back from here.
        #[cfg(feature = "log")]
        if how != How::Light {
            crate::log::send_the_rest();
        }
        #[cfg(feature = "light-sleep")]
        if how == How::Light
            && (!auris_kernel::is_alone()
                || cpu::interrupt_waits()
                || !Console::is_done()
                || auris_chip_esp32::pin::any_edges())
        {
            return Err(Refusal::Busy);
        }
        let now = Moment {
            ticks: chip::ticks(),
            rate,
            awake: timer::now(),
            woke_by_time,
        };
        let mut alarm = None;
        if how != How::Off {
            let (every, wake_in) = relative();
            #[cfg(feature = "schedule")]
            let by_clock = |wait| {
                let goes_off = how == How::Light && !settings.light_when_off;
                crate::schedule::plan(wait, goes_off)
            };
            #[cfg(not(feature = "schedule"))]
            let by_clock = |wait| wait;
            let (wake, steps) = auris_sleep::plan(last, now, every, wake_in, by_clock);
            alarm = wake;
            keep_steps(&steps);
            #[cfg(feature = "clock")]
            crate::clock::last_save(Some(rate));
        }
        #[cfg(feature = "light-sleep")]
        if how == How::Light {
            // SAFETY: all of this was checked above, and interrupts are masked.
            return unsafe { sleep_light(alarm, rate) };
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
pub(crate) fn held(pins: u64, high: bool) -> u64 {
    let has_it = |number: &u8| {
        pins >> number & 1 != 0 && Pin::new(*number).is_some_and(|pin| pin.read() == high)
    };
    (0..40).filter(has_it).fold(0, |all, pin| all | 1 << pin)
}

/// What ended the last long light sleep: nothing yet, the time, `on_at`, pins, the cable, or one of these two. And
/// those pins.
#[cfg(feature = "light-sleep")]
static LIGHT_WOKEN: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];

#[cfg(feature = "light-sleep")]
fn light_woken() -> Option<Woken> {
    let [kind, low, high] = LIGHT_WOKEN.each_ref().map(|word| word.load(Relaxed));
    match kind {
        0 => None,
        1 => Some(Woken::Time),
        2 => Some(Woken::OnTime),
        3 => Some(Woken::Pins(u64::from(high) << 32 | u64::from(low))),
        4 => Some(Woken::Cable),
        _ => Some(Woken::Unknown),
    }
}

/// The end of [`fall_asleep`] for light sleep, and what comes after it.
///
/// # Safety
/// As for `chip::light`.
#[cfg(feature = "light-sleep")]
unsafe fn sleep_light(alarm: Option<u64>, rate: Rate) -> Result<(), Refusal> {
    use auris_sleep::light::Signal;

    use crate::light::End;

    let settings = settings();
    let alarm = alarm.unwrap_or(chip::ticks() + rate.ticks(auris_sleep::LONGEST_US));
    // SAFETY: promised by the caller.
    let end =
        unsafe { crate::light::long(alarm, rate, settings.buttons_high, settings.buttons_low) };
    WAKE_IN.store(0, Relaxed);
    #[cfg(feature = "schedule")]
    let goes_off = crate::schedule::woke_light(end == End::Time);
    #[cfg(not(feature = "schedule"))]
    let goes_off = false;
    let woken = match end {
        End::Never => return Err(Refusal::Broken),
        End::Time => by(0),
        End::Pins(Signal::Buttons(pins)) => Woken::Pins(pins),
        End::Pins(Signal::Cable) => Woken::Cable,
        End::Pins(Signal::Unknown) => Woken::Unknown,
    };
    let (kind, pins) = match woken {
        Woken::Time => (1, 0),
        Woken::OnTime => (2, 0),
        Woken::Pins(pins) => (3, pins),
        Woken::Cable => (4, 0),
        Woken::Unknown => (5, 0),
    };
    LIGHT_WOKEN[1].store(pins as u32, Relaxed);
    LIGHT_WOKEN[2].store((pins >> 32) as u32, Relaxed);
    LIGHT_WOKEN[0].store(kind, Relaxed);
    match woken {
        // Somebody who types goes on.
        Woken::Cable => {
            CABLE_UNTIL.store(seconds() + AFTER_CABLE_SECONDS, Relaxed);
            itself::used(itself::By::Cable);
        }
        Woken::Pins(pins) => itself::used(itself::By::Pin(pins.trailing_zeros() as u8)),
        // It sleeps on at once, in another way.
        _ if goes_off => {}
        _ => itself::used(by_time(woken)),
    }
    Ok(())
}
