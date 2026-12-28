//! A pretended RMT: its registers and memory, a line that a test plays to a receiver, and a line on
//! which a sender and a receiver meet.

use std::{boxed::Box, vec, vec::Vec};

use super::{
    ACCESS, DIRECT, INT_ACTIVE, INT_CLEAR, INT_ENABLE, INT_RAW, Level, MEMORY, RECEIVE,
    RECEIVER_HAS_MEMORY, SEND, WORDS, WRITE_FROM_START, failed, received, sent, status,
};
use crate::block::Block;

/// What the hardware does with more levels than its memory holds. The manual does not say.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Overflow {
    #[default]
    StopsAndFails,
    /// Starts again at the beginning of its memory, and says so.
    WrapsAndFails,
    /// Stops and says nothing, not even that the signal has ended.
    IsSilent,
    /// Drops the rest, and reports a normal end.
    PretendsAnEnd,
}

/// Levels on a line, with how long each lasts in nanoseconds.
pub type Signal = Vec<(bool, u64)>;

/// Makes what the line shows out of what a channel sends.
pub type Line = Box<dyn FnMut(Signal) -> Signal>;

pub struct Chip {
    registers: [u32; 64],
    memory: Vec<u32>,
    pub overflow: Overflow,
    /// The channel that hears what another one sends, by the number of the sender.
    pub line: Option<Line>,
    /// How many levels a receiver has written.
    written: [usize; 8],
    /// Sends and receives nothing.
    pub dead: bool,
}

impl Default for Chip {
    fn default() -> Self {
        Self {
            registers: [0; 64],
            memory: vec![0xDEAD_BEEF; 8 * WORDS],
            overflow: Overflow::default(),
            line: None,
            written: [0; 8],
            dead: false,
        }
    }
}

impl Chip {
    pub fn raise(&mut self, events: u32) {
        self.registers[INT_RAW / 4] |= events;
    }

    pub fn clear(&mut self) {
        self.registers[INT_RAW / 4] = 0;
    }

    fn config(&self, channel: u8) -> u32 {
        self.registers[super::config(channel) / 4]
    }

    fn control(&self, channel: u8) -> u32 {
        self.registers[super::control(channel) / 4]
    }

    /// One step of this channel in cycles of 80 MHz.
    fn divider(&self, channel: u8) -> u64 {
        assert_ne!(self.control(channel) & 1 << 17, 0, "the slow clock");
        match self.config(channel) & 0xFF {
            0 => 256,
            divider => divider.into(),
        }
    }

    /// Whether a receiver waits for a signal.
    pub fn listens(&self, channel: u8) -> bool {
        self.control(channel) & RECEIVE != 0
    }

    fn store(&mut self, channel: u8, level: Level) {
        let room = 2 * WORDS * (self.config(channel) >> 24 & 0xF) as usize;
        let n = self.written[usize::from(channel)];
        if n >= room {
            match self.overflow {
                Overflow::IsSilent | Overflow::PretendsAnEnd => return,
                Overflow::StopsAndFails => return self.raise(failed(channel)),
                Overflow::WrapsAndFails => self.raise(failed(channel)),
            }
        }
        let place = n % room;
        let word = &mut self.memory[WORDS * usize::from(channel) + place / 2];
        let shift = 16 * (place % 2);
        *word = *word & !(0xFFFF << shift) | level.bits() << shift;
        self.written[usize::from(channel)] += 1;
        let address = n.div_ceil(2) % (room / 2);
        self.registers[status(channel) / 4] = address as u32;
    }

    /// Plays a signal to a receiver. The last level stays, so its length does not matter.
    pub fn play(&mut self, channel: u8, signal: &[(bool, u64)]) {
        self.play_part(channel, signal);
        if !self.listens(channel) || self.dead || signal.is_empty() {
            return;
        }
        let lost = self.written[usize::from(channel)]
            >= 2 * WORDS * (self.config(channel) >> 24 & 0xF) as usize;
        match self.overflow {
            Overflow::StopsAndFails | Overflow::IsSilent if lost => return,
            _ => {}
        }
        let high = signal.last().unwrap().0;
        self.store(channel, Level { high, steps: 0 });
        self.raise(received(channel));
    }

    /// Plays a signal that goes on. Its last level is not over yet.
    pub fn play_part(&mut self, channel: u8, signal: &[(bool, u64)]) {
        let control = self.control(channel);
        if !self.listens(channel) || self.dead {
            return;
        }
        assert_ne!(control & RECEIVER_HAS_MEMORY, 0, "the sender's memory");
        let filter = u64::from(control >> 8 & 0xFF);
        assert_eq!(filter, 80, "1 us");
        let divider = self.divider(channel);
        let idle = u64::from(self.config(channel) >> 8 & 0xFFFF);
        let mut heard: Signal = Vec::new();
        for (n, &(high, ns)) in signal.iter().enumerate() {
            let last = n + 1 == signal.len();
            let filtered = !last && ns * 80 / 1000 < filter;
            match heard.last_mut() {
                // Too short, so the level before goes on. So does one that follows such a pulse.
                Some(last) if filtered || last.0 == high => last.1 += ns,
                None if filtered => {}
                _ => heard.push((high, ns)),
            }
        }
        let count = heard.len().saturating_sub(1);
        for &(high, ns) in &heard[..count] {
            let steps = ns * 80 / (1000 * divider);
            if steps >= idle {
                self.store(channel, Level { high, steps: 0 });
                self.raise(received(channel));
                return;
            }
            let steps = steps.max(1) as u32;
            self.store(channel, Level { high, steps });
        }
    }

    fn sending(&mut self, channel: u8) {
        if self.dead {
            return;
        }
        assert_eq!(self.config(channel) >> 28 & 1, 0, "the carrier is on");
        let divider = self.divider(channel);
        let mut signal = Signal::new();
        'end: for word in &self.memory[WORDS * usize::from(channel)..][..WORDS] {
            for bits in [word & 0xFFFF, word >> 16] {
                if bits & 0x7FFF == 0 {
                    break 'end;
                }
                let ns = u64::from(bits & 0x7FFF) * divider * 1000 / 80;
                signal.push((bits >> 15 != 0, ns));
            }
        }
        // At the end, the line rests.
        assert_eq!(self.control(channel) >> 18 & 3, 3, "it rests high");
        signal.push((true, 0));
        self.raise(sent(channel));
        if let Some(line) = &mut self.line {
            let signal = line(signal);
            self.play(channel + 1, &signal);
        }
    }
}

impl Block for Chip {
    fn read(&self, offset: usize) -> u32 {
        if let Some(offset) = offset.checked_sub(MEMORY - super::BASE) {
            assert_eq!(self.registers[ACCESS / 4] & DIRECT, DIRECT, "a FIFO");
            let channel = (offset / 4 / WORDS) as u8;
            // Two channels can have one user, and then the first one says whose it is.
            let owner = if channel < 4 { channel & !1 } else { channel };
            assert!(!self.listens(owner), "read while the receiver writes");
            return self.memory[offset / 4];
        }
        match offset {
            INT_ACTIVE => self.registers[INT_RAW / 4] & self.registers[INT_ENABLE / 4],
            _ => self.registers[offset / 4],
        }
    }

    fn write(&mut self, offset: usize, value: u32) {
        if let Some(offset) = offset.checked_sub(MEMORY - super::BASE) {
            assert_eq!(self.registers[ACCESS / 4] & DIRECT, DIRECT, "a FIFO");
            self.memory[offset / 4] = value;
            return;
        }
        match offset {
            INT_CLEAR => return self.registers[INT_RAW / 4] &= !value,
            INT_RAW | INT_ACTIVE | 0x60..0x80 => panic!("only the hardware writes this"),
            INT_ENABLE => panic!("others share this one, so it needs `change`"),
            _ => {}
        }
        let before = core::mem::replace(&mut self.registers[offset / 4], value);
        // An odd word of the first 16 is the second register of a channel.
        if (0x20..0x60).contains(&offset) && offset % 8 == 4 {
            let channel = ((offset - 0x20) / 8) as u8;
            if value & WRITE_FROM_START != 0 {
                self.written[usize::from(channel)] = 0;
                self.registers[status(channel) / 4] = 0;
            }
            if value & !before & SEND != 0 {
                self.sending(channel);
            }
        }
    }

    fn change(&mut self, offset: usize, clear: u32, set: u32) {
        assert_eq!(offset, INT_ENABLE);
        self.registers[offset / 4] = self.registers[offset / 4] & !clear | set;
    }
}

/// The block with this pretended chip.
pub fn rmt(chip: Chip) -> super::Rmt<Chip> {
    let mut rmt = super::Rmt(chip);
    rmt.set_up();
    rmt
}

impl super::Rmt<Chip> {
    pub fn chip(&mut self) -> &mut Chip {
        &mut self.0
    }
}
