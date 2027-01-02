//! Lets a thread sleep while a [`BitLine`] sends.
//!
//! The handler is in RAM and has the highest level that may use the kernel. So neither a write to flash nor
//! the interrupts of the radio keep it from filling the ring in time.

use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

use auris_chip_esp32::{
    bits::{BitLine, End, SOURCE, Stream, on_interrupt},
    pin::Pin,
};
use auris_device::{
    Error,
    bit_output::{BitFormat, BitOutput},
};
use auris_kernel::{Deadline, Duration, Semaphore, ThreadCx};
use auris_runtime_esp32::interrupt::{self, Level};

use crate::in_interrupt;

static ENDED: Semaphore = Semaphore::with_max(0, 1);

fn handle() {
    // SAFETY: only the runtime calls this, for an interrupt of level 3.
    unsafe {
        in_interrupt(|cx| {
            if on_interrupt() {
                ENDED.release_from_isr(cx);
            }
        })
    }
}

/// The one output for bits that a program can have.
#[derive(Debug)]
pub struct BitPin(BitLine);

impl BitPin {
    /// The pin is low from now on.
    ///
    /// # Panics
    /// If the pin is only an input.
    #[unsafe(link_section = ".text.bits")]
    pub fn new(pin: Pin) -> Self {
        static CONNECTED: AtomicBool = AtomicBool::new(false);
        if !CONNECTED.swap(true, Relaxed) {
            interrupt::connect(SOURCE, Level::Three, handle);
        }
        Self(BitLine::new(pin))
    }

    pub const fn in_thread<'a>(&'a mut self, cx: &'a ThreadCx) -> ThreadBits<'a> {
        ThreadBits { pin: self, cx }
    }
}

/// A [`BitPin`] for a driver in a thread, which sleeps while the hardware sends.
pub struct ThreadBits<'a> {
    pin: &'a mut BitPin,
    cx: &'a ThreadCx,
}

impl BitOutput for ThreadBits<'_> {
    async fn send_bits(&mut self, bytes: &[u8], format: &BitFormat) -> Result<(), Error> {
        self.send(bytes, format)
    }
}

impl ThreadBits<'_> {
    #[unsafe(link_section = ".text.bits_send")]
    fn send(&mut self, bytes: &[u8], format: &BitFormat) -> Result<(), Error> {
        // The handler reads the bytes, also while flash cannot be read.
        let in_ram = (0x3FFA_E000..0x4000_0000).contains(&bytes.as_ptr().addr());
        let stream = Stream::new(bytes.len(), format);
        let (Some(stream), true) = (stream, in_ram || bytes.is_empty()) else {
            return Err(Error::Unsupported);
        };
        // The clock of the I2S stops in sleep.
        #[cfg(feature = "sleep")]
        let _awake = crate::awake::Awake::for_system("bits", 1_000);
        // Left from a frame that ended after its deadline.
        let _ = ENDED.try_acquire();
        // SAFETY: the bytes are in RAM and stay borrowed until this function returns, and it drops what it
        // gets. `new` has connected the handler.
        let sending = unsafe { self.pin.0.start(stream, bytes.as_ptr()) }.ok_or(Error::Bus)?;
        // Far more than it can take, so only broken hardware gets there.
        let limit = self.cx.now() + Duration::from_micros(2 * u64::from(stream.micros()) + 10_000);
        let _ = ENDED.acquire(self.cx, Deadline::at(limit));
        if sending.end() == End::Sent {
            return Ok(());
        }
        drop(sending);
        // Otherwise the part would take the next bytes for the rest of these.
        self.cx.sleep(Duration::from_micros(format.rest_us.into()));
        Err(Error::Timeout)
    }
}
