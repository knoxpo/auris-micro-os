//! Log messages over the serial line, beside the text that the program prints. The format is in `auris-log`.

use core::{
    cell::UnsafeCell,
    sync::atomic::{
        AtomicBool, AtomicU8,
        Ordering::{Relaxed, Release},
    },
};

use auris_chip_esp32::{console::Console, cpu, flash::RomFlash, timer};
use auris_kernel::{Duration, ThreadCx};
use auris_kernel_esp32::{crash, flash::WindowedFlash};
use auris_link::{encode, room};
use auris_log::{
    Buffer, Level, MARK, Value, Values,
    message::{MESSAGES, PAYLOAD, STATE, State},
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

struct Shared {
    buffer: Buffer<1024>,
    build: [u8; 8],
}
struct Log(UnsafeCell<Shared>);
// SAFETY: only `with` reaches what is inside.
unsafe impl Sync for Log {}
static LOG: Log = Log(UnsafeCell::new(Shared {
    buffer: Buffer::new(),
    build: [0; 8],
}));
/// Messages up to this level are sent.
static LEVEL: AtomicU8 = AtomicU8::new(Level::Info as u8);
/// Whether a thread sends the messages, and the program has not stopped yet.
static SENDS: AtomicBool = AtomicBool::new(false);

/// Runs `work` with all interrupts masked. The callers are in RAM, because a handler would have to wait for
/// code that comes from flash.
#[inline(always)]
fn with<R>(work: impl FnOnce(&mut Shared) -> R) -> R {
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
    with(|log| log.buffer.put(text, timer::now(), values));
}

/// The length of the oldest message, which is in `out` now, and its number. The length is 0 if there is
/// none that fits. Then the number is that of the next one.
#[inline(never)]
#[unsafe(link_section = ".rwtext.auris.log.take")]
fn take(out: &mut [u8]) -> (usize, u32) {
    with(|log| {
        let number = log.buffer.oldest();
        (log.buffer.take(out), number)
    })
}

/// Sends the messages of the whole program over the cable, for `auris monitor`. It sends nothing while there
/// are none. A second thread that calls it says so and ends.
///
/// If the program panics, or the supervisor stops it, what is still waiting is sent before the report. After
/// any other reset, it is gone.
pub fn over_cable(cx: ThreadCx) -> ! {
    static TAKEN: AtomicBool = AtomicBool::new(false);
    if TAKEN.swap(true, Relaxed) {
        println!("another thread sends the log already, so this one ends");
        cx.exit()
    }
    // Tells `auris build` that somebody sends the messages.
    core::hint::black_box(&MARK);
    // SAFETY: every other user of flash goes through a `WindowedFlash` too.
    let build = crash::own_build(&mut WindowedFlash::new(&cx, unsafe { RomFlash::new() }));
    with(|log| log.build = build);
    SENDS.store(true, Release);

    let mut sender = Sender::new();
    let mut last_state = None;
    loop {
        let old = last_state.is_none_or(|at| cx.now() - at >= STATE_AGAIN);
        let mut again = false;
        let sent = sender.step(build, old, &mut |bytes| send(&cx, bytes), &mut again);
        if again {
            last_state = Some(cx.now());
        }
        if !sent {
            cx.sleep(IDLE);
        }
    }
}

/// What was sent, so that the computer hears of every message that was not.
struct Sender {
    first: bool,
    /// The number after the last message that was sent.
    expected: u32,
}

impl Sender {
    const fn new() -> Self {
        Self {
            first: true,
            expected: 0,
        }
    }

    /// Sends one frame of messages, if there are any. Before that, the state, if it is `old` or if the last
    /// messages were dropped. Then `told` becomes true. Returns whether there were messages.
    fn step(
        &mut self,
        build: [u8; 8],
        old: bool,
        send: &mut dyn FnMut(&[u8]),
        told: &mut bool,
    ) -> bool {
        let mut messages = [0; PAYLOAD];
        let (mut length, next) = take(&mut messages);
        let mut last = next;
        while length > 0 {
            let (more, number) = take(&mut messages[length..]);
            if more == 0 {
                break;
            }
            (length, last) = (length + more, number);
        }
        // Without messages, a gap would show only with the next one.
        let missing = length == 0 && next != self.expected;
        if self.first || missing || old && length > 0 {
            let first = core::mem::take(&mut self.first);
            let state = State { build, next, first };
            send_frame(STATE, &state.to_bytes(), send);
            self.expected = next;
            *told = true;
        }
        if length > 0 {
            send_frame(MESSAGES, &messages[..length], send);
            self.expected = last.wrapping_add(1);
        }
        length > 0
    }
}

#[inline(never)]
fn send_frame(kind: u8, message: &[u8], send: &mut dyn FnMut(&[u8])) {
    let mut buffer = [0; room(PAYLOAD)];
    if let Ok(bytes) = encode(&mut buffer, kind, 0, |to| to.put(message)) {
        send(bytes);
    }
}

/// Nothing that another thread prints gets into the middle of these bytes.
fn send(cx: &ThreadCx, bytes: &[u8]) {
    // Less urgent threads can use the time that the buffer needs to run empty.
    for _ in 0..6 {
        if Console::send_together(bytes) {
            return;
        }
        cx.sleep(PAUSE);
    }
    // One of them prints without a pause, and fills the buffer again each time.
    while !Console::send_together(bytes) {}
}

/// Before the program ends because of a mistake: stops everything, as a panic does, and sends what is still
/// waiting. The caller has to go on to a reset. Does nothing if no thread sends the log.
#[inline(never)]
pub(crate) fn send_the_rest() {
    // Only once, also if this itself is what fails.
    if !SENDS.load(Relaxed) {
        return;
    }
    SENDS.store(false, Relaxed);
    crash::stop_for_restart();
    let build = with(|log| log.build);
    let mut sender = Sender {
        first: false,
        // Unlike every number that comes next. So there is a state in any case.
        expected: u32::MAX,
    };
    let mut wait = |bytes: &[u8]| while !Console::send_together(bytes) {};
    while sender.step(build, true, &mut wait, &mut false) {}
}
