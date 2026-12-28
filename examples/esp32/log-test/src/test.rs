use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use auris::{
    Duration, ThreadCx, info,
    log::{self, Level},
    println,
};
use auris_chip_esp32::{
    cpu,
    interrupt::Source,
    reset::{self, Reset},
    second_timer,
};
use auris_runtime_esp32::interrupt::{self, connect};

/// How many messages this start has written that were not below the level.
static WRITTEN: AtomicU32 = AtomicU32::new(0);

macro_rules! note {
    ($level:ident, $($part:tt)*) => {{
        WRITTEN.fetch_add(1, Relaxed);
        log::$level!($($part)*);
    }};
}

#[auris::thread(priority = 2, stack = log::STACK)]
fn logs(cx: ThreadCx) -> ! {
    log::over_cable(cx)
}

/// Asks for the log too, and does not get it.
#[auris::thread(priority = 1, stack = 2048)]
fn second(cx: ThreadCx) -> ! {
    log::over_cable(cx)
}

/// Writes beside `main`, at other times.
#[auris::thread(priority = 7, stack = 2048)]
fn other(cx: ThreadCx) -> ! {
    cx.sleep(Duration::from_millis(1500));
    for n in 0..200u8 {
        note!(info, "other {n}");
        cx.sleep(Duration::from_micros(4_700));
    }
    // More urgent than the thread of the log. So its text would get into a frame that goes out in pieces.
    for n in 0..500u16 {
        wait_for_the_timer(&cx);
        println!("beside {n}");
        cx.sleep(Duration::from_millis(5));
    }
    rest(cx)
}

/// Whether [`interrupted`] runs.
static INTERRUPTED: AtomicBool = AtomicBool::new(false);

fn wait_for_the_timer(cx: &ThreadCx) {
    while !INTERRUPTED.load(Relaxed) {
        cx.sleep(Duration::from_millis(5));
    }
}

/// Writes messages while a timer interrupts them, to see what they take from its stack.
#[auris::thread(priority = 7, stack = 2048)]
fn logger(cx: ThreadCx) -> ! {
    for n in 0..200u8 {
        wait_for_the_timer(&cx);
        note!(info, "logged {n}");
        cx.sleep(Duration::from_millis(20));
    }
    rest(cx)
}

/// Prints lines at the same time, to compare what that takes from its stack.
#[auris::thread(priority = 7, stack = 2048)]
fn printer(cx: ThreadCx) -> ! {
    for n in 0..200u8 {
        wait_for_the_timer(&cx);
        println!("printed {n}");
        cx.sleep(Duration::from_millis(20));
    }
    rest(cx)
}

/// Does nothing, for the same reason.
#[auris::thread(priority = 7, stack = 2048)]
fn silent(cx: ThreadCx) -> ! {
    rest(cx)
}

fn rest(cx: ThreadCx) -> ! {
    loop {
        cx.sleep(Duration::from_millis(1000));
    }
}

const HANDLED: Source = Source::SOFTWARE[1];

fn handler() {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    HANDLED.clear();
    note!(info, "handler {}", COUNT.fetch_add(1, Relaxed));
}

#[auris::main(priority = 5, stack = 4096, threads = [logs, second, other, logger, printer, silent])]
fn main(cx: ThreadCx) -> ! {
    let last = last_panic(&cx);
    if last.is_none() {
        // No other thread has run yet, so nobody has sent anything.
        log::error!("too early for {}", "the thread");
        panic!("{EARLY}");
    }
    if last == Some(LATER) {
        cx.sleep(Duration::from_millis(500));
        damage();
    }
    // Before the thread of the log has run at all.
    note!(info, "first of {} messages", "many");
    note!(error, "an error with {} and {{}}", -7i8);
    note!(
        warn,
        "a warning, {:.2} V, {:#x}, {:x}",
        3.14159f32,
        0xBEEFu16,
        255u64
    );
    note!(
        info,
        "{} {} {} {} {} {}",
        u64::MAX,
        i64::MIN,
        true,
        0u8,
        1.5f32,
        "end"
    );
    let long =
        "a text that is much longer than all the room that one message has on its way to you";
    note!(info, "long: {long}, {}", 5u8);
    log::debug!("nobody sees this, {}", 1u8);
    log::set_level(Level::Debug);
    note!(debug, "now a detail is there");
    log::set_level(Level::Warn);
    log::info!("nobody sees this either");
    log::set_level(Level::Info);
    cx.sleep(Duration::from_millis(500));

    if last == Some(EARLY) {
        // On a board, the cable needs 10 ms for this. So the thread of the log holds a frame that has no room
        // yet when the panic comes. The emulator sends at once.
        println!("{:-<120}", "");
        for n in 0..5u8 {
            note!(warn, "last words {n}");
        }
        cx.sleep(Duration::from_millis(1));
        panic!("{LATER}");
    }

    // More than the buffer holds. The last ones are dropped, and after them nothing is written for a while.
    for n in 0..300u16 {
        note!(info, "burst {n}");
    }
    cx.sleep(Duration::from_millis(500));

    connect(HANDLED, interrupt::Level::Three, handler);
    for n in 0..100u8 {
        HANDLED.raise();
        println!("text {n} of the program, which stays whole");
        note!(info, "main {n}");
        cx.sleep(Duration::from_millis(25));
    }
    cx.sleep(Duration::from_millis(700));

    interrupted(&cx);
    measure(&cx);
    cx.sleep(Duration::from_millis(200));
    println!("log test: wrote {} messages", WRITTEN.load(Relaxed));
    for thread in (0..auris::MAX_THREADS).filter_map(info) {
        if matches!(thread.name, "logs" | "logger" | "printer" | "silent") {
            println!(
                "log test: `{}` used {} of {} bytes of stack",
                thread.name, thread.stack_used, thread.stack_size
            );
        }
    }
    println!("log test: done");
    loop {
        cx.sleep(Duration::from_millis(1000));
        note!(info, "still here");
    }
}

const EARLY: &str = "made before anything ran";
const LATER: &str = "made for this test";
const DAMAGED: &str = "made with a damaged log";

/// Which panic of this test led to this start. The first start comes from the power or the reset button.
/// Then there are three panics, and after them the rest of the test.
fn last_panic(cx: &ThreadCx) -> Option<&'static str> {
    if reset::reason() == Reset::PowerOn {
        return None;
    }
    let record = auris::crash_record(cx, 0)?;
    let message = record.message.as_str();
    [EARLY, LATER, DAMAGED]
        .into_iter()
        .find(|text| message.ends_with(text))
}

/// Overwrites the whole buffer of the log, as a mistake somewhere else could, and panics. The right reason
/// has to arrive all the same. A length that never ends would hold it back until the watchdog resets.
fn damage() -> ! {
    unsafe extern "C" {
        /// In the log of auris-start-esp32. It has at least 1,024 bytes for messages, and some numbers.
        static mut auris_log_buffer: [u8; 1024 + 12];
    }
    cpu::masked(|| {
        // SAFETY: nothing else runs any more. Any bytes are valid there.
        unsafe { (&raw mut auris_log_buffer).write_bytes(0x20, 1) };
        panic!("{DAMAGED}")
    })
}

/// How many messages [`alarm`] still has to write.
static LEFT: AtomicU32 = AtomicU32::new(0);

/// Comes again after a time that is a little different each time.
fn alarm() {
    let left = LEFT.load(Relaxed);
    if left == 0 {
        second_timer::set_alarm(u64::MAX);
        return;
    }
    note!(info, "alarm {}", left);
    LEFT.store(left - 1, Relaxed);
    second_timer::set_alarm(second_timer::now() + 3 + u64::from(left * 7 % 5));
}

/// A timer interrupts this thread in the middle of its messages, at a point that nobody has chosen. Nothing
/// may get mixed up or lost.
fn interrupted(cx: &ThreadCx) {
    second_timer::start();
    connect(Source::SECOND_TIMER, interrupt::Level::Three, alarm);
    INTERRUPTED.store(true, Relaxed);
    for _ in 0..30 {
        LEFT.store(30, Relaxed);
        second_timer::set_alarm(second_timer::now() + 5);
        for n in 0..30u8 {
            note!(info, "below {n}");
        }
        while LEFT.load(Relaxed) > 0 {}
        cx.sleep(Duration::from_millis(200));
    }
    INTERRUPTED.store(false, Relaxed);
}

/// Prints the cycles of 50 messages, and of the same as text.
fn measure(cx: &ThreadCx) {
    let mut times = [[0; 50]; 4];
    for round in 0..50 {
        let [a, b] = core::hint::black_box([round as u32 * 3, 70_000]);
        times[0][round] = cycles(|| note!(info, "the pressure is {} of {} mbar", a, b));
        times[1][round] = cycles(|| note!(info, "a message without a value"));
        let text = "0123456789012345678901234567890123456789012345678901234567890";
        times[2][round] = cycles(|| note!(info, "the longest, {}", text));
        cx.sleep(Duration::from_millis(50));
        times[3][round] = cycles(|| println!("the pressure is {} of {} mbar", a, b));
        cx.sleep(Duration::from_millis(10));
    }
    let names = ["two values", "no value", "the longest", "println"];
    for (name, times) in names.iter().zip(&mut times) {
        times.sort_unstable();
        println!(
            "log test: {name}: {} cycles, typical {}, at most {}, of 240 in a microsecond",
            times[0], times[25], times[49]
        );
    }
}

/// Nothing gets in between, so this is the work alone.
fn cycles(work: impl FnOnce()) -> u32 {
    cpu::masked(|| {
        let start = cpu::cycles();
        work();
        cpu::cycles() - start
    })
}
