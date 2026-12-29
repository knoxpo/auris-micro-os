//! The serial line as input: one thread reads it, for everything that uses it.

use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

use auris_chip_esp32::{
    interrupt::Source,
    serial::{self, Lost},
};
use auris_kernel::{Duration, Instant, ThreadCx};
use auris_link::{Input, Reader};
use auris_runtime_esp32::{
    interrupt::{Level, connect},
    println,
};

/// While input arrives. The buffer of the serial line lasts for 89 ms.
const BUSY: Duration = Duration::from_millis(3);
const IDLE: Duration = Duration::from_millis(40);
/// Without any input for this long, nobody is sending. A frame that is not whole by then was cut.
const QUIET: Duration = Duration::from_millis(1000);

/// The input of the cable. There is only one, because two readers would take bytes from each other.
/// `N` is the size of the longest frame.
pub struct Cable<const N: usize> {
    reader: Reader<N>,
    last_input: Instant,
}

static TAKEN: AtomicBool = AtomicBool::new(false);

/// Whether a thread reads it.
#[cfg(feature = "light-sleep")]
pub(crate) fn is_read() -> bool {
    TAKEN.load(Relaxed)
}

impl<const N: usize> Cable<N> {
    /// Starts receiving. Only the first thread that asks gets the cable. A second one prints why it does
    /// not, and should end.
    #[inline(never)]
    pub fn take(cx: &ThreadCx) -> Option<Self> {
        if TAKEN.swap(true, Relaxed) {
            println!("another thread reads the cable already, so this one ends");
            return None;
        }
        connect(Source::SERIAL, Level::Two, serial::on_interrupt);
        serial::start();
        Some(Self {
            reader: Reader::new(),
            last_input: cx.now(),
        })
    }

    /// Gives `take` what has arrived, until it returns false or nothing is left.
    pub fn read(&mut self, cx: &ThreadCx, mut take: impl FnMut(Input) -> bool) {
        loop {
            let Some(byte) = serial::read() else {
                if self.is_quiet(cx) {
                    self.reader.quiet();
                }
                return;
            };
            self.last_input = cx.now();
            #[cfg(feature = "sleep")]
            crate::sleep::note_cable();
            // Nobody knows where in what has arrived the missing part was, so none of it is a line.
            let is_whole = serial::take_lost() == Lost::default();
            let cut = if is_whole { None } else { self.reader.lost() };
            for input in [cut, self.reader.take(byte)].into_iter().flatten() {
                if !take(input) {
                    return;
                }
            }
        }
    }

    fn is_quiet(&self, cx: &ThreadCx) -> bool {
        cx.now() - self.last_input > QUIET
    }

    /// Sleeps for as long as the line allows. Less urgent threads get their turn.
    pub fn rest(&self, cx: &ThreadCx) {
        #[cfg(feature = "clock")]
        crate::clock::save_sometimes();
        #[cfg(feature = "light-sleep")]
        if self.is_quiet(cx) && self.wait_in_sleep(cx) {
            return;
        }
        cx.sleep(if self.is_quiet(cx) { IDLE } else { BUSY });
    }
}

/// How long the send buffer needs for a quarter of its bytes.
#[cfg(any(feature = "shell", feature = "clock"))]
const PAUSE: Duration = Duration::from_millis(3);

/// Nothing that another thread prints gets into the middle of these bytes.
#[cfg(any(feature = "shell", feature = "clock"))]
pub fn send(cx: &ThreadCx, bytes: &[u8]) {
    use auris_chip_esp32::console::Console;
    // The buffer needs 11 ms to run empty. Less urgent threads can use that time.
    for _ in 0..6 {
        if Console::send_together(bytes) {
            return;
        }
        cx.sleep(PAUSE);
    }
    // One of them prints without a pause, and fills the buffer again each time.
    while !Console::send_together(bytes) {}
}

#[cfg(feature = "light-sleep")]
impl<const N: usize> Cable<N> {
    /// In light sleep, looking again and again would wake the chip each time. So the first bit on the line
    /// does that. What was sent until the chip is awake gets lost.
    fn wait_in_sleep(&self, cx: &ThreadCx) -> bool {
        use auris_chip_esp32::pin::CABLE;
        use auris_kernel::Deadline;
        // Without a computer, the line can be low all the time.
        if !crate::sleep::settings().light || !CABLE.read() {
            return false;
        }
        // Not for longer, because a byte could have arrived right before this.
        if crate::light::wait_for_level(cx, CABLE, false, Deadline::at(cx.now() + QUIET)).is_ok() {
            crate::sleep::note_cable();
        }
        true
    }
}
