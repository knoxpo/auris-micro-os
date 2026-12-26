//! Pins as plain inputs and outputs, with pulls and edge interrupts.

/// A pin that a program may use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pin(u8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pull {
    None,
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Rising = 1,
    Falling = 2,
    Both = 3,
}

impl Pin {
    /// `None` for a pin that does not exist, or that the flash (6 to 11) or the serial port
    /// (1 and 3) needs. Pins 0, 2, 5, 12 and 15 also decide how the chip starts, so what is wired
    /// to them must not pull them the wrong way at a reset.
    pub const fn new(number: u8) -> Option<Self> {
        match number {
            0 | 2 | 4 | 5 | 12..=19 | 21..=23 | 25..=27 | 32..=39 => Some(Self(number)),
            _ => None,
        }
    }

    pub const fn number(self) -> u8 {
        self.0
    }

    /// Pins 34 to 39 are inputs without pulls.
    pub const fn is_input_only(self) -> bool {
        self.0 >= 34
    }
}

#[cfg(target_arch = "xtensa")]
mod registers {
    use super::{Edge, Pin, Pull};
    use crate::{cpu, reg};

    const GPIO: usize = 0x3FF4_4000;
    // For pins 0 to 31. Those of pins 32 to 39 come 12 bytes later, except where noted.
    const OUT_SET: usize = GPIO + 0x08;
    const OUT_CLEAR: usize = GPIO + 0x0C;
    const ENABLE_SET: usize = GPIO + 0x24;
    const ENABLE_CLEAR: usize = GPIO + 0x28;
    const EDGE_CLEAR: usize = GPIO + 0x4C;
    const IN: [usize; 2] = [GPIO + 0x3C, GPIO + 0x40];
    /// The edges seen on pins that interrupt core 0.
    const EDGES: [usize; 2] = [GPIO + 0x68, GPIO + 0x7C];
    /// One register for each pin.
    const INTERRUPT: usize = GPIO + 0x88;
    const OUT_SOURCE: usize = GPIO + 0x530;

    const EDGE_KIND: u32 = 7 << 7;
    const INTERRUPT_CORE_0: u32 = 1 << 15;
    /// The output is what `OUT_SET` and `ENABLE_SET` say, not a peripheral.
    const PLAIN_OUTPUT: u32 = 0x100;

    const PAD: usize = 0x3FF4_9000;
    /// The offset of each pin's pad register. Pins that `Pin::new` refuses have 0.
    static PAD_OF_PIN: [u8; 40] = [
        0x44, 0, 0x40, 0, 0x48, 0x6C, 0, 0, 0, 0, 0, 0, 0x34, 0x38, 0x30, 0x3C, 0x4C, 0x50, 0x70,
        0x74, 0, 0x7C, 0x80, 0x8C, 0, 0x24, 0x28, 0x2C, 0, 0, 0, 0, 0x1C, 0x20, 0x14, 0x18, 0x04,
        0x08, 0x0C, 0x10,
    ];
    const PLAIN_PIN: u32 = 2 << 12;
    const NORMAL_STRENGTH: u32 = 2 << 10;
    const INPUT_ON: u32 = 1 << 9;
    const PULL_UP: u32 = 1 << 8;
    const PULL_DOWN: u32 = 1 << 7;

    /// Pins that the low-power part of the chip can use too have their pulls there (chip fault
    /// 3.6): the register, and the bit for up. Down is the next bit.
    fn low_power_pull(pin: Pin) -> Option<(usize, u32)> {
        let (offset, up) = match pin.0 {
            4 => (0x94, 27),
            0 => (0x98, 27),
            2 => (0x9C, 27),
            15 => (0xA0, 27),
            13 => (0xA4, 27),
            12 => (0xA8, 27),
            14 => (0xAC, 27),
            27 => (0xB0, 27),
            25 => (0x84, 27),
            26 => (0x88, 27),
            32 => (0x8C, 22),
            33 => (0x8C, 27),
            _ => return None,
        };
        Some((0x3FF4_8400 + offset, up))
    }

    impl Pin {
        const fn bit(self) -> u32 {
            1 << (self.0 % 32)
        }

        /// The register of this pin's group.
        const fn of(self, first: usize) -> usize {
            first + self.0 as usize / 32 * 12
        }

        fn set_pad(self, pull: Pull) {
            let mut pad = PLAIN_PIN | NORMAL_STRENGTH | INPUT_ON;
            // SAFETY: these registers only belong to this pin, except that some share the one
            // for the pull. So no interrupt may come in between.
            cpu::masked(|| unsafe {
                if let Some((register, up)) = low_power_pull(self) {
                    let wanted = match pull {
                        Pull::None => 0,
                        Pull::Up => 1,
                        Pull::Down => 2,
                    };
                    reg::write(register, reg::read(register) & !(3 << up) | wanted << up);
                } else {
                    pad |= match pull {
                        Pull::None => 0,
                        Pull::Up => PULL_UP,
                        Pull::Down => PULL_DOWN,
                    };
                }
                reg::write(PAD + usize::from(PAD_OF_PIN[usize::from(self.0)]), pad);
            });
        }

        /// Makes it an input.
        ///
        /// # Panics
        /// If pins 34 to 39 should pull, which they cannot.
        pub fn input(self, pull: Pull) {
            assert!(
                pull == Pull::None || !self.is_input_only(),
                "pin {} has no pulls",
                self.0
            );
            // SAFETY: only affects this pin.
            unsafe { reg::write(self.of(ENABLE_CLEAR), self.bit()) };
            self.set_pad(pull);
        }

        /// Makes it an output that starts at this level. [`read`](Self::read) then shows what is
        /// really on the pin.
        ///
        /// # Panics
        /// For pins 34 to 39, which are only inputs.
        pub fn output(self, high: bool) {
            assert!(!self.is_input_only(), "pin {} is only an input", self.0);
            self.set(high);
            // SAFETY: only affects this pin.
            unsafe { reg::write(OUT_SOURCE + 4 * usize::from(self.0), PLAIN_OUTPUT) };
            self.set_pad(Pull::None);
            // SAFETY: as above. Last, so that the pin never has a wrong level.
            unsafe { reg::write(self.of(ENABLE_SET), self.bit()) };
        }

        #[inline]
        pub fn set(self, high: bool) {
            let register = if high { OUT_SET } else { OUT_CLEAR };
            // SAFETY: only affects this pin.
            unsafe { reg::write(self.of(register), self.bit()) };
        }

        #[inline]
        pub fn read(self) -> bool {
            // SAFETY: reading changes nothing.
            unsafe { reg::read(IN[usize::from(self.0 / 32)]) & self.bit() != 0 }
        }

        /// Raises `Source::PINS` at each such edge, or no longer.
        ///
        /// # Panics
        /// If another pin of the same group already does. The groups are pins 0 to 31 and 32 to
        /// 39, and one edge interrupt disturbs all others in its group (chip fault 3.14).
        pub fn watch(self, edge: Option<Edge>) {
            let register = |pin: u8| INTERRUPT + 4 * usize::from(pin);
            let group = if self.0 < 32 { 0..32 } else { 32..40 };
            // SAFETY: these registers only set what interrupts.
            cpu::masked(|| unsafe {
                reg::write(register(self.0), 0);
                reg::write(self.of(EDGE_CLEAR), self.bit());
                if let Some(edge) = edge {
                    for other in group {
                        let used = reg::read(register(other)) & EDGE_KIND != 0;
                        assert!(!used, "pin {other} already watches for edges");
                    }
                    reg::write(register(self.0), INTERRUPT_CORE_0 | (edge as u32) << 7);
                }
            });
        }
    }

    /// The pins that saw an edge since the last call, one bit each. The handler of
    /// `Source::PINS` must call this, or it comes again at once.
    #[inline(always)]
    pub fn take_edges() -> u64 {
        // SAFETY: clears exactly the edges that it returns.
        unsafe {
            let (low, high) = (reg::read(EDGES[0]), reg::read(EDGES[1]));
            reg::write(EDGE_CLEAR, low);
            reg::write(EDGE_CLEAR + 12, high);
            u64::from(high) << 32 | u64::from(low)
        }
    }
}

#[cfg(target_arch = "xtensa")]
pub use registers::take_edges;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_pins_that_are_taken_or_missing() {
        for number in [1, 3, 6, 7, 8, 9, 10, 11, 20, 24, 28, 29, 30, 31, 40, 255] {
            assert_eq!(Pin::new(number), None);
        }
        assert_eq!((0..=255).filter_map(Pin::new).count(), 26);
        assert!(Pin::new(34).unwrap().is_input_only());
        assert!(!Pin::new(33).unwrap().is_input_only());
    }
}
