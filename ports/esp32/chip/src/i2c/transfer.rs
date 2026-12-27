//! The steps of a transfer and what happens after an error. Knows no register, so it is tested on
//! the host, with a simulated bus.

use embedded_hal::i2c::Operation;

use super::{Error, timing::Timing};

/// The controller can hold this many bytes.
const FIFO: usize = 32;

/// What the controller reports, as bits of its interrupt registers.
pub mod event {
    /// The commands are done, and the controller holds the clock low.
    pub const PAUSED: u32 = 1 << 3;
    pub const ARBITRATION_LOST: u32 = 1 << 5;
    /// The stop is sent.
    pub const STOPPED: u32 = 1 << 7;
    pub const TIMEOUT: u32 = 1 << 8;
    /// A byte got no answer. For the last byte before a pause, the controller reports this only
    /// after the next `start`. It then sends a stop and none of the new bytes, but if the new
    /// commands begin with a start, it goes on with them after that. `bus-test` traces this.
    pub const NO_ANSWER: u32 = 1 << 10;
    pub const ALL: u32 = PAUSED | ARBITRATION_LOST | STOPPED | TIMEOUT | NO_ANSWER;
}

/// The controller's commands.
pub mod command {
    pub const START: u32 = 0;
    pub const STOP: u32 = 3 << 11;
    pub const PAUSE: u32 = 4 << 11;
    /// Sends this many bytes and expects an answer to each.
    pub const fn write(count: usize) -> u32 {
        1 << 11 | 1 << 8 | count as u32
    }
    /// Reads this many bytes and answers each, except the last one before a stop or a new start.
    pub const fn read(count: usize, answer: bool) -> u32 {
        2 << 11 | (!answer as u32) << 10 | count as u32
    }
}

/// One controller and its two lines.
pub trait Hardware {
    /// Microseconds.
    fn now(&self) -> u64;
    /// Forgets all events and runs these commands, with these bytes to send.
    fn start(&mut self, commands: [u32; 3], bytes: &[u8]);
    /// The events since `start`.
    fn events(&self) -> u32;
    /// Interrupts once at the next event, or at once if there was one.
    fn listen(&mut self);
    /// How many bytes given to `start` the controller has not begun to send.
    fn unsent(&self) -> usize;
    /// Takes the bytes that were read. False if there are fewer.
    fn take(&mut self, bytes: &mut [u8]) -> bool;

    /// Takes both lines from the controller: clock low, data free.
    fn take_lines(&mut self);
    /// Resets the controller and gives the lines back to it, both free.
    fn give_lines(&mut self);
    /// Lets the clock line go, or pulls it low.
    fn set_clock(&mut self, free: bool);
    fn set_data(&mut self, free: bool);
    fn clock(&self) -> bool;
    fn data(&self) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// Start, or start again, and the address.
    Address {
        read: bool,
    },
    Write {
        operation: usize,
        from: usize,
        count: usize,
    },
    /// The last byte of a read has a step of its own, because the answer differs.
    Read {
        operation: usize,
        from: usize,
        count: usize,
        answer: bool,
    },
    Stop,
}

impl Step {
    /// What it means if the device does not answer. `None` if this step expects no answer.
    fn refusal(self) -> Option<Error> {
        match self {
            Step::Address { .. } => Some(Error::NoDevice),
            Step::Write { .. } => Some(Error::Refused),
            Step::Read { .. } | Step::Stop => None,
        }
    }
}

/// Walks through the operations. Neighbours of the same kind become one, as `embedded-hal` asks.
#[derive(Debug, Default)]
struct Plan {
    operation: usize,
    from: usize,
    reading: Option<bool>,
    stopped: bool,
}

fn is_read(operation: &Operation) -> bool {
    matches!(operation, Operation::Read(_))
}

fn len(operation: &Operation) -> usize {
    match operation {
        Operation::Read(bytes) => bytes.len(),
        Operation::Write(bytes) => bytes.len(),
    }
}

/// How many bytes are left to read from here until the direction changes.
fn left_to_read(operations: &[Operation]) -> usize {
    operations
        .iter()
        .take_while(|operation| is_read(operation))
        .map(len)
        .sum()
}

/// The device has already put the first bit on the bus when it answers a read, so a read must take
/// at least one byte.
fn has_empty_read(operations: &[Operation]) -> bool {
    operations
        .chunk_by(|a, b| is_read(a) == is_read(b))
        .any(|group| is_read(&group[0]) && left_to_read(group) == 0)
}

impl Plan {
    fn next(&mut self, operations: &[Operation]) -> Option<Step> {
        while let Some(operation) = operations.get(self.operation) {
            let read = is_read(operation);
            if self.reading != Some(read) {
                self.reading = Some(read);
                return Some(Step::Address { read });
            }
            let (index, from) = (self.operation, self.from);
            let left = len(operation) - from;
            if left == 0 {
                self.operation += 1;
                self.from = 0;
                continue;
            }
            let mut count = left.min(FIFO);
            if !read {
                self.from += count;
                return Some(Step::Write {
                    operation: index,
                    from,
                    count,
                });
            }
            let left_in_all = left_to_read(&operations[index..]) - from;
            if count == left_in_all && count > 1 {
                count -= 1;
            }
            self.from += count;
            return Some(Step::Read {
                operation: index,
                from,
                count,
                answer: left_in_all > 1,
            });
        }
        if core::mem::replace(&mut self.stopped, true) {
            None
        } else {
            Some(Step::Stop)
        }
    }
}

/// A controller with its settings.
pub struct Master<H> {
    pub hardware: H,
    pub timing: Timing,
    /// False while a transfer runs, and after one that was forgotten or left the bus stuck.
    ready: bool,
}

impl<H: Hardware> Master<H> {
    pub fn new(hardware: H, timing: Timing) -> Self {
        Self {
            hardware,
            timing,
            ready: true,
        }
    }

    fn pause(&self, us: u32) {
        let end = self.hardware.now() + u64::from(us) + 1;
        while self.hardware.now() < end {}
    }

    /// Lets the clock go and waits until the device does too.
    fn raise_clock(&mut self) -> Result<(), Error> {
        self.hardware.set_clock(true);
        let end = self.hardware.now() + u64::from(self.timing.stretch_us) + 1;
        loop {
            // First the time, in case this thread was interrupted for long.
            let late = self.hardware.now() > end;
            if self.hardware.clock() {
                return Ok(());
            }
            if late {
                return Err(Error::ClockStuck);
            }
        }
    }

    /// Clocks until the device lets go of the data line, then sends a stop. A device can hang in
    /// one byte at most, so 9 clocks are enough.
    fn clock_out(&mut self) -> Result<(), Error> {
        let half = self.timing.half_us;
        for _ in 0..=9 {
            // The clock is low here.
            self.hardware.set_data(true);
            self.pause(half);
            self.raise_clock()?;
            self.pause(half);
            if self.hardware.data() {
                self.hardware.set_clock(false);
                self.pause(half);
                self.hardware.set_data(false);
                self.pause(half);
                self.raise_clock()?;
                self.pause(half);
                self.hardware.set_data(true);
                self.pause(half);
                if self.hardware.data() {
                    return Ok(());
                }
                // The device was in the middle of a byte after all, and sends a 0 now.
            }
            self.hardware.set_clock(false);
        }
        Err(Error::DataStuck)
    }

    /// Ends whatever runs, and frees the bus.
    fn recover(&mut self) -> Result<(), Error> {
        self.hardware.take_lines();
        let result = self.clock_out();
        self.hardware.set_data(true);
        self.hardware.set_clock(true);
        self.hardware.give_lines();
        self.ready = result.is_ok();
        result
    }

    /// Starts a transfer. [`Transfer::advance`] must follow until it is done.
    pub fn begin<'m, 'o, 'b>(
        &'m mut self,
        address: u8,
        operations: &'o mut [Operation<'b>],
    ) -> Result<Transfer<'m, 'o, 'b, H>, Error> {
        if address > 0x7F {
            return Err(Error::Address);
        }
        if has_empty_read(operations) {
            return Err(Error::EmptyRead);
        }
        let mut transfer = Transfer {
            master: self,
            address,
            operations,
            plan: Plan::default(),
            step: None,
            refusal_before: None,
            until: 0,
        };
        if !transfer.operations.is_empty() {
            let master = &mut transfer.master;
            if !(master.ready && master.hardware.clock() && master.hardware.data()) {
                master.recover()?;
            }
            transfer.next_step();
        }
        Ok(transfer)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Done,
    /// Go on after the next interrupt, or at this time.
    Until(u64),
}

/// A transfer that runs. Dropping it halfway stops it and frees the bus.
pub struct Transfer<'m, 'o, 'b, H: Hardware> {
    master: &'m mut Master<H>,
    address: u8,
    operations: &'o mut [Operation<'b>],
    plan: Plan,
    step: Option<Step>,
    /// What it means if the byte before this step got no answer, which is reported in this step.
    refusal_before: Option<Error>,
    until: u64,
}

impl<H: Hardware> Transfer<'_, '_, '_, H> {
    fn next_step(&mut self) {
        let before = self.step;
        self.step = self.plan.next(self.operations);
        let Some(step) = self.step else {
            self.master.ready = true;
            return;
        };
        self.master.ready = false;
        self.refusal_before = before.and_then(Step::refusal);
        let address = [self.address << 1 | u8::from(step == Step::Address { read: true })];
        let mut bytes: &[u8] = &[];
        // Every list ends with the pause at the same place, because the controller may still look
        // at the one of an earlier list.
        let (commands, count) = match step {
            Step::Address { .. } => {
                bytes = &address;
                ([command::START, command::write(1), command::PAUSE], 1)
            }
            Step::Write {
                operation,
                from,
                count,
            } => {
                if let Operation::Write(all) = &self.operations[operation] {
                    bytes = &all[from..from + count];
                }
                (
                    [command::write(count), command::PAUSE, command::PAUSE],
                    count,
                )
            }
            Step::Read { count, answer, .. } => (
                [command::read(count, answer), command::PAUSE, command::PAUSE],
                count,
            ),
            Step::Stop => ([command::STOP, command::PAUSE, command::PAUSE], 0),
        };
        // One byte more for start and stop. Twice the time, because the clock rises slowly.
        let Timing {
            byte_us,
            stretch_us,
            ..
        } = self.master.timing;
        let limit = (count as u64 + 1) * u64::from(2 * byte_us + stretch_us);
        self.master.hardware.start(commands, bytes);
        self.until = self.master.hardware.now() + limit;
    }

    /// Whether the step is done.
    fn finished(&mut self, step: Step) -> Result<bool, Error> {
        // First the time, so that an event just before the end still counts.
        let late = self.master.hardware.now() > self.until;
        let events = self.master.hardware.events();
        if events & event::NO_ANSWER != 0 {
            // A step never reports its own last byte, so only a longer write can mean itself. If it
            // has sent nothing, it does not. The count says nothing after a new start, see
            // `NO_ANSWER`.
            let own = matches!(step, Step::Write { count, .. }
                if count > 1 && self.master.hardware.unsent() < count);
            let refusal = if own { None } else { self.refusal_before };
            return Err(refusal.or(step.refusal()).unwrap_or(Error::Refused));
        }
        if events & event::ARBITRATION_LOST != 0 {
            return Err(Error::ArbitrationLost);
        }
        // A timeout after the end comes from the pause, where the clock is low too.
        if events & (event::PAUSED | event::STOPPED) != 0 {
            if let Step::Read {
                operation,
                from,
                count,
                ..
            } = step
                && let Operation::Read(all) = &mut self.operations[operation]
                && !self.master.hardware.take(&mut all[from..from + count])
            {
                return Err(Error::Incomplete);
            }
            return Ok(true);
        }
        if late || events & event::TIMEOUT != 0 {
            return Err(Error::Timeout);
        }
        Ok(false)
    }

    /// Goes on as far as possible without waiting. After an error the transfer is over, and the
    /// bus is free unless the error says otherwise.
    pub fn advance(&mut self) -> Result<Progress, Error> {
        while let Some(step) = self.step {
            match self.finished(step) {
                Ok(true) => self.next_step(),
                Ok(false) => {
                    self.master.hardware.listen();
                    return Ok(Progress::Until(self.until));
                }
                Err(error) => {
                    self.step = None;
                    self.master.recover()?;
                    return Err(error);
                }
            }
        }
        Ok(Progress::Done)
    }
}

#[cfg(test)]
impl<H: Hardware> Transfer<'_, '_, '_, H> {
    pub fn master_mut(&mut self) -> &mut Master<H> {
        self.master
    }

    /// Ends one step and starts the next, if there is one.
    pub fn one_step(&mut self) {
        if let Some(step) = self.step {
            assert_eq!(self.finished(step), Ok(true));
            self.next_step();
        }
    }
}

impl<H: Hardware> Drop for Transfer<'_, '_, '_, H> {
    fn drop(&mut self) {
        if self.step.is_some() {
            // If the bus stays stuck, the next transfer finds out.
            let _ = self.master.recover();
        }
    }
}
