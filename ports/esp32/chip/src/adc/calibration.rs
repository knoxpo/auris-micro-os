//! From readings to millivolts, with what the factory measured on each chip.

use super::Attenuation;
use crate::efuse::AdcCalibration;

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
    pub fn new(factory: AdcCalibration) -> Self {
        // The points are never equal: the lowest second one is 2241, the highest first one 530.
        if let Some([points, _]) = factory.points {
            let (low, high) = (i32::from(points.at_150_mv), i32::from(points.at_850_mv));
            let steps = high - low;
            return Self {
                source: Source::TwoPoints,
                microvolts: 700_000 * 4096 / steps as u32,
                zero_mv: 850 - (700 * high + steps / 2) / steps,
            };
        }
        Self {
            source: match factory.reference_mv {
                Some(_) => Source::Reference,
                None => Source::Assumed,
            },
            microvolts: 1000 * u32::from(factory.reference_mv.unwrap_or(1100)),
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
    use crate::efuse::TwoPoints;
    use Attenuation::*;

    const ALL: [Attenuation; 4] = [None, Db2_5, Db6, Db11];

    fn with_reference(reference_mv: Option<u16>) -> Calibration {
        Calibration::new(AdcCalibration {
            reference_mv,
            points: Option::None,
        })
    }

    /// Those of ADC2 must not matter, and the points are better than the reference.
    fn with_points(at_150_mv: u16, at_850_mv: u16) -> Calibration {
        let point = |at_150_mv, at_850_mv| TwoPoints {
            at_150_mv,
            at_850_mv,
        };
        Calibration::new(AdcCalibration {
            reference_mv: Some(1200),
            points: Some([point(at_150_mv, at_850_mv), point(421, 3406)]),
        })
    }

    #[test]
    fn says_where_it_comes_from() {
        assert_eq!(with_reference(Some(1107)).source(), Source::Reference);
        assert_eq!(with_reference(Option::None).source(), Source::Assumed);
        assert_eq!(with_points(282, 3269).source(), Source::TwoPoints);
    }

    /// What the factory measured must come out again, for every number that the fuses can hold.
    #[test]
    fn two_points_give_their_own_voltages() {
        for at_150 in (22..=530).step_by(4) {
            for at_850 in (2241..=4285).step_by(20) {
                let calibration = with_points(at_150, at_850);
                let mv = |reading| calibration.millivolts(reading, None);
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
        let calibration = with_reference(Option::None);
        for (attenuation, expected) in ALL.into_iter().zip([557, 718, 992, 1792]) {
            assert_eq!(calibration.millivolts(2048, attenuation), Ok(expected));
        }
        // Readings 282 and 3269 at 150 and 850 mV. So 4096 steps are 959.9 mV, and 0 is 84 mV.
        let calibration = with_points(282, 3269);
        for (attenuation, expected) in ALL.into_iter().zip([564, 722, 993, 1781]) {
            assert_eq!(calibration.millivolts(2048, attenuation), Ok(expected));
        }
    }

    #[test]
    fn voltages_rise_with_the_readings() {
        for calibration in [
            with_reference(Option::None),
            with_reference(Some(995)),
            with_points(282, 3269),
        ] {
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
        let calibration = with_reference(Option::None);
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
