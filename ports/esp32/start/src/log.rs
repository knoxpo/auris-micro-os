//! Log messages over the serial line, beside the text that the program prints. The format is in `auris-log`.

use core::{
    cell::UnsafeCell,
    sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed},
};

use auris_chip_esp32::{console::Console, cpu, timer};
use auris_kernel::{Duration, ThreadCx};
use auris_kernel_esp32::crash;
use auris_link::{encode, room};
use auris_log::{
    Buffer, Found, Frame, Level, MARK, TEXTS_ID, Value, Values,
    message::{PAYLOAD, STATE},
    next_frame,
};
use auris_runtime_esp32::println;

/// The stack that the thread of [`over_cable`] needs.
pub const STACK: usize = 2 * 1024;

/// How often to look for messages while there are none.
const IDLE: Duration = Duration::from_millis(20);
/// How long the send buffer needs for a quarter of its bytes.
const PAUSE: Duration = Duration::from_millis(3);
/// So long after the last state, the next messages come with another one. It is for a computer that has only
/// just begun to listen.
const STATE_AGAIN: Duration = Duration::from_millis(1000);

/// The bytes for messages that wait.
const ROOM: usize = 1024;
struct Log(UnsafeCell<Buffer<ROOM>>);
// SAFETY: only `with` reaches what is inside.
unsafe impl Sync for Log {}
// `log-test` damages it on purpose, and finds it by this name.
#[unsafe(export_name = "auris_log_buffer")]
static LOG: Log = Log(UnsafeCell::new(Buffer::new()));
/// Messages up to this level are sent.
static LEVEL: AtomicU8 = AtomicU8::new(Level::Info as u8);
/// In the program only if [`over_cable`] is. `auris build` looks for it, and puts the hash of the texts behind
/// the mark.
#[unsafe(link_section = ".rodata.auris_log_mark")]
static SENDS: [u8; MARK.len() + TEXTS_ID] = {
    let mut bytes = [0; MARK.len() + TEXTS_ID];
    bytes.split_at_mut(MARK.len()).0.copy_from_slice(&MARK);
    bytes
};

/// Runs `work` with all interrupts masked. The callers are in RAM, because a handler would have to wait for
/// code that comes from flash.
#[inline(always)]
fn with<R>(work: impl FnOnce(&mut Buffer<ROOM>) -> R) -> R {
    // SAFETY: nothing interrupts this, the second core is off, and no `work` below calls `with` again.
    cpu::masked(|| work(unsafe { &mut *LOG.0.get() }))
}

/// Chooses the least important messages that are sent. At the start, that is [`Level::Info`]. The others
/// do not count as lost.
pub fn set_level(level: Level) {
    LEVEL.store(level as u8, Relaxed);
}

/// The macros end here. Takes the same time whether anybody sends the messages or not.
#[doc(hidden)]
#[inline(never)]
pub fn __write(level: Level, text: u16, values: &[Value]) {
    if level as u8 <= LEVEL.load(Relaxed) {
        put(text, Values::new(values).as_bytes());
    }
}

#[inline(never)]
#[unsafe(link_section = ".rwtext.auris.log.put")]
fn put(text: u16, values: &[u8]) {
    with(|buffer| buffer.put(text, timer::now(), values));
}

/// See [`Buffer::read`].
#[inline(never)]
#[unsafe(link_section = ".rwtext.auris.log.read")]
fn read(skip: usize, out: &mut [u8]) -> Found {
    with(|buffer| buffer.read(skip, out))
}

/// Puts the bytes of this frame into the send buffer, if they fit, and removes its messages. Both at once, so
/// that a panic finds each message either here or on its way.
#[inline(never)]
#[unsafe(link_section = ".rwtext.auris.log.send")]
fn send_together(bytes: &[u8], frame: &Frame) -> bool {
    with(|buffer| {
        let fits = Console::send_together(bytes);
        if fits {
            buffer.sent(frame);
        }
        fits
    })
}

/// Sends the messages of the whole program over the cable, for `auris monitor`. It sends nothing while there
/// are none. A second thread that calls it says so and ends.
///
/// If the program panics, or the supervisor stops it, what is still waiting is sent before the report, also if
/// this thread has not run yet. After any other reset, it is gone.
pub fn over_cable(cx: ThreadCx) -> ! {
    static TAKEN: AtomicBool = AtomicBool::new(false);
    if TAKEN.swap(true, Relaxed) {
        println!("another thread sends the log already, so this one ends");
        cx.exit()
    }
    // Keeps the mark in the program.
    core::hint::black_box(&SENDS);

    let mut last_state = None;
    loop {
        let old = last_state.is_none_or(|at| cx.now() - at >= STATE_AGAIN);
        match step(old, &mut |bytes, frame| send(&cx, bytes, frame)) {
            Some(frame) if frame.kind == STATE => last_state = Some(cx.now()),
            Some(_) => {}
            None => cx.sleep(IDLE),
        }
    }
}

/// Sends one frame, if there is something to say.
#[inline(never)]
fn step(old: bool, send: &mut dyn FnMut(&[u8], &Frame)) -> Option<Frame> {
    let mut message = [0; PAYLOAD];
    let frame = next_frame(&mut message, crash::running_build(), old, read)?;
    let mut buffer = [0; room(PAYLOAD)];
    if let Ok(bytes) = encode(&mut buffer, frame.kind, 0, |to| {
        to.put(&message[..frame.length])
    }) {
        send(bytes, &frame);
    }
    Some(frame)
}

/// Nothing that another thread prints gets into the middle of these bytes.
fn send(cx: &ThreadCx, bytes: &[u8], frame: &Frame) {
    // Less urgent threads can use the time that the buffer needs to run empty.
    for _ in 0..6 {
        if send_together(bytes, frame) {
            return;
        }
        cx.sleep(PAUSE);
    }
    // One of them prints without a pause, and fills the buffer again each time.
    while !send_together(bytes, frame) {}
}

/// Whether a thread of this program calls [`over_cable`]. The linker leaves the mark out if none does.
fn is_sent() -> bool {
    unsafe extern "C" {
        static _log_mark_start: u8;
        static _log_mark_end: u8;
    }
    // The compiler would take them for two different places.
    let end = core::hint::black_box(&raw const _log_mark_end);
    !core::ptr::eq(core::hint::black_box(&raw const _log_mark_start), end)
}

/// Sends what is still waiting, before the program ends because of a mistake. Everything has stopped, and the
/// record of the crash is kept. Does nothing if no thread sends the log.
#[inline(never)]
pub(crate) fn send_the_rest() {
    // Without a message, there is not even a state to send.
    if !is_sent() || read(0, &mut []).next == 0 {
        return;
    }
    let mut wait = |bytes: &[u8], frame: &Frame| while !send_together(bytes, frame) {};
    // Whatever led to this may have damaged the buffer. So it ends after as much as fits in there, and a
    // little more for the states. The watchdog waits 2 seconds, and the report comes after this.
    let mut left = ROOM + 128;
    let mut old = true;
    while let Some(frame) = step(old, &mut wait) {
        old = false;
        match left.checked_sub(frame.removes().max(1)) {
            Some(less) => left = less,
            None => return,
        }
    }
}
