//! Pretended devices, for tests: a DS18B20 as its datasheet describes it, one bit at a time. The one
//! who uses it brings the line, so it also works behind the timing of a real chip.

use crate::{Bus, Error, checksum};

const READ_ADDRESS: u8 = 0x33;
const CONVERT: u8 = 0x44;
const WRITE_MEMORY: u8 = 0x4E;
const READ_MEMORY: u8 = 0xBE;
const READ_POWER: u8 = 0xB4;

/// What the sensor has in its memory after power-on, without the checksum: 85 degrees.
const FRESH: [u8; 8] = [0x50, 0x05, 0x4B, 0x46, 0x7F, 0xFF, 0x0C, 0x10];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// Waits for a reset.
    Silent,
    /// Takes the command that says who is meant.
    Choose,
    /// Compares the address that the master sends.
    Match,
    /// Sends its address.
    Address,
    /// The bit of its address, the opposite, and the answer of the master.
    Search(u8),
    /// Takes a command.
    Command,
    /// Takes the three bytes that can be written.
    Write,
    /// Sends its memory.
    Read,
    /// Says whether it still measures.
    Busy,
    /// Says whether it has power of its own.
    Power,
}

/// One temperature sensor.
#[derive(Clone, Debug)]
pub struct Device {
    address: [u8; 8],
    memory: [u8; 8],
    state: State,
    /// Bits since the state began.
    bits: u32,
    byte: u8,
    /// In sixteenths of a degree. What the next measurement finds.
    pub raw: i16,
    /// How many times it says that it still measures.
    pub busy: u32,
    waits: u32,
    /// Whether it has a power line of its own.
    pub powered: bool,
}

impl Device {
    /// The address gets its checksum here.
    pub const fn new(family: u8, serial: [u8; 6], raw: i16) -> Self {
        let mut address = [0; 8];
        address[0] = family;
        let mut n = 0;
        while n < 6 {
            address[n + 1] = serial[n];
            n += 1;
        }
        let (first, _) = address.split_at(7);
        address[7] = checksum(first);
        Self {
            address,
            memory: FRESH,
            state: State::Silent,
            bits: 0,
            byte: 0,
            raw,
            busy: 0,
            waits: 0,
            powered: true,
        }
    }

    pub const fn address(&self) -> [u8; 8] {
        self.address
    }

    /// What is in its memory, without the checksum.
    pub const fn memory(&self) -> [u8; 8] {
        self.memory
    }

    /// Its power goes away for a moment.
    pub fn restart(&mut self) {
        self.memory = FRESH;
        self.enter(State::Silent);
    }

    /// The master resets the bus. The device then shows that it is there.
    pub fn reset(&mut self) {
        self.enter(State::Choose);
    }

    fn enter(&mut self, state: State) {
        (self.state, self.bits, self.byte) = (state, 0, 0);
    }

    fn bit_of(bytes: &[u8], bit: u32) -> bool {
        let byte = bytes.get(bit as usize / 8).copied().unwrap_or(0xFF);
        byte >> (bit % 8) & 1 != 0
    }

    /// Whether it pulls the line low in the next slot, which makes a 0 of a 1.
    pub fn pulls(&self) -> bool {
        let sends = match self.state {
            State::Address => Self::bit_of(&self.address, self.bits),
            State::Search(0) => Self::bit_of(&self.address, self.bits),
            State::Search(1) => !Self::bit_of(&self.address, self.bits),
            State::Read if self.bits < 64 => Self::bit_of(&self.memory, self.bits),
            State::Read => Self::bit_of(&[checksum(&self.memory)], self.bits - 64),
            State::Busy => self.waits == 0,
            State::Power => self.powered,
            _ => true,
        };
        !sends
    }

    /// A slot is over, and this is what the line showed.
    pub fn slot(&mut self, line: bool) {
        match self.state {
            State::Silent => {}
            State::Search(2) => {
                if line != Self::bit_of(&self.address, self.bits) {
                    return self.enter(State::Silent);
                }
                self.bits += 1;
                self.state = State::Search(0);
                if self.bits == 64 {
                    self.enter(State::Command);
                }
            }
            State::Search(part) => self.state = State::Search(part + 1),
            State::Busy => self.waits = self.waits.saturating_sub(1),
            State::Match => {
                let same = line == Self::bit_of(&self.address, self.bits);
                self.bits += 1;
                if !same {
                    self.enter(State::Silent);
                } else if self.bits == 64 {
                    self.enter(State::Command);
                }
            }
            State::Address | State::Read | State::Power => {
                self.bits += 1;
                if self.state == State::Address && self.bits == 64 {
                    self.enter(State::Command);
                }
            }
            State::Choose | State::Command | State::Write => {
                self.byte |= u8::from(line) << (self.bits % 8);
                self.bits += 1;
                if self.bits.is_multiple_of(8) {
                    self.take(self.byte);
                }
            }
        }
    }

    fn take(&mut self, byte: u8) {
        self.byte = 0;
        match (self.state, byte) {
            (State::Write, _) => {
                self.memory[1 + self.bits as usize / 8] = byte;
                if self.bits == 24 {
                    self.enter(State::Silent);
                }
            }
            (State::Choose, crate::SEARCH) => self.enter(State::Search(0)),
            (State::Choose, crate::MATCH) => self.enter(State::Match),
            (State::Choose, crate::SKIP) => self.enter(State::Command),
            (State::Choose, READ_ADDRESS) => self.enter(State::Address),
            (State::Command, CONVERT) => {
                let raw = self.raw.to_le_bytes();
                (self.memory[0], self.memory[1]) = (raw[0], raw[1]);
                self.waits = self.busy;
                self.enter(State::Busy);
            }
            (State::Command, WRITE_MEMORY) => self.enter(State::Write),
            (State::Command, READ_MEMORY) => self.enter(State::Read),
            (State::Command, READ_POWER) => self.enter(State::Power),
            _ => self.enter(State::Silent),
        }
    }
}

/// Several devices on one line, without any timing.
#[derive(Clone, Debug)]
pub struct Line<const N: usize> {
    pub devices: [Device; N],
    /// Connected to ground.
    pub shorted: bool,
    /// This bit from now on, counted from 1, arrives wrong.
    pub flip: u32,
    /// Bits so far.
    pub slots: u32,
    pub resets: u32,
}

impl<const N: usize> Line<N> {
    pub const fn new(devices: [Device; N]) -> Self {
        Self {
            devices,
            shorted: false,
            flip: 0,
            slots: 0,
            resets: 0,
        }
    }

    /// One slot, in which the master sends this bit. Returns what the line showed.
    pub fn slot(&mut self, sends: bool) -> bool {
        self.slots += 1;
        let mut line = sends && !self.shorted && !self.devices.iter().any(Device::pulls);
        if self.flip > 0 {
            self.flip -= 1;
            line ^= self.flip == 0;
        }
        for device in &mut self.devices {
            device.slot(line);
        }
        line
    }
}

impl<const N: usize> Bus for Line<N> {
    fn reset(&mut self) -> Result<(), Error> {
        self.resets += 1;
        for device in &mut self.devices {
            device.reset();
        }
        match (self.shorted, N) {
            (true, _) => Err(Error::Shorted),
            (_, 0) => Err(Error::NoDevice),
            _ => Ok(()),
        }
    }

    fn exchange(&mut self, bits: u8, count: u8) -> Result<u8, Error> {
        let mut seen = 0;
        for n in 0..count {
            seen |= u8::from(self.slot(bits >> n & 1 != 0)) << n;
        }
        Ok(seen)
    }
}
