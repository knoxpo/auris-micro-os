//! The remote control peripheral (RMT), which pulse capture and 1-Wire share: who has which of its
//! eight channels, its registers, and its one interrupt.
//!
//! A channel sends or receives a list of levels: 15 bits say how many steps a level lasts, and one
//! bit whether it is high. A level of 0 steps is the end. A receiver starts with the first edge, and
//! writes the end once the line has not changed for long enough.
//!
//! Source: ESP32 Technical Reference Manual 5.9, table 6.9-1 and chapter 30.

use crate::block::Block;

#[cfg(test)]
pub(crate) mod simulated;

pub const BASE: usize = 0x3FF5_6000;
/// The memory of channel 0. The others follow.
pub const MEMORY: usize = 0x3FF5_6800;
/// Words of memory that each channel has. A word holds two levels.
pub const WORDS: usize = 64;

/// A channel, with its own memory and that of the channels right after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channel {
    pub number: u8,
    /// How many channels' memory it uses. The others cannot be used then.
    pub blocks: u8,
}

/// Of each pulse input: it receives up to 256 levels.
pub const PULSES: [Channel; 2] = [
    Channel {
        number: 0,
        blocks: 2,
    },
    Channel {
        number: 2,
        blocks: 2,
    },
];

/// Of each 1-Wire bus: the one that sends, and the one that receives.
pub const ONE_WIRE: [[Channel; 2]; 2] = [
    [
        Channel {
            number: 4,
            blocks: 1,
        },
        Channel {
            number: 5,
            blocks: 1,
        },
    ],
    [
        Channel {
            number: 6,
            blocks: 1,
        },
        Channel {
            number: 7,
            blocks: 1,
        },
    ],
];

impl Channel {
    /// Of a receiver, in the GPIO matrix.
    pub const fn signal_in(self) -> u32 {
        83 + self.number as u32
    }

    /// Of a sender, in the GPIO matrix.
    pub const fn signal_out(self) -> u32 {
        87 + self.number as u32
    }
}

/// The most steps that one level can have.
pub(crate) const LONGEST: u32 = 0x7FFF;

// Offsets from `BASE`.
const fn config(channel: u8) -> usize {
    0x20 + 8 * channel as usize
}
const fn control(channel: u8) -> usize {
    0x24 + 8 * channel as usize
}
const fn status(channel: u8) -> usize {
    0x60 + 4 * channel as usize
}
const INT_RAW: usize = 0xA0;
const INT_ACTIVE: usize = 0xA4;
const INT_ENABLE: usize = 0xA8;
const INT_CLEAR: usize = 0xAC;
const ACCESS: usize = 0xF0;
/// The word of a channel's memory with the levels `2 * n` and `2 * n + 1`.
const fn word(channel: u8, n: usize) -> usize {
    MEMORY - BASE + 4 * (WORDS * channel as usize + n)
}

/// Of `ACCESS`: the memory is read and written where it is, and not through a FIFO.
const DIRECT: u32 = 1 << 0;

// Of `control`.
const SEND: u32 = 1 << 0;
const RECEIVE: u32 = 1 << 1;
const WRITE_FROM_START: u32 = 1 << 2;
const READ_FROM_START: u32 = 1 << 3;
const RECEIVER_HAS_MEMORY: u32 = 1 << 5;
const FILTER_ON: u32 = 1 << 7;
/// The clock is the 80 MHz one, divided by what `config` says.
const FAST_CLOCK: u32 = 1 << 17;
const REST_HIGH: u32 = 1 << 18;
const REST_DRIVES: u32 = 1 << 19;

/// Pulses of fewer cycles of the 80 MHz clock are ignored: 1 us.
const FILTER: u32 = 80;

/// What `INT_RAW` shows of a channel.
const fn sent(channel: u8) -> u32 {
    1 << (3 * channel)
}
const fn received(channel: u8) -> u32 {
    2 << (3 * channel)
}
const fn failed(channel: u8) -> u32 {
    4 << (3 * channel)
}

/// One level of a signal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Level {
    pub high: bool,
    pub steps: u32,
}

impl Level {
    const END: Self = Self {
        high: true,
        steps: 0,
    };

    const fn bits(self) -> u32 {
        self.steps | (self.high as u32) << 15
    }
}

/// How far a receiver is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    /// It waits for the first edge, or for the end of the signal.
    Running,
    Ended,
    /// It reports an error. The manual names a full memory, and one that belongs to the sender.
    Failed,
}

/// The whole block. Each user only calls the methods for its own channels.
pub(crate) struct Rmt<B>(B);

impl<B: Block> Rmt<B> {
    /// Once, before anything else. Then the memory needs no FIFO.
    fn set_up(&mut self) {
        self.0.write(ACCESS, DIRECT);
    }

    /// Sets how long a step is, in cycles of 80 MHz from 1 to 255, and after how many steps without
    /// a change a signal is over. The carrier for infrared light is on after a reset, and off now.
    fn configure(&mut self, channel: Channel, divider: u32, idle: u32) {
        debug_assert!(divider <= 0xFF && idle <= 0xFFFF);
        let blocks = u32::from(channel.blocks);
        self.0
            .write(config(channel.number), blocks << 24 | idle << 8 | divider);
    }

    const RECEIVER: u32 = FAST_CLOCK | FILTER << 8 | FILTER_ON;

    /// Waits for a signal from now on, and forgets the last one.
    pub fn receive(&mut self, channel: Channel, divider: u32, idle: u32) {
        let at = control(channel.number);
        self.stop_receiving(channel);
        self.configure(channel, divider, idle);
        // So whatever the hardware does at the end of its memory, what it did not write is 0.
        for n in 0..WORDS * usize::from(channel.blocks) {
            self.0.write(word(channel.number, n), 0);
        }
        let ready = Self::RECEIVER | RECEIVER_HAS_MEMORY;
        self.0.write(at, ready | WRITE_FROM_START);
        self.0.write(at, ready);
        self.0
            .write(INT_CLEAR, received(channel.number) | failed(channel.number));
        self.0.write(at, ready | RECEIVE);
    }

    pub fn state(&self, channel: Channel) -> State {
        let events = self.0.read(INT_RAW);
        if events & failed(channel.number) != 0 {
            State::Failed
        } else if events & received(channel.number) != 0 {
            State::Ended
        } else {
            State::Running
        }
    }

    /// Where the receiver writes next. Only good for noticing that it has written something.
    pub fn place(&self, channel: Channel) -> u32 {
        self.0.read(status(channel.number)) & 0x3FF
    }

    /// The receiver writes nothing any more, and the program can read what is there.
    pub fn stop_receiving(&mut self, channel: Channel) {
        let mine = received(channel.number) | failed(channel.number);
        self.0.change(INT_ENABLE, mine, 0);
        self.0.write(control(channel.number), Self::RECEIVER);
    }

    /// Of what was received, after [`stop_receiving`](Self::stop_receiving). 0 steps are the end.
    pub fn level(&self, channel: Channel, n: usize) -> Level {
        debug_assert!(n < 2 * WORDS * usize::from(channel.blocks));
        let bits = self.0.read(word(channel.number, n / 2)) >> (16 * (n % 2));
        Level {
            high: bits & 1 << 15 != 0,
            steps: bits & LONGEST,
        }
    }

    /// The interrupt comes when the signal is over, or if the receiver fails. Once.
    pub fn listen(&mut self, channel: Channel) {
        let mine = received(channel.number) | failed(channel.number);
        self.0.change(INT_ENABLE, 0, mine);
    }

    const SENDER: u32 = FAST_CLOCK | REST_HIGH | REST_DRIVES;

    /// The channel is high from now on, except while it sends.
    pub fn rest(&mut self, channel: Channel, divider: u32) {
        self.configure(channel, divider, 0);
        self.0.write(control(channel.number), Self::SENDER);
    }

    /// Sends these levels, which have to fit into the memory with an end behind them.
    pub fn send(&mut self, channel: Channel, levels: impl IntoIterator<Item = Level>) {
        let at = control(channel.number);
        self.0.write(at, Self::SENDER);
        let mut levels = levels.into_iter();
        for n in 0..WORDS {
            let first = levels.next().unwrap_or(Level::END);
            let second = levels.next().unwrap_or(Level::END);
            let bits = first.bits() | second.bits() << 16;
            self.0.write(word(channel.number, n), bits);
            if second.steps == 0 {
                break;
            }
            assert!(n < WORDS - 1, "more levels than the memory holds");
        }
        self.0.write(at, Self::SENDER | READ_FROM_START);
        self.0.write(at, Self::SENDER);
        self.0.write(INT_CLEAR, sent(channel.number));
        self.0.write(at, Self::SENDER | SEND);
    }

    /// For the handler: returns the users whose channels have something to report, one bit each, and
    /// keeps those channels quiet until the next [`listen`](Self::listen).
    fn interrupted(&mut self) -> u32 {
        let events = self.0.read(INT_ACTIVE);
        let (mut users, mut quiet) = (0, 0);
        for (user, channel) in RECEIVERS.into_iter().enumerate() {
            let its = received(channel.number) | failed(channel.number);
            if events & its != 0 {
                users |= 1 << user;
                quiet |= its;
            }
        }
        self.0.change(INT_ENABLE, quiet, 0);
        users
    }
}

/// The channel that each user listens to: the pulse inputs, and then the 1-Wire buses.
pub const RECEIVERS: [Channel; 4] = [PULSES[0], PULSES[1], ONE_WIRE[0][1], ONE_WIRE[1][1]];

#[cfg(target_arch = "xtensa")]
mod registers {
    use super::{BASE, Rmt};
    use crate::{
        block::Real,
        interrupt::Source,
        peripheral::{Peripheral, share},
    };

    /// Turns the block on if nobody has yet. Each driver only uses the channels that are its own.
    pub(crate) fn get() -> Rmt<Real> {
        // SAFETY: `share` turns the clock on, and what the channels share goes through `change`,
        // except for `INT_CLEAR`, where only ones do something.
        let rmt = || Rmt(unsafe { Real::new(BASE) });
        share(Peripheral::Rmt, || rmt().set_up());
        rmt()
    }

    /// What to connect to [`on_interrupt`].
    pub const SOURCE: Source = Source::RMT;

    /// Must run in the handler of [`SOURCE`], and nowhere else. Returns who has something to look
    /// at, one bit for each of [`RECEIVERS`](super::RECEIVERS).
    pub fn on_interrupt() -> u32 {
        // SAFETY: nobody interrupts before `get` has turned the clock on.
        Rmt(unsafe { Real::new(BASE) }).interrupted()
    }
}
#[cfg(target_arch = "xtensa")]
pub(crate) use registers::get;
#[cfg(target_arch = "xtensa")]
pub use registers::{SOURCE, on_interrupt};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_users_share_memory() {
        let mut seen = 0u8;
        for channel in PULSES.iter().chain(ONE_WIRE.as_flattened()) {
            for block in channel.number..channel.number + channel.blocks {
                assert_eq!(seen & 1 << block, 0, "block {block}");
                seen |= 1 << block;
            }
        }
        assert_eq!(seen, 0xFF);
    }

    /// Numbers of the registers in the manual, for the last channel and the last pulse input.
    #[test]
    fn registers_of_the_manual() {
        assert_eq!((config(7), control(7), status(7)), (0x58, 0x5C, 0x7C));
        // 0x3FF5_6800 + 7 * 256 is the memory of channel 7.
        assert_eq!(BASE + word(7, 63), 0x3FF5_6FFC);
        assert_eq!(
            (sent(7), received(5), failed(7)),
            (1 << 21, 1 << 16, 1 << 23)
        );
        assert_eq!(
            (PULSES[1].signal_in(), ONE_WIRE[1][0].signal_out()),
            (85, 93)
        );
    }

    #[test]
    fn the_interrupt_finds_whose_it_is() {
        let mut rmt = Rmt(simulated::Chip::default());
        rmt.set_up();
        for (user, channel) in RECEIVERS.into_iter().enumerate() {
            for event in [received(channel.number), failed(channel.number)] {
                rmt.0.raise(event);
                assert_eq!(rmt.interrupted(), 0, "nobody listens");
                rmt.listen(channel);
                assert_eq!(rmt.interrupted(), 1 << user);
                assert_eq!(rmt.interrupted(), 0, "it stays quiet after that");
                rmt.0.clear();
            }
        }
        // Two at once, and a third one listens on.
        for channel in &RECEIVERS[..3] {
            rmt.listen(*channel);
        }
        rmt.0
            .raise(received(RECEIVERS[0].number) | received(RECEIVERS[1].number));
        assert_eq!(rmt.interrupted(), 0b11);
        rmt.0.raise(received(RECEIVERS[2].number));
        assert_eq!(rmt.interrupted(), 0b100);
    }
}
