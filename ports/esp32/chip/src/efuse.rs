//! What the factory wrote into the chip's fuses: its address, and how its ADC measures. The chip
//! copies the fuses into registers at each reset, and this module only reads those. It never
//! burns a fuse. The revision is in [`reset`](crate::reset).

use core::fmt;

#[cfg(target_arch = "xtensa")]
use crate::reg;

/// The first words of block 0 and block 3. Blocks 1 and 2 can hold keys, so nothing reads them.
#[cfg(target_arch = "xtensa")]
const BLOCK0: usize = 0x3FF5_A000;
#[cfg(target_arch = "xtensa")]
const BLOCK3: usize = 0x3FF5_A078;

#[cfg(target_arch = "xtensa")]
fn word(block: usize, number: usize) -> u32 {
    // SAFETY: both blocks have at least the words that this module asks for, and reading them
    // changes nothing.
    unsafe { reg::read(block + 4 * number) }
}

/// A device address, in the order in which it is written: the first byte names the maker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Address(pub [u8; 6]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadAddress {
    /// The fuses are empty. The checksum of an empty address would be right.
    Missing,
    Checksum {
        stored: u8,
        computed: u8,
    },
}

impl Address {
    /// The address for Bluetooth. Espressif reserves four addresses for each ESP32, which differ
    /// in the last byte, and by its convention the third is for Bluetooth.
    pub const fn bluetooth(self) -> Self {
        let mut bytes = self.0;
        bytes[5] = bytes[5].wrapping_add(2);
        Self(bytes)
    }
}

/// As espflash prints it, such as `94:b9:7e:5a:6e:58`.
impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [first, rest @ ..] = self.0;
        write!(f, "{first:02x}")?;
        rest.iter().try_for_each(|byte| write!(f, ":{byte:02x}"))
    }
}

/// The factory address of this chip. espflash reports the same one.
#[cfg(target_arch = "xtensa")]
pub fn address() -> Result<Address, BadAddress> {
    decode_address(word(BLOCK0, 1), word(BLOCK0, 2))
}

/// The last byte of the address is the lowest one of `fuses1`. The checksum follows the first two.
#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
fn decode_address(fuses1: u32, fuses2: u32) -> Result<Address, BadAddress> {
    let [b2, b3, b4, b5] = fuses1.to_be_bytes();
    let [_, stored, b0, b1] = fuses2.to_be_bytes();
    let bytes = [b0, b1, b2, b3, b4, b5];
    let computed = checksum(&bytes);
    if bytes == [0; 6] {
        Err(BadAddress::Missing)
    } else if stored != computed {
        Err(BadAddress::Checksum { stored, computed })
    } else {
        Ok(Address(bytes))
    }
}

/// CRC-8 with the polynomial 0x31, lowest bit first, starting at 0.
fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |sum, byte| {
        (0..8).fold(sum ^ byte, |sum, _| {
            sum >> 1 ^ if sum & 1 == 1 { 0x8C } else { 0 }
        })
    })
}

/// Whether this chip may use Bluetooth. The factory switches it off in some variants.
#[cfg(target_arch = "xtensa")]
pub fn has_bluetooth() -> bool {
    decode_bluetooth(word(BLOCK0, 3))
}

#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
fn decode_bluetooth(fuses3: u32) -> bool {
    fuses3 >> 1 & 1 == 0
}

/// Whether this chip has core 1. The factory switches it off in some variants.
#[cfg(all(target_arch = "xtensa", feature = "second-core"))]
pub fn has_second_core() -> bool {
    decode_second_core(word(BLOCK0, 3))
}

#[cfg_attr(
    not(all(target_arch = "xtensa", feature = "second-core")),
    allow(dead_code)
)]
fn decode_second_core(fuses3: u32) -> bool {
    fuses3 & 1 == 0
}

/// How the ADCs of this chip measure. Chips have one of the two, both or none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdcCalibration {
    /// The reference voltage in millivolts. It should be 1100, but differs from chip to chip.
    pub reference_mv: Option<u16>,
    /// What ADC1 and ADC2 read at two known voltages.
    pub points: Option<[TwoPoints; 2]>,
}

/// 12-bit readings without attenuation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TwoPoints {
    pub at_150_mv: u16,
    pub at_850_mv: u16,
}

#[cfg(target_arch = "xtensa")]
pub fn adc_calibration() -> AdcCalibration {
    decode_adc(word(BLOCK0, 3), word(BLOCK0, 4), word(BLOCK3, 3))
}

#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
fn decode_adc(fuses3: u32, fuses4: u32, block3: u32) -> AdcCalibration {
    // Steps of 7 mV. Bit 4 is the sign, and the others are the size.
    let reference = fuses4 >> 8 & 0x1F;
    let steps = (reference & 0xF) as i32;
    let steps = if reference & 0x10 == 0 { steps } else { -steps };

    // Steps of 4 from a usual reading, as two's complement of 7 and 9 bits.
    let point = |shift: u32, bits: u32, usual: i32| {
        let field = block3 >> shift & ((1 << bits) - 1);
        let steps = (field << (32 - bits)) as i32 >> (32 - bits);
        (field != 0).then_some((usual + 4 * steps) as u16)
    };
    let points = |shift, low, high| {
        Some(TwoPoints {
            at_150_mv: point(shift, 7, low)?,
            at_850_mv: point(shift + 7, 9, high)?,
        })
    };
    // Without this bit, block 3 belongs to whoever sold the chip.
    let has_points = fuses3 >> 14 & 1 == 1;
    AdcCalibration {
        // An empty field may also mean exactly 1100 mV. Nothing tells the two apart.
        reference_mv: (reference != 0).then_some((1100 + 7 * steps) as u16),
        points: has_points
            .then(|| Some([points(0, 278, 3265)?, points(16, 421, 3406)?]))
            .flatten(),
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::string::ToString;

    use super::*;

    /// The example in the documentation of Espressif's espefuse, with its checksum.
    const EXAMPLE: (u32, u32) = (0x7E5A_6E58, 0x00E2_94B9);

    #[test]
    fn checksum_is_the_usual_one() {
        // The value that every description of this CRC gives.
        assert_eq!(checksum(b"123456789"), 0xA1);
    }

    #[test]
    fn decodes_the_address() {
        let address = decode_address(EXAMPLE.0, EXAMPLE.1).unwrap();
        assert_eq!(address, Address([0x94, 0xB9, 0x7E, 0x5A, 0x6E, 0x58]));
        assert_eq!(address.to_string(), "94:b9:7e:5a:6e:58");
        assert_eq!(address.bluetooth().to_string(), "94:b9:7e:5a:6e:5a");
        // The top byte of the second word is not part of it.
        assert_eq!(
            decode_address(EXAMPLE.0, EXAMPLE.1 | 0xFF << 24),
            Ok(address)
        );
        assert_eq!(Address([0, 1, 2, 3, 4, 0xFF]).bluetooth().0[4..], [4, 1]);
    }

    #[test]
    fn refuses_every_flipped_bit() {
        for bit in 0..56 {
            let fuses = u64::from(EXAMPLE.1) << 32 | u64::from(EXAMPLE.0);
            let fuses = fuses ^ 1 << bit;
            let got = decode_address(fuses as u32, (fuses >> 32) as u32);
            assert!(matches!(got, Err(BadAddress::Checksum { .. })), "bit {bit}");
        }
    }

    #[test]
    fn refuses_an_empty_address() {
        assert_eq!(decode_address(0, 0), Err(BadAddress::Missing));
        assert_eq!(decode_address(0, 0xFF << 16), Err(BadAddress::Missing));
    }

    #[test]
    fn decodes_second_core() {
        assert!(decode_second_core(!1));
        assert!(!decode_second_core(1));
    }

    #[test]
    fn decodes_bluetooth() {
        assert!(decode_bluetooth(!(1 << 1)));
        assert!(!decode_bluetooth(1 << 1));
    }

    #[test]
    fn decodes_the_reference_voltage() {
        let reference = |field: u32| decode_adc(0, field << 8, 0).reference_mv;
        assert_eq!(reference(0), None);
        assert_eq!(reference(1), Some(1107));
        assert_eq!(reference(0xF), Some(1205));
        assert_eq!(reference(0x11), Some(1093));
        assert_eq!(reference(0x1F), Some(995));
        // All other bits set must not matter.
        assert_eq!(decode_adc(0, !(0x1F << 8), 0).reference_mv, None);
    }

    #[test]
    fn decodes_the_two_points() {
        let points = |fuses3: u32, fields: [u32; 4]| {
            let [low1, high1, low2, high2] = fields;
            decode_adc(fuses3, 0, high2 << 23 | low2 << 16 | high1 << 7 | low1).points
        };
        let two = |at_150_mv, at_850_mv| TwoPoints {
            at_150_mv,
            at_850_mv,
        };
        let marked = 1 << 14;
        assert_eq!(
            points(marked, [1, 2, 3, 4]),
            Some([two(282, 3273), two(433, 3422)])
        );
        // -1 and -2, then the largest and the smallest numbers.
        assert_eq!(
            points(marked, [0x7F, 0x1FF, 0x7E, 0x1FE]),
            Some([two(274, 3261), two(413, 3398)])
        );
        assert_eq!(
            points(marked, [0x3F, 0xFF, 0x40, 0x100]),
            Some([two(530, 4285), two(165, 2382)])
        );
        assert_eq!(points(!marked, [1, 2, 3, 4]), None);
        for empty in 0..4 {
            let mut fields = [1; 4];
            fields[empty] = 0;
            assert_eq!(points(marked, fields), None);
        }
    }
}
