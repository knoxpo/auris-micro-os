//! An I2C device in software: a memory of 64 bytes. The first byte of a write sets the place, and
//! the next ones are stored there. Knows no pins. The host tests of `auris-chip-esp32` use this
//! file too, with a simulated bus.

/// Any that no list reserves.
pub const ADDRESS: u8 = 0x42;
pub const SIZE: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    /// Not addressed. Waits for a start.
    Idle,
    Address,
    Receive,
    Send,
}

pub struct Device {
    state: State,
    /// The last levels.
    clock: bool,
    data: bool,
    /// Whether the device lets the data line go.
    free: bool,
    byte: u8,
    /// Bits of this byte so far. The ninth is the answer.
    bits: u8,
    place: usize,
    place_known: bool,
    pub memory: [u8; SIZE],
    /// Bytes that it still accepts, not counting addresses.
    pub accepts: usize,
    pub starts: u32,
    pub stops: u32,
}

impl Device {
    pub const fn new() -> Self {
        Self {
            state: State::Idle,
            clock: true,
            data: true,
            free: true,
            byte: 0,
            bits: 0,
            place: 0,
            place_known: false,
            memory: [0; SIZE],
            accepts: usize::MAX,
            starts: 0,
            stops: 0,
        }
    }

    /// Must be called with the levels of the lines after each change. Returns whether the device
    /// lets the data line go, or else pulls it low.
    pub fn on_change(&mut self, clock: bool, data: bool) -> bool {
        if clock && self.clock && data != self.data {
            // Data changes only between bits, so this is a start or a stop.
            if data {
                self.stops += 1;
                self.state = State::Idle;
            } else {
                self.starts += 1;
                self.state = State::Address;
            }
            self.bits = 0;
            self.free = true;
        } else if clock && !self.clock {
            self.on_rise(data);
        } else if !clock && self.clock {
            self.on_fall();
        }
        (self.clock, self.data) = (clock, data);
        self.free
    }

    fn on_rise(&mut self, data: bool) {
        self.bits += 1;
        match self.state {
            State::Address | State::Receive if self.bits <= 8 => {
                self.byte = self.byte << 1 | u8::from(data);
            }
            // No answer to a byte that it sent: the master wants no more.
            State::Send if self.bits == 9 && data => self.state = State::Idle,
            _ => {}
        }
    }

    fn on_fall(&mut self) {
        match (self.state, self.bits) {
            (State::Idle, _) | (_, 0) => self.free = true,
            (State::Address | State::Receive, 8) => self.free = !self.accept(),
            (State::Address, 9) => {
                self.bits = 0;
                self.free = true;
                if self.byte & 1 != 0 {
                    self.state = State::Send;
                    self.load();
                } else {
                    self.state = State::Receive;
                    self.place_known = false;
                }
            }
            (State::Receive, 9) => {
                self.bits = 0;
                self.free = true;
            }
            (State::Send, 9) => {
                self.bits = 0;
                self.load();
            }
            (State::Send, 8) => self.free = true,
            (State::Send, _) => self.shift_out(),
            _ => {}
        }
    }

    /// Whether to answer the byte that just came.
    fn accept(&mut self) -> bool {
        let good = if self.state == State::Address {
            self.byte >> 1 == ADDRESS
        } else if self.accepts == 0 {
            false
        } else {
            self.accepts -= 1;
            if self.place_known {
                self.memory[self.place % SIZE] = self.byte;
                self.place += 1;
            } else {
                self.place = usize::from(self.byte);
                self.place_known = true;
            }
            true
        };
        if !good {
            self.state = State::Idle;
        }
        good
    }

    fn load(&mut self) {
        self.byte = self.memory[self.place % SIZE];
        self.place += 1;
        self.shift_out();
    }

    fn shift_out(&mut self) {
        self.free = self.byte & 0x80 != 0;
        self.byte <<= 1;
    }
}
