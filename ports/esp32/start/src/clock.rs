//! The time of day for programs: where it is kept, how it goes on through a restart, and the cable as its first
//! source. The rules are in `auris-clock`.
//!
//! Nothing here touches the clock that threads wait with.

use core::{
    cell::UnsafeCell,
    fmt::{self, Write},
    sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
};

use auris_chip_esp32::{cpu, reset, sleep as chip, timer};
use auris_clock::{Answer, Clock, LEN, MARK, MAX_ANSWER, Moment, OPEN, What, requested};
pub use auris_clock::{
    BadZone, Change, Jump, Local, Reading as RawReading, Refused, Source, State, Utc, Weekday, Zone,
};
use auris_kernel::ThreadCx;
use auris_link::Input;
use auris_runtime_esp32::println;
use auris_sleep::{
    Rate,
    kept::{self, HEAD},
};

use crate::cable::{Cable, send};

struct Shared {
    clock: Clock,
    zone: Option<Zone>,
    /// Goes up with each change. A thread that has worked with an older clock begins again.
    changes: u32,
    has_begun: bool,
    /// One moment of this start on both clocks, in microseconds and ticks.
    begin: (u64, u64),
    /// When it was written to the slow memory, in microseconds.
    saved: u64,
}

struct Cell(UnsafeCell<Shared>);
// SAFETY: only `with` uses it, with every interrupt masked, and there is one core.
unsafe impl Sync for Cell {}
static SHARED: Cell = Cell(UnsafeCell::new(Shared {
    clock: Clock::UNKNOWN,
    zone: None,
    changes: 0,
    has_begun: false,
    begin: (0, 0),
    saved: 0,
}));

/// `work` has to be short. All arithmetic is done on a copy, outside.
fn with<R>(work: impl FnOnce(&mut Shared) -> R) -> R {
    // SAFETY: see above. No `work` in here calls this again.
    cpu::masked(|| work(unsafe { &mut *SHARED.0.get() }))
}

/// What the next start has to know, whichever program that is. So the time stays through an update.
#[unsafe(link_section = ".rtc_slow.clock")]
static KEPT: [[AtomicU32; HEAD + LEN / 4]; 2] =
    [const { [const { AtomicU32::new(0) }; HEAD + LEN / 4] }; 2];

fn moment() -> Moment {
    Moment {
        since_start: timer::now(),
        #[cfg(feature = "light-sleep")]
        slept: crate::light::asleep().slept,
        #[cfg(not(feature = "light-sleep"))]
        slept: 0,
    }
}

/// Goes on with what the last start left. The first one that asks for the time does this.
#[inline(never)]
pub(crate) fn begin() {
    if with(|shared| shared.has_begun) {
        return;
    }
    let mut bytes = [0; LEN];
    // Without this, the compiler could count on the zeros above.
    let kept = core::hint::black_box(&KEPT);
    let is_there =
        !reset::slow_clock_restarted() && kept::read([&kept[0], &kept[1]], &MARK, &mut bytes);
    // After deep sleep, the clock part can be colder than before.
    #[cfg(feature = "sleep")]
    let rate = is_there.then(crate::sleep::count).flatten();
    #[cfg(not(feature = "sleep"))]
    let rate = None;
    let (now, ticks) = cpu::masked(|| (moment(), chip::ticks()));
    let clock = match is_there {
        true => Clock::resume(&bytes, now, ticks, rate),
        false => Clock::UNKNOWN,
    };
    with(|shared| {
        // Two threads can get here, and only one of them counts.
        if !shared.has_begun {
            shared.has_begun = true;
            shared.clock = clock;
            shared.begin = (now.since_start, ticks);
        }
    });
}

/// `work` gets a copy, and runs again if another thread changed the clock meanwhile.
fn change<R>(work: impl Fn(&mut Clock, Moment) -> R) -> R {
    begin();
    loop {
        let (mut clock, changes, now) = with(|shared| (shared.clock, shared.changes, moment()));
        let result = work(&mut clock, now);
        let is_mine = with(|shared| {
            let is_mine = shared.changes == changes;
            if is_mine {
                shared.clock = clock;
                shared.changes = changes.wrapping_add(1);
            }
            is_mine
        });
        if is_mine {
            return result;
        }
    }
}

fn look<R>(work: impl FnOnce(&Clock, Moment) -> R) -> R {
    begin();
    let (clock, now) = with(|shared| (shared.clock, moment()));
    work(&clock, now)
}

/// The board module calls this before the program gets the board.
pub fn set_up(zone: Option<Zone>) {
    set_zone(zone);
    begin();
}

pub fn set_zone(zone: Option<Zone>) {
    with(|shared| shared.zone = zone);
}

pub fn zone() -> Option<Zone> {
    with(|shared| shared.zone)
}

pub fn now() -> Option<Utc> {
    save_sometimes();
    look(Clock::now)
}

/// `since_start` is in microseconds.
pub fn at(since_start: u64) -> Option<Utc> {
    look(|clock, now| clock.at(since_start, now))
}

pub fn state() -> Option<State> {
    look(Clock::state)
}

pub fn changed() -> Option<Jump> {
    let jump = change(|clock, _| clock.changed());
    if jump.is_some() {
        // Or the next start would hear of it again.
        save();
    }
    jump
}

/// The only way to set the time.
pub fn offer(reading: RawReading) -> Result<Change, Refused> {
    let before = now();
    let result = change(|clock, now| clock.offer(reading, now));
    if result.is_ok() {
        save();
        #[cfg(feature = "schedule")]
        crate::schedule::follow();
    }
    // It can be night now, and nobody should lose the device in the middle of its use.
    #[cfg(feature = "sleep")]
    if matches!(result, Ok(Change::First | Change::Jumped(_))) {
        crate::itself::used(crate::itself::By::Time);
    }
    say(reading, before, result);
    result
}

/// Writes to the log what somebody should know who wonders about the time. By itself, because a formatted text
/// takes stack.
#[inline(never)]
fn say(reading: RawReading, before: Option<Utc>, result: Result<Change, Refused>) {
    let (utc, by) = (reading.utc, reading.source.name());
    match (result, before) {
        (Ok(Change::First), _) => println!("the time is {utc}, set by {by}"),
        (Ok(Change::Jumped(jump)), _) => {
            println!(
                "the time jumped from {} to {}, set by {by}",
                jump.from, jump.to
            )
        }
        (Err(Refused::Disagrees), Some(ours)) => {
            println!("the time stays {ours}. It was {utc} from {by}, which does not agree")
        }
        (Err(Refused::OutOfRange), _) => println!("{utc} from {by} cannot be the time"),
        _ => {}
    }
}

/// A new start goes on from what was written last, and only by the slow clock. So a crash after a long time
/// awake would make the time worse without this.
const SAVE_EVERY_US: u64 = 600_000_000;

pub(crate) fn save_sometimes() {
    if with(|shared| timer::now() - shared.saved >= SAVE_EVERY_US) {
        save();
    }
}

/// Before a restart or deep sleep. Nothing may come after it, because it takes no turn with [`save`]. A write
/// that this one interrupts does no harm: only one of the two copies is ever half written.
#[cfg(any(
    all(feature = "shell", not(feature = "shell-off")),
    feature = "update",
    feature = "sleep"
))]
pub(crate) fn last_save(rate: Option<Rate>) {
    begin();
    cpu::masked(|| write(rate));
}

fn save() {
    static IS_WRITING: AtomicBool = AtomicBool::new(false);
    static AGAIN: AtomicBool = AtomicBool::new(false);
    AGAIN.store(true, SeqCst);
    // If a less urgent thread is in the middle of it, that one does it once more.
    while AGAIN.load(SeqCst) && !IS_WRITING.swap(true, SeqCst) {
        AGAIN.store(false, SeqCst);
        write(None);
        IS_WRITING.store(false, SeqCst);
    }
}

fn write(rate: Option<Rate>) {
    let (mut clock, now, ticks, (us, first)) = with(|shared| {
        shared.saved = timer::now();
        (shared.clock, moment(), chip::ticks(), shared.begin)
    });
    // Over this start, both clocks have been compared for free.
    let us = now.since_start.saturating_sub(us);
    let compared = || Rate::compared(us, ticks.saturating_sub(first)).filter(|_| us > 1_000_000);
    let rate = rate.or_else(compared).unwrap_or(Rate::nominal(150_000));
    if let Some(bytes) = clock.keep(now, ticks, rate) {
        kept::write([&KEPT[0], &KEPT[1]], &MARK, &bytes);
    }
}

/// What `auris inspect power` says about it.
#[cfg_attr(any(not(feature = "shell"), feature = "shell-off"), expect(dead_code))]
#[inline(never)]
pub(crate) fn show(out: &mut dyn Write) -> fmt::Result {
    let zone = zone();
    look(|clock, now| auris_clock::show(out, clock, zone.as_ref(), now))
}

/// How far off the time of a computer can be, with the way over the cable. Chosen, not measured.
const COMPUTER_WITHIN_MS: u32 = 1_000;

/// The stack that the thread of [`over_cable`] needs.
pub const STACK: usize = 3 * 1024;

/// Takes the time from `auris` on the other end of the cable, for a program without the shell. The shell does
/// the same beside its commands.
///
/// **It is open to whoever has the cable,** and `auris ota sign` refuses the program. The thread takes all serial
/// input. If another thread has it already, this one says so and ends.
pub fn over_cable(cx: ThreadCx) -> ! {
    let Some(mut cable) = Cable::<MAX_ANSWER>::take(&cx) else {
        cx.exit()
    };
    let mut asks = Asks::new();
    loop {
        asks.turn(&cx);
        cable.read(&cx, |input| {
            asks.take(&cx, &input);
            true
        });
        cable.rest(&cx);
    }
}

/// Asks a computer at the other end of the cable for the time, and takes it. Only a program that asks ever gets a
/// frame for the clock.
pub(crate) struct Asks {
    /// How often it asks again soon, because the first question can get lost.
    left: u8,
    /// In microseconds since the start.
    next: u64,
}

impl Asks {
    const SOON: u8 = 2;
    const SOON_US: u64 = 2_000_000;
    const DAY_US: u64 = 86_400_000_000;

    pub(crate) fn new() -> Self {
        // `auris ota sign` looks for it.
        core::hint::black_box(&OPEN);
        Self {
            left: Self::SOON,
            next: 0,
        }
    }

    /// Each time that the thread of the cable has nothing to do. A computer can stay connected for days.
    pub(crate) fn turn(&mut self, cx: &ThreadCx) {
        let now = cx.now().as_micros();
        if now < self.next {
            return;
        }
        let wait = match self.left {
            0 => Self::DAY_US,
            _ => Self::SOON_US,
        };
        self.left = self.left.checked_sub(1).unwrap_or(Self::SOON);
        self.next = now + wait;
        answer(cx, What::Wants, None, 0);
    }

    pub(crate) fn take(&mut self, cx: &ThreadCx, input: &Input) {
        let Input::Frame(frame) = input else { return };
        // Somebody has opened the shell of a device that runs already.
        #[cfg(feature = "shell")]
        if matches!(
            auris_shell::Request::read(frame),
            Some(auris_shell::Request::Open { .. })
        ) {
            return answer(cx, What::Wants, None, 0);
        }
        if let Some(utc) = requested(frame) {
            (self.left, self.next) = (0, cx.now().as_micros() + Self::DAY_US);
            take(cx, utc, frame.number);
        }
    }
}

fn take(cx: &ThreadCx, utc: Utc, number: u16) {
    let (what, before) = set(utc, cx.now().as_micros(), COMPUTER_WITHIN_MS);
    answer(cx, what, before, number);
}

/// The command `time` of the shell of a release. It has checked the signature.
///
/// `random` is when the device made the random bytes of the session, and `arrived` when the command came, both in
/// microseconds since the start. Nobody could sign with those bytes before they were made. So the time of the computer
/// was right at some moment between both, whoever may have kept the command on its way.
#[cfg(all(feature = "shell-signed", not(feature = "shell-off")))]
#[inline(never)]
pub(crate) fn signed(
    millis: u64,
    random: u64,
    arrived: u64,
    out: &mut dyn Write,
) -> auris_shell::Result {
    let age = arrived.saturating_sub(random);
    // The slow clock may have counted it, which can be 5 % off.
    let age_ms = (age + age / 20).div_ceil(1000) as u32;
    let within = COMPUTER_WITHIN_MS + age_ms;
    let (what, before) = set(Utc::from_millis(millis), arrived, within);
    if what == What::Refused {
        return Err(auris_clock::REFUSED.into());
    }
    writeln!(out, "{}", told(what, before))?;
    Ok(())
}

/// Takes the time of a computer. Also returns the time before.
#[inline(never)]
fn set(utc: Utc, taken: u64, within_ms: u32) -> (What, Option<Utc>) {
    let before = now();
    let result = offer(RawReading {
        utc,
        taken,
        within_ms,
        source: Source::Computer,
    });
    let what = match result {
        Ok(Change::First) => What::First,
        Ok(Change::Corrected) => What::Corrected,
        Ok(Change::Kept) => What::Kept,
        Ok(Change::Jumped(_)) => What::Jumped,
        Err(_) => What::Refused,
    };
    (what, before)
}

fn told(what: What, before: Option<Utc>) -> Answer {
    Answer {
        what,
        before,
        now: now(),
        within_ms: state().map_or(0, |state| state.within_ms.try_into().unwrap_or(u32::MAX)),
    }
}

#[inline(never)]
fn answer(cx: &ThreadCx, what: What, before: Option<Utc>, number: u16) {
    let answer = told(what, before);
    let mut buffer = [0; MAX_ANSWER];
    if let Ok(bytes) = answer.frame(&mut buffer, number) {
        send(cx, bytes);
    }
}
