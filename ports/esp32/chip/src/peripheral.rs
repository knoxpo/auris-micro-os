//! Who owns which peripheral, with its bit in the clock and reset registers and its interrupt.
//!
//! The drivers of UART, SPI, PWM and RMT take their clock and reset from here, so that no two of
//! them can have one peripheral, and none can touch one that belongs to the system. `i2c` and
//! `random` are older and change their own bits, which are in the [`TABLE`] too.
//!
//! Source: ESP32 Technical Reference Manual 5.9, registers 12.19 and 12.20 for the bits, and the
//! table of peripheral interrupts in chapter 9 for the sources.

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use crate::{block::Block, interrupt::Source};

/// A peripheral that a driver can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Peripheral {
    Uart1,
    Uart2,
    Spi2,
    Spi3,
    /// PWM. All outputs share it, so [`share`] is the way to it.
    Ledc,
    /// Pulse capture and 1-Wire share it, so [`share`] is the way to it.
    Rmt,
    /// It sends bits without a pause, see `bits`.
    I2s1,
}

/// Who may change a bit of the clock and reset registers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// The flash, the console, the timers and the fuses. It stays on, and nothing here resets it.
    System,
    /// Only the driver in this module of the crate changes it.
    Module(&'static str),
    /// One at a time, with a [`Claim`].
    Claimed(Peripheral),
    /// Several users at once, with [`share`].
    Shared(Peripheral),
    /// No driver yet.
    Nobody,
}

/// Name in the manual, its bit in both registers, and its owner. Bits 0, 3 and 25 to 31 are
/// reserved. The radio has its clocks in another register.
pub const TABLE: [(&str, u32, Owner); 23] = [
    ("SPI01", 1, Owner::System),
    ("UART", 2, Owner::System),
    ("I2S0", 4, Owner::Module("random")),
    ("UART1", 5, Owner::Claimed(Peripheral::Uart1)),
    ("SPI2", 6, Owner::Claimed(Peripheral::Spi2)),
    ("I2C_EXT0", 7, Owner::Module("i2c")),
    ("UHCI0", 8, Owner::Nobody),
    ("RMT", 9, Owner::Shared(Peripheral::Rmt)),
    ("PCNT", 10, Owner::Nobody),
    ("LEDC", 11, Owner::Shared(Peripheral::Ledc)),
    ("UHCI1", 12, Owner::Nobody),
    ("TIMERGROUP", 13, Owner::System),
    ("EFUSE", 14, Owner::System),
    ("TIMERGROUP1", 15, Owner::System),
    ("SPI3", 16, Owner::Claimed(Peripheral::Spi3)),
    ("PWM0", 17, Owner::Nobody),
    ("I2C_EXT1", 18, Owner::Module("i2c")),
    ("TWAI", 19, Owner::Nobody),
    ("PWM1", 20, Owner::Nobody),
    ("I2S1", 21, Owner::Claimed(Peripheral::I2s1)),
    ("SPI_DMA", 22, Owner::Nobody),
    ("UART2", 23, Owner::Claimed(Peripheral::Uart2)),
    // The buffers of all three UARTs, so also those of the console. A driver only makes sure that
    // it is on. A reset would lose what the console holds.
    ("UART_MEM", 24, Owner::System),
];

impl Peripheral {
    /// Its bit in the clock and reset registers.
    pub const fn bit(self) -> u32 {
        match self {
            Self::Uart1 => 5,
            Self::Spi2 => 6,
            Self::Rmt => 9,
            Self::Ledc => 11,
            Self::Spi3 => 16,
            Self::I2s1 => 21,
            Self::Uart2 => 23,
        }
    }

    /// `None` for PWM, which needs no interrupt.
    pub const fn source(self) -> Option<Source> {
        match self {
            Self::Uart1 => Some(Source::UART[0]),
            Self::Uart2 => Some(Source::UART[1]),
            Self::Spi2 => Some(Source::SPI[0]),
            Self::Spi3 => Some(Source::SPI[1]),
            Self::Rmt => Some(Source::RMT),
            Self::I2s1 => Some(Source::I2S1),
            Self::Ledc => None,
        }
    }

    /// Turns its clock on or off and leaves its registers as after power-on. Changes only its own bits,
    /// and leaves the memory of the UARTs on.
    fn restart(self, system: &mut impl Block, on: bool) {
        let gate = 1 << self.bit();
        let with = match self {
            Self::Uart1 | Self::Uart2 => UART_MEMORY,
            _ => 0,
        };
        let (clear, set) = if on { (0, gate | with) } else { (gate, with) };
        system.change(CLOCKS, clear, set);
        system.change(RESETS, 0, gate);
        system.change(RESETS, gate, 0);
        // Both writes have arrived once this returns.
        system.read(RESETS);
    }
}

/// The peripheral with these two registers.
#[cfg(target_arch = "xtensa")]
const SYSTEM: usize = 0x3FF0_0000;
const CLOCKS: usize = 0xC0;
const RESETS: usize = 0xC4;
const UART_MEMORY: u32 = 1 << 24;

/// Which of up to 32 parts of something have a user.
pub(crate) struct Taken(AtomicU32);

impl Taken {
    pub const fn new() -> Self {
        Self(AtomicU32::new(0))
    }

    /// Whether nobody had this part. Now somebody has it.
    pub fn take(&self, part: u32) -> bool {
        self.0.fetch_or(1 << part, Relaxed) & 1 << part == 0
    }

    #[cfg(feature = "sleep")]
    pub fn has(&self, part: u32) -> bool {
        self.0.load(Relaxed) & 1 << part != 0
    }

    /// Nobody has this part any more.
    pub fn free(&self, part: u32) {
        self.0.fetch_and(!(1 << part), Relaxed);
    }
}

#[cfg(target_arch = "xtensa")]
mod registers {
    use super::{Peripheral, SYSTEM, Taken};
    use crate::{block::Real, cpu};

    /// By their bits.
    static TAKEN: Taken = Taken::new();

    fn restart(peripheral: Peripheral, on: bool) {
        // SAFETY: this block is always on. Its registers are shared, and `Peripheral::restart` only
        // uses `change` for them.
        peripheral.restart(&mut unsafe { Real::new(SYSTEM) }, on);
    }

    /// Whether a driver has it now, so that its clock is on.
    #[cfg(feature = "sleep")]
    pub(crate) fn is_taken(peripheral: Peripheral) -> bool {
        TAKEN.has(peripheral.bit())
    }

    /// A peripheral that belongs to one driver while this exists. Dropping it stops its clock.
    #[derive(Debug)]
    pub struct Claim(Peripheral);

    impl Claim {
        /// Starts its clock and resets it. `None` if somebody has it already.
        pub fn take(peripheral: Peripheral) -> Option<Self> {
            TAKEN.take(peripheral.bit()).then(|| {
                restart(peripheral, true);
                Self(peripheral)
            })
        }

        pub const fn peripheral(&self) -> Peripheral {
            self.0
        }

        /// Resets it again: for a driver that had to connect its pins first, or whose peripheral hangs.
        /// The clock runs after this.
        pub(crate) fn restart(&self) {
            restart(self.0, true);
        }
    }

    impl Drop for Claim {
        fn drop(&mut self) {
            restart(self.0, false);
            TAKEN.free(self.0.bit());
        }
    }

    /// Starts and resets the peripheral at the first call, and does nothing later. It is never
    /// stopped again, because others may use another part of it. After this, [`Claim::take`]
    /// refuses it. `set_up` runs once, after the reset, with interrupts masked.
    pub fn share(peripheral: Peripheral, set_up: impl FnOnce()) {
        cpu::masked(|| {
            if TAKEN.take(peripheral.bit()) {
                restart(peripheral, true);
                set_up();
            }
        });
    }
}

#[cfg(all(target_arch = "xtensa", feature = "sleep"))]
pub(crate) use registers::is_taken;
#[cfg(target_arch = "xtensa")]
pub use registers::{Claim, share};

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Peripheral; 7] = [
        Peripheral::Uart1,
        Peripheral::Uart2,
        Peripheral::Spi2,
        Peripheral::Spi3,
        Peripheral::Ledc,
        Peripheral::Rmt,
        Peripheral::I2s1,
    ];

    #[test]
    fn every_bit_has_one_owner() {
        let mut seen = 0u32;
        for (name, bit, _) in TABLE {
            assert_eq!(seen & 1 << bit, 0, "{name}");
            seen |= 1 << bit;
        }
        assert_eq!(seen, 0x01FF_FFF6);
    }

    #[test]
    fn each_peripheral_is_once_in_the_table() {
        for peripheral in ALL {
            let rows = TABLE.iter().filter(|(_, _, owner)| {
                *owner == Owner::Claimed(peripheral) || *owner == Owner::Shared(peripheral)
            });
            let bits: std::vec::Vec<_> = rows.map(|(_, bit, _)| *bit).collect();
            assert_eq!(bits, [peripheral.bit()], "{peripheral:?}");
        }
    }

    #[test]
    fn no_two_have_one_interrupt() {
        let sources: std::vec::Vec<_> = ALL.iter().filter_map(|p| p.source()).collect();
        for (n, source) in sources.iter().enumerate() {
            assert!(!sources[..n].contains(source));
            assert!(!Source::I2C.contains(source) && *source != Source::SERIAL);
        }
    }

    /// The two registers, clocks first.
    struct System([u32; 2]);

    impl Block for System {
        fn read(&self, offset: usize) -> u32 {
            self.0[(offset - CLOCKS) / 4]
        }
        fn write(&mut self, _: usize, _: u32) {
            unreachable!("others share these registers")
        }
        fn change(&mut self, offset: usize, clear: u32, set: u32) {
            let register = &mut self.0[(offset - CLOCKS) / 4];
            *register = *register & !clear | set;
        }
    }

    /// Whatever the others have, a start, a reset and an end change nothing of theirs.
    #[test]
    fn a_reset_disturbs_nobody_else() {
        for peripheral in ALL {
            let own = 1 << peripheral.bit();
            for others in [0, 0xAAAA_AAAA, 0x5555_5555, u32::MAX].map(|bits| bits & !own) {
                // Another one can be held in reset too, and stays there.
                let mut system = System([others | UART_MEMORY, others]);
                for (on, clock) in [(true, own), (true, own), (false, 0)] {
                    peripheral.restart(&mut system, on);
                    let expected = [others | UART_MEMORY | clock, others];
                    assert_eq!(system.0, expected, "{peripheral:?}");
                }
            }
        }
        // Only the UARTs need their memory.
        for peripheral in ALL {
            let mut system = System([0, 0]);
            peripheral.restart(&mut system, false);
            let is_uart = matches!(peripheral, Peripheral::Uart1 | Peripheral::Uart2);
            assert_eq!(system.0, [if is_uart { UART_MEMORY } else { 0 }, 0]);
        }
    }

    #[test]
    fn a_second_user_is_refused_until_the_first_ends() {
        let taken = Taken::new();
        for part in [0, 5, 31] {
            assert!(taken.take(part));
            assert!(!taken.take(part));
        }
        taken.free(5);
        assert!(!taken.take(0) && !taken.take(31));
        assert!(taken.take(5) && !taken.take(5));
    }
}
