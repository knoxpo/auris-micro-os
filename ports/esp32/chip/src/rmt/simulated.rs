//! A pretended RMT: its registers and memory, a line that a test plays to a receiver, and a line on
//! which a sender and a receiver meet. It behaves as an ESP32 of revision 3.1 did when it was measured.

use std::{boxed::Box, cell::Cell, vec, vec::Vec};

use super::{
    ACCESS, DIRECT, INT_ACTIVE, INT_CLEAR, INT_ENABLE, INT_RAW, LONGEST, Level, MEMORY, Memory,
    ONE_WIRE, RECEIVE, RECEIVER_HAS_MEMORY, SEND, WORDS, WRITE_FROM_START, failed, received, sent,
};
use crate::block::Block;

/// Levels on a line, with how long each lasts in nanoseconds.
pub type Signal = Vec<(bool, u64)>;

/// Makes what the line shows out of what a channel sends.
pub type Line = Box<dyn FnMut(Signal) -> Signal>;

#[derive(Clone, Copy, Default)]
struct Receiver {
    /// The level that is not over yet, while it receives or waits for the end of the signal.
    open: Option<(bool, u64)>,
    /// How many words it has written, and what waits for the other half of its word.
    words: usize,
    half: Option<u32>,
    /// The second half of the last word.
    second: u32,
}

/// A signal that another receiver hears meanwhile, over and over. Times are in cycles of 240 MHz.
#[derive(Clone, Copy)]
pub struct Traffic {
    pub channel: u8,
    /// How long its line is high, and then low.
    pub levels: [u32; 2],
    /// Where in this it is at the start.
    pub phase: u32,
    /// When its first edge comes. The line is low before. With 0, it has been there forever.
    pub starts: u32,
}

/// What a receiver writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Writes {
    Level,
    End,
}

/// The level that a receiver hears lasts until `at`, and what is played counts up to `from`.
#[derive(Clone, Copy)]
struct Lasts {
    channel: u8,
    from: u32,
    at: u32,
}

pub struct Chip {
    registers: [u32; 64],
    memory: Vec<Cell<u32>>,
    pub traffic: Vec<Traffic>,
    lasts: Option<Lasts>,
    /// The program stands still for so long after every third look at the pins.
    pub stall: u32,
    looks: Cell<u32>,
    /// Goes on with each access, in cycles of 240 MHz.
    now: Cell<u32>,
    /// What the program last wrote to the block, and which word it last read.
    written: u32,
    last_read: Cell<u32>,
    /// The channel that hears what another one sends, by the number of the sender.
    pub line: Option<Line>,
    receivers: [Receiver; 8],
    /// Sends and receives nothing.
    pub dead: bool,
}

impl Default for Chip {
    fn default() -> Self {
        Self {
            registers: [0; 64],
            memory: vec![Cell::new(0xDEAD_BEEF); 8 * WORDS],
            traffic: Vec::new(),
            lasts: None,
            stall: 0,
            looks: Cell::new(0),
            now: Cell::new(0),
            written: 0,
            last_read: Cell::new(0),
            line: None,
            receivers: [Receiver::default(); 8],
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

    /// How long an access of the program takes.
    const ACCESS_TIME: u32 = 20;

    /// What this receiver writes during an access that begins now, if it does: after the high level,
    /// and after the low one or, if that is longer than the idle time, when that is over.
    fn writes(&self, traffic: &Traffic) -> Option<Writes> {
        if self.machine(traffic.channel) != 3 {
            return None;
        }
        let [high, low] = traffic.levels;
        let period = high + low;
        let since = self.now.get() - traffic.starts;
        if traffic.starts != 0 && since < high {
            return None;
        }
        // An edge is written 270 cycles later, because of the filter.
        let place = (since + traffic.phase + period - 270 % period) % period;
        let idle = self.idle(traffic.channel) * 3 * self.divider(traffic.channel) as u32;
        let last = if low > idle {
            Writes::End
        } else {
            Writes::Level
        };
        [(high, Writes::Level), (high + low.min(idle), last)]
            .into_iter()
            .find(|(end, _)| (end % period).wrapping_sub(place) < Self::ACCESS_TIME)
            .map(|(_, what)| what)
    }

    fn others_write(&self) -> bool {
        self.traffic.iter().any(|one| self.writes(one).is_some())
    }

    /// The level that this receiver hears now, and that has begun, lasts for so many more cycles.
    pub fn goes_on(&mut self, channel: u8, cycles: u32) {
        let from = self.now.get();
        let at = from + cycles;
        self.lasts = Some(Lasts { channel, from, at });
    }

    /// Lets that much time go by, and then the line is quiet until the signal is over.
    pub fn wait_for_end(&mut self, channel: u8, cycles: u32) {
        self.now.set(self.now.get() + cycles);
        self.catch_up();
        if let Some((high, _)) = self.receivers[usize::from(channel)].open {
            self.end(channel, high);
        }
    }

    /// What happened to the level of [`goes_on`](Self::goes_on) until now, with the settings that are
    /// there. The length has 15 bits, and the hardware counts from 0 again after that.
    fn catch_up(&mut self) {
        let Some(Lasts { channel, from, at }) = self.lasts else {
            return;
        };
        let Some((high, ns)) = self.receivers[usize::from(channel)].open else {
            self.lasts = None;
            return;
        };
        let now = self.now.get();
        let ns = ns + u64::from(now.min(at) - from) * 1000 / 240;
        let steps = ns * 80 / (1000 * self.divider(channel));
        if steps >= u64::from(self.idle(channel)) {
            self.lasts = None;
            self.end(channel, high);
        } else if now >= at {
            self.lasts = None;
            let steps = steps as u32 & LONGEST;
            self.store(channel, Level { high, steps });
            self.receivers[usize::from(channel)].open = Some((!high, 0));
        }
    }

    fn pass_time(&self) {
        self.now.set(self.now.get() + Self::ACCESS_TIME);
    }

    fn config(&self, channel: u8) -> u32 {
        self.registers[super::config(channel) / 4]
    }

    /// The idle time that is set up, in steps.
    pub fn idle(&self, channel: u8) -> u32 {
        self.config(channel) >> 8 & 0xFFFF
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

    /// 0 is nothing, 3 receives, and 4 waits for the end of the signal with a full memory.
    fn machine(&self, channel: u8) -> u32 {
        let has_begun = |one: &Traffic| {
            one.channel == channel && one.starts != 0 && one.starts <= self.now.get()
        };
        match self.receivers[usize::from(channel)].open {
            None if self.listens(channel) && self.traffic.iter().any(has_begun) => 3,
            None => 0,
            Some(_) if self.is_full(channel) => 4,
            Some(_) => 3,
        }
    }

    /// Whether a receiver waits for a signal.
    pub fn listens(&self, channel: u8) -> bool {
        self.control(channel) & RECEIVE != 0
    }

    /// Half a word. The hardware only writes whole ones.
    fn store(&mut self, channel: u8, level: Level) {
        let receiver = &mut self.receivers[usize::from(channel)];
        let Some(first) = receiver.half.take() else {
            receiver.half = Some(level.bits());
            return;
        };
        let place = receiver.words;
        receiver.words += 1;
        receiver.second = level.bits();
        self.memory[WORDS * usize::from(channel) + place].set(level.bits() << 16 | first);
        // Its last word can hold the end of the signal, and it says so nevertheless.
        if place + 1 == self.room(channel) {
            self.raise(failed(channel));
        }
    }

    /// In words.
    fn room(&self, channel: u8) -> usize {
        WORDS * (self.config(channel) >> 24 & 0xF) as usize
    }

    fn is_full(&self, channel: u8) -> bool {
        self.receivers[usize::from(channel)].words >= self.room(channel)
    }

    /// The level has not changed for long enough. The rest of a word is what was there before.
    fn end(&mut self, channel: u8, high: bool) {
        if !self.is_full(channel) {
            self.store(channel, Level { high, steps: 0 });
            let receiver = self.receivers[usize::from(channel)];
            if receiver.half.is_some() {
                let place = WORDS * usize::from(channel) + receiver.words;
                self.memory[place].set(receiver.second << 16 | u32::from(high) << 15);
                let receiver = &mut self.receivers[usize::from(channel)];
                (receiver.half, receiver.words) = (None, receiver.words + 1);
                if self.is_full(channel) {
                    self.raise(failed(channel));
                }
            }
        }
        self.receivers[usize::from(channel)].open = None;
        self.raise(received(channel));
    }

    /// Plays a signal to a receiver. The last level stays, so its length does not matter.
    pub fn play(&mut self, channel: u8, signal: &[(bool, u64)]) {
        self.play_part(channel, signal);
        if let Some((high, _)) = self.receivers[usize::from(channel)].open {
            self.end(channel, high);
        }
    }

    /// The receiver was started within a level, and after one more edge the line stays like this. An
    /// earlier signal had a level of so many steps.
    pub fn one_edge(&mut self, channel: u8, high: bool, steps: u32) {
        let end = Level { high, steps: 0 }.bits();
        let leftover = Level { high, steps }.bits();
        self.memory[WORDS * usize::from(channel)].set(end << 16 | leftover);
        self.raise(received(channel));
    }

    /// Plays a signal that goes on. Its last level is not over yet.
    ///
    /// A receiver that has begun does not look at its enable bit any more.
    pub fn play_part(&mut self, channel: u8, signal: &[(bool, u64)]) {
        let control = self.control(channel);
        let before = self.receivers[usize::from(channel)].open;
        if self.dead || before.is_none() && !self.listens(channel) || signal.is_empty() {
            return;
        }
        if before.is_none() {
            assert_ne!(control & RECEIVER_HAS_MEMORY, 0, "the sender's memory");
            // The hardware clears it when it begins.
            self.registers[super::control(channel) / 4] &= !RECEIVER_HAS_MEMORY;
        }
        let filter = u64::from(control >> 8 & 0xFF);
        assert_eq!(filter, 80, "1 us");
        let divider = self.divider(channel);
        let idle = u64::from(self.config(channel) >> 8 & 0xFFFF);
        let mut heard: Signal = Vec::from_iter(before);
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
        let open = heard.pop();
        self.receivers[usize::from(channel)].open = open;
        for (high, ns) in heard {
            let steps = ns * 80 / (1000 * divider);
            if steps >= idle {
                return self.end(channel, high);
            }
            if !self.is_full(channel) {
                let steps = steps.max(1) as u32;
                self.store(channel, Level { high, steps });
            }
        }
    }

    fn sending(&mut self, channel: u8) {
        if self.dead {
            return;
        }
        assert_eq!(self.config(channel) >> 28 & 1, 0, "the carrier is on");
        let divider = self.divider(channel);
        // The sender takes its first word now. It takes the others too, but nothing here writes then.
        let harms = |one: &Traffic| one.channel > channel && self.writes(one) == Some(Writes::End);
        if self.traffic.iter().any(harms) {
            self.memory[WORDS * usize::from(channel)].set(0);
        }
        let mut signal = Signal::new();
        'end: for word in &self.memory[WORDS * usize::from(channel)..][..WORDS] {
            let word = word.get();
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
            let bus = ONE_WIRE.iter().find(|[sender, _]| sender.number == channel);
            let [_, receiver] = bus.expect("only 1-Wire sends");
            self.play(receiver.number, &signal);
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
            assert_eq!(self.machine(owner), 0, "read while the receiver goes on");
            let word = &self.memory[offset / 4];
            let read = if self.others_write() {
                word.set(self.written);
                self.last_read.get()
            } else {
                word.get()
            };
            self.last_read.set(read);
            self.pass_time();
            return read;
        }
        self.pass_time();
        match offset {
            INT_ACTIVE => self.registers[INT_RAW / 4] & self.registers[INT_ENABLE / 4],
            0x60..0x80 => {
                let channel = ((offset - 0x60) / 4) as u8;
                let words = self.receivers[usize::from(channel)].words;
                self.machine(channel) << 24 | words as u32
            }
            _ => self.registers[offset / 4],
        }
    }

    fn write(&mut self, offset: usize, value: u32) {
        if let Some(offset) = offset.checked_sub(MEMORY - super::BASE) {
            assert_eq!(self.registers[ACCESS / 4] & DIRECT, DIRECT, "a FIFO");
            self.memory[offset / 4].set(value);
            return;
        }
        self.written = value;
        self.catch_up();
        match offset {
            INT_CLEAR => return self.registers[INT_RAW / 4] &= !value,
            INT_RAW | INT_ACTIVE | 0x60..0x80 => panic!("only the hardware writes this"),
            INT_ENABLE => panic!("others share this one, so it needs `change`"),
            _ => {}
        }
        let before = core::mem::replace(&mut self.registers[offset / 4], value);
        // A shorter idle time also ends the level that has begun.
        if (0x20..0x60).contains(&offset) && offset.is_multiple_of(8) {
            let channel = ((offset - 0x20) / 8) as u8;
            if let Some((high, ns)) = self.receivers[usize::from(channel)].open {
                let idle = u64::from(value >> 8 & 0xFFFF);
                if ns.max(1000) * 80 / (1000 * self.divider(channel)) >= idle {
                    self.end(channel, high);
                }
            }
            self.catch_up();
        }
        // An odd word of the first 16 is the second register of a channel.
        if (0x20..0x60).contains(&offset) && offset % 8 == 4 {
            let channel = ((offset - 0x20) / 8) as u8;
            if value & WRITE_FROM_START != 0 {
                self.receivers[usize::from(channel)].words = 0;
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

impl Memory for Chip {
    fn pin(&self, channel: u8) -> u64 {
        1 << channel
    }

    fn levels(&self) -> u64 {
        self.pass_time();
        let now = self.now.get();
        // Other pins change all the time, and nobody listens to them.
        let mut levels = u64::from(now) << 32;
        for traffic in &self.traffic {
            let Some(since) = now.checked_sub(traffic.starts) else {
                continue;
            };
            let place = (since + traffic.phase) % (traffic.levels[0] + traffic.levels[1]);
            levels |= u64::from(place < traffic.levels[0]) << traffic.channel;
        }
        self.looks.set(self.looks.get() + 1);
        if self.looks.get().is_multiple_of(3) {
            self.now.set(now + self.stall);
        }
        levels
    }

    fn now(&self) -> u32 {
        self.now.get()
    }

    fn masked<R>(&mut self, work: impl FnOnce(&mut Self) -> R) -> R {
        work(self)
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
