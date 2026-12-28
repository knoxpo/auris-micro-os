//! The steps of a transaction. The registers are behind a trait, so this is tested on the host, with a
//! simulated controller and devices.

use core::convert::Infallible;

use embedded_hal::{digital::OutputPin, spi::Operation};

use super::{BUFFER, Error, Settings, Wait};

/// Offsets from the base of a controller.
pub mod at {
    pub const COMMAND: usize = 0x00;
    pub const DELAYS: usize = 0x14;
    pub const CLOCK: usize = 0x18;
    pub const USER: usize = 0x1C;
    /// How many bits go out and come in, less one.
    pub const BITS_OUT: usize = 0x28;
    pub const BITS_IN: usize = 0x2C;
    pub const PIN: usize = 0x34;
    /// Holds the interrupt, also for a main device.
    pub const SLAVE: usize = 0x38;
    pub const BUFFER: usize = 0x80;
}

/// In `COMMAND`.
pub const START: u32 = 1 << 18;
/// In `USER`: both directions at once. The manual asks for the first two (section 20.3.1) and leaves
/// open whether the bit for reading is needed too. Espressif's own driver sets it whenever it reads.
pub const BOTH_WAYS: u32 = 1 << 0 | 1 << 27 | 1 << 28;
/// In `USER`: new data comes with the rising clock.
pub const CHANGE_ON_RISE: u32 = 1 << 7;
/// In `PIN`: the clock is high between two transfers.
pub const IDLE_HIGH: u32 = 1 << 29;
/// In `PIN`: the controller's own three chip selects are off.
pub const NO_SELECTS: u32 = 7;
/// In `SLAVE`: a transfer has ended. Software clears it.
pub const DONE: u32 = 1 << 4;
/// In `SLAVE`: `DONE` interrupts.
pub const INTERRUPT: u32 = 1 << 9;

/// A piece that takes longer than this many microseconds lets other threads run. Two switches and an
/// interrupt take about 10.
pub const SPIN_US: u32 = 20;
/// A transfer may take twice its time and this many microseconds more.
pub const SPARE_US: u32 = 1000;
/// What the device gets while the program only reads. Memory cards need it to be high.
pub const FILLER: u8 = 0xFF;

/// The registers of one controller.
pub trait Hardware {
    /// Microseconds.
    fn now(&self) -> u64;
    fn read(&self, offset: usize) -> u32;
    fn write(&mut self, offset: usize, value: u32);
    /// Leaves all registers as after power-on.
    fn restart(&mut self);
}

/// What `SLAVE` becomes in the interrupt handler: silent, but it still says whether the transfer has
/// ended.
pub const fn silent(slave: u32) -> u32 {
    slave & DONE
}

pub struct Master<H> {
    pub hardware: H,
    /// Of the last device. `None` after a reset.
    settings: Option<Settings>,
}

impl<H: Hardware> Master<H> {
    /// The controller has to be as after power-on.
    pub const fn new(hardware: H) -> Self {
        Self {
            hardware,
            settings: None,
        }
    }

    /// `select` is low from the first operation to the end of the last one, also if one fails.
    // The kernel's script puts code with its waits in RAM otherwise, which this does not need.
    #[cfg_attr(target_arch = "xtensa", unsafe(link_section = ".text.spi"))]
    pub fn transaction(
        &mut self,
        settings: Settings,
        operations: &mut [Operation<'_, u8>],
        select: &mut impl OutputPin<Error = Infallible>,
        wait: &mut impl Wait,
    ) -> Result<(), Error> {
        let result = self.prepare(settings, wait).and_then(|()| {
            let Ok(()) = select.set_low();
            self.spin(settings.time_us(1).div_ceil(2));
            let result = operations
                .iter_mut()
                .try_for_each(|operation| self.run(settings, operation, wait));
            if result.is_ok() {
                self.spin(settings.time_us(1).div_ceil(2));
            }
            let Ok(()) = select.set_high();
            result
        });
        if result.is_err() {
            // Only now, when no device listens to what the lines do.
            self.hardware.restart();
            self.settings = None;
        }
        result
    }

    /// Changes over to another device.
    fn prepare(&mut self, settings: Settings, wait: &mut impl Wait) -> Result<(), Error> {
        if self.settings == Some(settings) {
            return Ok(());
        }
        let idled_high = self.settings.is_some_and(Settings::idles_high);
        self.settings = Some(settings);
        let (edge, delay) = match settings.changes_on_rise() {
            true => (CHANGE_ON_RISE, 1),
            false => (0, 2),
        };
        let idle = if settings.idles_high() { IDLE_HIGH } else { 0 };
        self.hardware.write(at::CLOCK, settings.clock);
        self.hardware.write(at::USER, BOTH_WAYS | edge);
        // Table 20.4-1: the input is always half a clock late.
        self.hardware.write(at::DELAYS, delay << 16);
        self.hardware.write(at::PIN, idle | NO_SELECTS);
        if settings.idles_high() == idled_high {
            return Ok(());
        }
        // The manual does not say when the clock line takes its new level. If that is only at the next
        // transfer, the device would see one edge too many. So one byte goes out that nobody hears.
        self.fill(&[], 1);
        self.go(settings, 1, wait)
    }

    fn run(
        &mut self,
        settings: Settings,
        operation: &mut Operation<'_, u8>,
        wait: &mut impl Wait,
    ) -> Result<(), Error> {
        match operation {
            Operation::Read(input) => self.transfer(settings, input, &[], wait),
            Operation::Write(output) => self.transfer(settings, &mut [], output, wait),
            Operation::Transfer(input, output) => self.transfer(settings, input, output, wait),
            Operation::TransferInPlace(bytes) => bytes.chunks_mut(BUFFER).try_for_each(|piece| {
                self.fill(piece, piece.len());
                self.go(settings, piece.len(), wait)?;
                self.take(piece);
                Ok(())
            }),
            Operation::DelayNs(ns) => {
                match ns.div_ceil(1000) {
                    us @ 0..=SPIN_US => self.spin(us),
                    us => wait.pause(us),
                }
                Ok(())
            }
        }
    }

    /// The longer one decides how much goes over the bus.
    #[cfg_attr(target_arch = "xtensa", unsafe(link_section = ".text.spi"))]
    fn transfer(
        &mut self,
        settings: Settings,
        input: &mut [u8],
        output: &[u8],
        wait: &mut impl Wait,
    ) -> Result<(), Error> {
        let count = input.len().max(output.len());
        let mut input = input.chunks_mut(BUFFER);
        let mut output = output.chunks(BUFFER);
        for from in (0..count).step_by(BUFFER) {
            let count = (count - from).min(BUFFER);
            self.fill(output.next().unwrap_or(&[]), count);
            self.go(settings, count, wait)?;
            self.take(input.next().unwrap_or(&mut []));
        }
        Ok(())
    }

    /// Puts what goes out into the buffer, with the filler behind it up to `count` bytes. The lowest
    /// byte of a word goes first (section 20.3.4).
    fn fill(&mut self, bytes: &[u8], count: usize) {
        let mut bytes = bytes.chunks(4);
        for word in 0..count.div_ceil(4) {
            let value = match bytes.next() {
                // A copy whose length is not known is a call, and takes longer than the register.
                Some(&[a, b, c, d]) => [a, b, c, d],
                Some(bytes) => {
                    let mut value = [FILLER; 4];
                    value[..bytes.len()].copy_from_slice(bytes);
                    value
                }
                None => [FILLER; 4],
            };
            let value = u32::from_le_bytes(value);
            self.hardware.write(at::BUFFER + 4 * word, value);
        }
    }

    /// Takes what came in, from the start of the buffer.
    fn take(&mut self, bytes: &mut [u8]) {
        for (word, bytes) in bytes.chunks_mut(4).enumerate() {
            let value = self.hardware.read(at::BUFFER + 4 * word).to_le_bytes();
            match bytes {
                // As in `fill`.
                [a, b, c, d] => [*a, *b, *c, *d] = value,
                _ => bytes.copy_from_slice(&value[..bytes.len()]),
            }
        }
    }

    /// Sends this many bytes from the buffer, puts those that come in at their place, and waits for
    /// the end.
    #[cfg_attr(target_arch = "xtensa", unsafe(link_section = ".text.spi"))]
    fn go(&mut self, settings: Settings, count: usize, wait: &mut impl Wait) -> Result<(), Error> {
        let bits = 8 * count as u32;
        let us = settings.time_us(bits);
        let sleeps = us > SPIN_US;
        self.hardware.write(at::BITS_OUT, bits - 1);
        self.hardware.write(at::BITS_IN, bits - 1);
        // Also forgets the end of the last transfer.
        self.hardware
            .write(at::SLAVE, if sleeps { INTERRUPT } else { 0 });
        self.hardware.write(at::COMMAND, START);
        let limit = self.hardware.now() + u64::from(2 * us + SPARE_US);
        loop {
            // Before the first look: a piece that is worth sleeping for cannot have ended yet. If this
            // thread was held up, the signal is there already.
            if sleeps {
                wait.wait(limit);
            }
            // First the time: this thread may be held up between the two.
            let now = self.hardware.now();
            if self.hardware.read(at::SLAVE) & DONE != 0 {
                return Ok(());
            }
            if now >= limit {
                return Err(Error::Stuck);
            }
        }
    }

    /// Waits for at least this long without letting others run. Only for a few microseconds.
    fn spin(&self, us: u32) {
        let from = self.hardware.now();
        while self.hardware.now() <= from + u64::from(us) {}
    }
}
