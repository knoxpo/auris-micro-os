//! From readings to millivolts, with what the factory measured on each chip.

use super::Attenuation;

/// The fuse words that hold the calibration. The registers only show them, and nothing here can
/// write a fuse.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fuses {
    /// Word 3 of block 0.
    pub block0_word3: u32,
    /// Word 4 of block 0.
    pub block0_word4: u32,
    /// Word 3 of block 3.
    pub block3_word3: u32,
}

impl Fuses {
    /// The only place that reads them. A general fuse reader can replace it.
    #[cfg(target_arch = "xtensa")]
    pub fn read() -> Self {
        use crate::reg;
        const FUSES: usize = 0x3FF5_A000;
        // SAFETY: reading these registers changes nothing. They only show the fuses.
        unsafe {
            Self {
                block0_word3: reg::read(FUSES + 0x0C),
                block0_word4: reg::read(FUSES + 0x10),
                block3_word3: reg::read(FUSES + 0x84),
            }
        }
    }

    /// The readings that the factory got at 150 and 850 mV without attenuation.
    fn two_points(self) -> Option<(i32, i32)> {
        let low = self.block3_word3 & 0x7F;
        let high = self.block3_word3 >> 7 & 0x1FF;
        let valid = self.block0_word3 >> 14 & 1 != 0 && low != 0 && high != 0;
        // Two's complement with 7 and 9 bits, in steps of 4.
        let signed = |value: u32, bits: u32| (value << (32 - bits)) as i32 >> (32 - bits);
        valid.then(|| (278 + 4 * signed(low, 7), 3265 + 4 * signed(high, 9)))
    }

    /// The chip's own reference voltage in mV.
    fn reference(self) -> Option<i32> {
        let bits = self.block0_word4 >> 8 & 0x1F;
        // One bit for the sign and four for the size, in steps of 7 mV.
        let size = 7 * (bits & 0xF) as i32;
        (bits != 0).then(|| 1100 + if bits & 0x10 != 0 { -size } else { size })
    }
}

/// Where a calibration comes from, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Two voltages, measured on this chip.
    TwoPoints,
    /// The reference voltage, measured on this chip.
    Reference,
    /// Nothing was measured. The reference is between 1000 and 1200 mV, and 1100 is assumed, so
    /// readings can be 10 % off.
    Assumed,
}

/// The voltage cannot be told from this reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutOfRange {
    Low,
    High,
}

/// The highest reading.
const FULL: u16 = 4095;
/// With 11 dB, readings are proportional to the voltage only up to here.
const LINEAR_11_DB: u16 = 2880;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Calibration {
    source: Source,
    /// What 4096 steps are without attenuation.
    microvolts: u32,
    /// The voltage at reading 0, without attenuation.
    zero_mv: i32,
}

impl Calibration {
    pub fn new(fuses: Fuses) -> Self {
        // The points are never equal: the lowest second one is 2241, the highest first one 530.
        if let Some((low, high)) = fuses.two_points() {
            let steps = high - low;
            return Self {
                source: Source::TwoPoints,
                microvolts: 700_000 * 4096 / steps as u32,
                zero_mv: 850 - (700 * high + steps / 2) / steps,
            };
        }
        let reference = fuses.reference();
        Self {
            source: match reference {
                Some(_) => Source::Reference,
                None => Source::Assumed,
            },
            microvolts: 1000 * reference.unwrap_or(1100) as u32,
            zero_mv: 0,
        }
    }

    pub const fn source(&self) -> Source {
        self.source
    }

    /// The voltage for a reading, or an error where the converter cannot tell. With 11 dB that is
    /// everything above reading 2880, about 2.2 to 2.7 V depending on the chip.
    pub fn millivolts(&self, reading: u16, attenuation: Attenuation) -> Result<u16, OutOfRange> {
        let highest = match attenuation {
            Attenuation::Db11 => LINEAR_11_DB,
            _ => FULL - 1,
        };
        if reading == 0 {
            return Err(OutOfRange::Low);
        }
        if reading > highest {
            return Err(OutOfRange::High);
        }
        // How much more voltage each step is with this attenuation, in 1/10,000, and the voltage
        // that has to be added. Espressif measured these on many chips.
        let (scales, offsets) = match self.source {
            Source::TwoPoints => ([9_995, 13_271, 18_370, 34_227], [0, 1, 27, 54]),
            _ => ([8_763, 11_633, 16_095, 29_999], [75, 78, 107, 142]),
        };
        let index = attenuation as usize;
        let microvolts =
            u64::from(self.microvolts) * u64::from(reading) * scales[index] / (4096 * 10_000);
        let millivolts = (microvolts as i32 + 500) / 1000 + self.zero_mv + offsets[index];
        u16::try_from(millivolts).map_err(|_| OutOfRange::Low)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Attenuation::*;

    const ALL: [Attenuation; 4] = [None, Db2_5, Db6, Db11];

    fn with_reference(bits: u32) -> Calibration {
        Calibration::new(Fuses {
            block0_word4: bits << 8,
            ..Fuses::default()
        })
    }

    fn with_points(low: u32, high: u32) -> Calibration {
        Calibration::new(Fuses {
            block0_word3: 1 << 14,
            block3_word3: high << 7 | low,
            ..Fuses::default()
        })
    }

    #[test]
    fn reads_the_reference() {
        let reference = |bits| with_reference(bits).microvolts / 1000;
        assert_eq!(reference(0b0_0001), 1107);
        assert_eq!(reference(0b0_1111), 1205);
        assert_eq!(reference(0b1_0001), 1093);
        assert_eq!(reference(0b1_1111), 995);
        assert_eq!(with_reference(5).source(), Source::Reference);
        // Empty fuses, and other bits in the same word.
        assert_eq!(with_reference(0).source(), Source::Assumed);
        let others = Fuses {
            block0_word4: !(0x1F << 8),
            ..Fuses::default()
        };
        assert_eq!(Calibration::new(others), with_reference(0));
    }

    #[test]
    fn reads_the_two_points() {
        let points = |low: u32, high: u32| {
            let fuses = Fuses {
                block0_word3: 1 << 14,
                block3_word3: 0xFFFF_0000 | high << 7 | low,
                ..Fuses::default()
            };
            fuses.two_points()
        };
        assert_eq!(points(1, 1), Some((282, 3269)));
        assert_eq!(points(0x3F, 0xFF), Some((530, 4285)));
        assert_eq!(points(0x7F, 0x1FF), Some((274, 3261)));
        assert_eq!(points(0x40, 0x100), Some((22, 2241)));
        assert_eq!(points(0, 1), Option::None);
        assert_eq!(points(1, 0), Option::None);
        // Without the mark in block 0, block 3 can hold anything.
        let unmarked = Fuses {
            block0_word3: !(1 << 14),
            block3_word3: 0x81,
            ..Fuses::default()
        };
        assert_eq!(Calibration::new(unmarked).source(), Source::Assumed);
    }

    /// What the factory measured must come out again.
    #[test]
    fn two_points_give_their_own_voltages() {
        for low in 1..0x80 {
            for high in (1..0x200).step_by(5) {
                let calibration = with_points(low, high);
                assert_eq!(calibration.source(), Source::TwoPoints);
                let fuses = Fuses {
                    block0_word3: 1 << 14,
                    block3_word3: high << 7 | low,
                    ..Fuses::default()
                };
                let (at_150, at_850) = fuses.two_points().unwrap();
                let mv = |reading: i32| calibration.millivolts(reading as u16, None);
                assert!(mv(at_150).unwrap().abs_diff(150) <= 1);
                if at_850 < 4095 {
                    assert!(mv(at_850).unwrap().abs_diff(850) <= 1);
                }
            }
        }
    }

    /// Worked out by hand: reference * reading / 4096 * scale + offset.
    #[test]
    fn known_voltages() {
        let calibration = with_reference(0);
        for (attenuation, expected) in ALL.into_iter().zip([557, 718, 992, 1792]) {
            assert_eq!(calibration.millivolts(2048, attenuation), Ok(expected));
        }
        // Readings 282 and 3269 at 150 and 850 mV. So 4096 steps are 959.9 mV, and 0 is 84 mV.
        let calibration = with_points(1, 1);
        for (attenuation, expected) in ALL.into_iter().zip([564, 722, 993, 1781]) {
            assert_eq!(calibration.millivolts(2048, attenuation), Ok(expected));
        }
    }

    #[test]
    fn voltages_rise_with_the_readings() {
        for calibration in [with_reference(0), with_reference(0x1F), with_points(1, 1)] {
            for attenuation in ALL {
                let mut last = calibration.millivolts(1, attenuation).unwrap();
                for reading in 1..4095 {
                    let Ok(now) = calibration.millivolts(reading, attenuation) else {
                        assert!(attenuation == Db11 && reading > 2880);
                        continue;
                    };
                    assert!(now >= last && now - last < 5);
                    last = now;
                }
            }
        }
    }

    #[test]
    fn says_when_it_cannot_tell() {
        let calibration = with_reference(0);
        for attenuation in ALL {
            assert_eq!(calibration.millivolts(0, attenuation), Err(OutOfRange::Low));
            for reading in [4095, u16::MAX] {
                let voltage = calibration.millivolts(reading, attenuation);
                assert_eq!(voltage, Err(OutOfRange::High));
            }
        }
        assert!(calibration.millivolts(2880, Db11).is_ok());
        assert_eq!(calibration.millivolts(2881, Db11), Err(OutOfRange::High));
    }
}
