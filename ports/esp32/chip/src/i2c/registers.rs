//! The registers of the two controllers, and the driver that programs use.

use core::{
    cell::UnsafeCell,
    future::poll_fn,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    task::{Poll, Waker},
};

use embedded_hal::i2c::{ErrorType, Operation};

use super::{
    Bus, Config, ConfigError, Error, Wait,
    timing::{FILTER, Timing},
    transfer::{Hardware, Master, Progress, event},
};
use crate::{
    cpu,
    interrupt::Source,
    pin::{Pin, Pull},
    reg, timer,
};

/// Offsets from the base of a controller.
mod at {
    pub const LOW: usize = 0x00;
    pub const CONTROL: usize = 0x04;
    pub const STATUS: usize = 0x08;
    pub const LIMIT: usize = 0x0C;
    pub const FIFO_CONFIG: usize = 0x18;
    pub const INT_RAW: usize = 0x20;
    pub const INT_CLEAR: usize = 0x24;
    pub const INT_ENABLE: usize = 0x28;
    pub const DATA_HOLD: usize = 0x30;
    pub const DATA_SAMPLE: usize = 0x34;
    pub const HIGH: usize = 0x38;
    pub const START_HOLD: usize = 0x40;
    pub const START_SETUP: usize = 0x44;
    pub const STOP_HOLD: usize = 0x48;
    pub const STOP_SETUP: usize = 0x4C;
    pub const CLOCK_FILTER: usize = 0x50;
    pub const DATA_FILTER: usize = 0x54;
    pub const COMMANDS: usize = 0x58;
    /// The memory of the FIFO, a word for each byte. Only with [`DIRECT`](super::DIRECT).
    pub const MEMORY: usize = 0x100;
}

/// Master, most significant bit first, both outputs in their normal sense, registers clocked.
const MASTER: u32 = 1 << 8 | 1 << 4 | 1 << 1 | 1 << 0;
const START: u32 = 1 << 5;
const FIFO_RESET: u32 = 3 << 12;
/// The memory of the FIFO is read where it is.
const DIRECT: u32 = 1 << 10;
const FILTER_ON: u32 = 1 << 3;
const ALL_INTERRUPTS: u32 = 0x1FFF;

/// Clock and reset of the peripherals. Other drivers share them.
const PERIPHERAL_CLOCKS: usize = 0x3FF0_00C0;
const PERIPHERAL_RESETS: usize = 0x3FF0_00C4;

/// What differs between the two controllers.
struct Facts {
    base: usize,
    /// The FIFO takes bytes only here, on the other bus of the processor.
    fifo_write: usize,
    /// The bit in the clock and reset registers.
    gate: u32,
    clock_signal: u32,
    data_signal: u32,
}

const FACTS: [Facts; 2] = [
    Facts {
        base: 0x3FF5_3000,
        fifo_write: 0x6001_301C,
        gate: 1 << 7,
        clock_signal: 29,
        data_signal: 30,
    },
    Facts {
        base: 0x3FF6_7000,
        fifo_write: 0x6002_701C,
        gate: 1 << 18,
        clock_signal: 95,
        data_signal: 96,
    },
];

static TAKEN: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];

/// Who waits for the interrupt of each bus.
struct Waiting(UnsafeCell<Option<Waker>>);
// SAFETY: only `swap` reaches the content, with interrupts masked, and only one core runs.
unsafe impl Sync for Waiting {}
static WAITING: [Waiting; 2] = [const { Waiting(UnsafeCell::new(None)) }; 2];

impl Waiting {
    fn swap(&self, new: Option<Waker>) -> Option<Waker> {
        // SAFETY: nothing else can hold a reference meanwhile, and `replace` calls no other code.
        cpu::masked(|| unsafe { core::ptr::replace(self.0.get(), new) })
    }
}

impl Bus {
    /// What to connect to [`on_interrupt`].
    pub const fn source(self) -> Source {
        Source::I2C[self as usize]
    }

    fn facts(self) -> &'static Facts {
        &FACTS[self as usize]
    }
}

/// Must run in the handler of [`Bus::source`]. Wakes an async transfer. A blocking one needs it
/// only if its [`Wait`] waits for the interrupt. The handler must be in flash, so that it waits
/// while flash is written: the waker that it calls may be there too.
pub fn on_interrupt(bus: Bus) {
    // SAFETY: only keeps this controller from interrupting. `listen` allows it again.
    unsafe { reg::write(bus.facts().base + at::INT_ENABLE, 0) };
    if let Some(waker) = WAITING[bus as usize].swap(None) {
        waker.wake();
    }
}

struct Registers {
    bus: Bus,
    clock: Pin,
    data: Pin,
    timing: Timing,
}

impl Registers {
    fn write(&mut self, offset: usize, value: u32) {
        // SAFETY: `TAKEN` makes this the only user of the controller, except for the handler,
        // which only writes `INT_ENABLE`. The offsets are the ones above.
        unsafe { reg::write(self.bus.facts().base + offset, value) };
    }

    fn read(&self, offset: usize) -> u32 {
        // SAFETY: as in `write`. Reading changes nothing that this driver uses.
        unsafe { reg::read(self.bus.facts().base + offset) }
    }

    /// Turns the clock of the controller on or off, and leaves it as after power-on.
    fn reset(&mut self, on: bool) {
        let gate = self.bus.facts().gate;
        // SAFETY: only changes the bit of this controller. Others share the registers, so nothing
        // may come in between.
        cpu::masked(|| unsafe {
            let clocks = reg::read(PERIPHERAL_CLOCKS) & !gate;
            reg::write(PERIPHERAL_CLOCKS, clocks | if on { gate } else { 0 });
            let resets = reg::read(PERIPHERAL_RESETS);
            reg::write(PERIPHERAL_RESETS, resets | gate);
            reg::write(PERIPHERAL_RESETS, resets & !gate);
            reg::read(PERIPHERAL_RESETS);
        });
    }
}

impl Hardware for Registers {
    fn now(&self) -> u64 {
        timer::now()
    }

    fn start(&mut self, commands: [u32; 3], bytes: &[u8]) {
        self.write(at::INT_ENABLE, 0);
        self.write(at::CONTROL, MASTER);
        self.write(at::FIFO_CONFIG, FIFO_RESET);
        self.write(at::FIFO_CONFIG, 0);
        self.write(at::INT_CLEAR, ALL_INTERRUPTS);
        for (n, command) in commands.into_iter().enumerate() {
            self.write(at::COMMANDS + 4 * n, command);
        }
        for &byte in bytes {
            // SAFETY: only this driver uses the FIFO, and a step has at most the 32 bytes that fit.
            unsafe { reg::write(self.bus.facts().fifo_write, byte.into()) };
        }
        // Waits until the last byte has arrived, which took another way than the next write.
        self.read(at::STATUS);
        self.write(at::CONTROL, MASTER | START);
    }

    fn events(&self) -> u32 {
        self.read(at::INT_RAW)
    }

    fn listen(&mut self) {
        self.write(at::INT_ENABLE, event::ALL);
    }

    fn unsent(&self) -> usize {
        (self.read(at::STATUS) >> 18 & 0x3F) as usize
    }

    fn take(&mut self, bytes: &mut [u8]) -> bool {
        if ((self.read(at::STATUS) >> 8 & 0x3F) as usize) < bytes.len() {
            return false;
        }
        // Not from the FIFO register. While other drivers were busy, about 1 of 1500 such reads took two
        // bytes out and gave the second one. With interrupts masked it was rarer, but it still happened.
        // The memory gives the same byte however often it is read. `start` empties the FIFO, so the first
        // byte is at its beginning.
        self.write(at::FIFO_CONFIG, DIRECT);
        for (n, byte) in bytes.iter_mut().enumerate() {
            *byte = self.read(at::MEMORY + 4 * n) as u8;
        }
        true
    }

    fn take_lines(&mut self) {
        self.write(at::INT_ENABLE, 0);
        self.clock.set(false);
        self.data.set(true);
        // First the clock, because data that changes while it is high means start or stop.
        self.clock.leave_peripheral();
        self.data.leave_peripheral();
    }

    fn give_lines(&mut self) {
        self.reset(true);
        let timing = self.timing;
        self.write(at::CONTROL, MASTER);
        self.write(at::LOW, timing.low);
        self.write(at::HIGH, timing.high);
        self.write(at::DATA_HOLD, timing.hold);
        self.write(at::DATA_SAMPLE, timing.sample);
        for register in [
            at::START_HOLD,
            at::START_SETUP,
            at::STOP_HOLD,
            at::STOP_SETUP,
        ] {
            self.write(register, timing.edge);
        }
        self.write(at::LIMIT, timing.limit);
        self.write(at::CLOCK_FILTER, FILTER_ON | FILTER);
        self.write(at::DATA_FILTER, FILTER_ON | FILTER);
        self.write(at::INT_ENABLE, 0);
        let facts = self.bus.facts();
        self.clock.feed(facts.clock_signal);
        self.data.feed(facts.data_signal);
        self.data.follow(facts.data_signal);
        self.clock.follow(facts.clock_signal);
    }

    fn set_clock(&mut self, free: bool) {
        self.clock.set(free);
    }

    fn set_data(&mut self, free: bool) {
        self.data.set(free);
    }

    fn clock(&self) -> bool {
        self.clock.read()
    }

    fn data(&self) -> bool {
        self.data.read()
    }
}

/// A bus and its two pins. Dropping it turns the controller off and lets go of the lines.
pub struct I2c<W> {
    master: Master<Registers>,
    wait: W,
}

impl<W> I2c<W> {
    /// Async transfers also need [`on_interrupt`] connected. `wait` is only for blocking ones.
    pub fn new(
        bus: Bus,
        clock: Pin,
        data: Pin,
        config: Config,
        wait: W,
    ) -> Result<Self, ConfigError> {
        let timing = Timing::new(config)?;
        if clock == data || clock.is_input_only() || data.is_input_only() {
            return Err(ConfigError::Pins);
        }
        if TAKEN[bus as usize].swap(true, Relaxed) {
            return Err(ConfigError::InUse);
        }
        clock.open_drain(true, Pull::Up);
        data.open_drain(true, Pull::Up);
        let mut registers = Registers {
            bus,
            clock,
            data,
            timing,
        };
        registers.give_lines();
        // The first transfer must not find lines that are still rising.
        let end = timer::now() + 20;
        while timer::now() < end {}
        Ok(Self {
            master: Master::new(registers, timing),
            wait,
        })
    }
}

impl I2c<()> {
    /// The transaction of `embedded-hal`, with `wait` only for this one.
    pub fn transaction_with(
        &mut self,
        address: u8,
        operations: &mut [Operation<'_>],
        wait: &mut impl Wait,
    ) -> Result<(), Error> {
        run(&mut self.master, address, operations, wait)
    }
}

/// A whole transfer that blocks.
fn run(
    master: &mut Master<Registers>,
    address: u8,
    operations: &mut [Operation<'_>],
    wait: &mut impl Wait,
) -> Result<(), Error> {
    let bus = master.hardware.bus;
    let mut transfer = master.begin(address, operations)?;
    while let Progress::Until(until) = transfer.advance()? {
        wait.wait(bus, until);
    }
    Ok(())
}

impl<W> Drop for I2c<W> {
    fn drop(&mut self) {
        let registers = &mut self.master.hardware;
        let bus = registers.bus;
        registers.clock.input(Pull::Up);
        registers.data.input(Pull::Up);
        registers.clock.leave_peripheral();
        registers.data.leave_peripheral();
        registers.reset(false);
        drop(WAITING[bus as usize].swap(None));
        TAKEN[bus as usize].store(false, Relaxed);
    }
}

impl<W> ErrorType for I2c<W> {
    type Error = Error;
}

impl<W: Wait> embedded_hal::i2c::I2c for I2c<W> {
    fn transaction(&mut self, address: u8, operations: &mut [Operation<'_>]) -> Result<(), Error> {
        run(&mut self.master, address, operations, &mut self.wait)
    }
}

/// The controller itself ends a transfer when the clock is low for too long. The second limit, in
/// case the controller hangs, is only checked when something polls the future.
impl<W> embedded_hal_async::i2c::I2c for I2c<W> {
    async fn transaction(
        &mut self,
        address: u8,
        operations: &mut [Operation<'_>],
    ) -> Result<(), Error> {
        let bus = self.master.hardware.bus;
        let mut transfer = self.master.begin(address, operations)?;
        poll_fn(|cx| {
            // Before the look at the events, so that no interrupt falls in between.
            drop(WAITING[bus as usize].swap(Some(cx.waker().clone())));
            match transfer.advance() {
                Ok(Progress::Done) => Poll::Ready(Ok(())),
                Ok(Progress::Until(_)) => Poll::Pending,
                Err(error) => Poll::Ready(Err(error)),
            }
        })
        .await
    }
}
