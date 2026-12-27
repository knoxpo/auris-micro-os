//! Works out a voltage that is too high for a pin and reaches it through two resistors: one from
//! the voltage to the pin, and one from the pin to ground. Can correct the result with what a
//! multimeter showed on this one board. Uses no heap and no buffer.
//!
//! This is a voltage and not how full a battery is. That needs a model of the battery.
#![no_std]
#![forbid(unsafe_code)]

/// How often [`Scale::measure`] reads the pin.
pub const READINGS: u32 = 16;

/// In millivolts: what a program reported without a calibration, and what was really there.
pub type Point = (u32, u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Voltage {
    pub millivolts: u32,
    /// Corrected with measurements on this board. If not, resistors and ADC can both be several
    /// percent off.
    pub calibrated: bool,
}

/// How the voltage on the pin becomes the one that is wanted.
#[derive(Clone, Copy, Debug)]
pub struct Scale {
    upper_ohms: u32,
    lower_ohms: u32,
    calibration: Option<[Point; 2]>,
}

impl Scale {
    /// The resistor from the voltage to the pin, the one from the pin to ground, and two points of
    /// a calibration, the lower one first. Without resistors, `upper_ohms` is 0 and `lower_ohms` is
    /// anything else.
    ///
    /// # Panics
    /// If `lower_ohms` is 0, or the reported voltages of the calibration do not rise.
    pub const fn new(upper_ohms: u32, lower_ohms: u32, calibration: Option<[Point; 2]>) -> Self {
        assert!(lower_ohms != 0, "no resistor from the pin to ground");
        if let Some([low, high]) = calibration {
            assert!(low.0 < high.0, "the calibration has to rise");
        }
        Self {
            upper_ohms,
            lower_ohms,
            calibration,
        }
    }

    /// Takes the average of several readings of the pin in millivolts. One that fails ends it with
    /// that error, because an average of the others could be wrong.
    pub fn measure<E>(&self, mut read: impl FnMut() -> Result<u16, E>) -> Result<Voltage, E> {
        let mut sum = 0;
        for _ in 0..READINGS {
            sum += u64::from(read()?);
        }
        Ok(self.voltage(sum))
    }

    /// `sum` is that of [`READINGS`] readings in millivolts.
    pub const fn voltage(&self, sum: u64) -> Voltage {
        let (upper, lower) = (self.upper_ohms as u64, self.lower_ohms as u64);
        let below = lower * READINGS as u64;
        let millivolts = (sum * (upper + lower) + below / 2) / below;
        let millivolts = match self.calibration {
            None => millivolts as i64,
            Some([(from, to), (from_high, to_high)]) => {
                let (from, to) = (from as i64, to as i64);
                let (step, wide) = (millivolts as i64 - from, from_high as i64 - from);
                to + (step * (to_high as i64 - to) + wide / 2).div_euclid(wide)
            }
        };
        Voltage {
            millivolts: match millivolts {
                ..0 => 0,
                0..=0xFFFF_FFFF => millivolts as u32,
                _ => u32::MAX,
            },
            calibrated: self.calibration.is_some(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With a pin that always has this voltage.
    fn of(scale: Scale, pin_mv: u16) -> u32 {
        let voltage = scale.measure(|| Ok::<_, ()>(pin_mv)).unwrap();
        assert_eq!(voltage.calibrated, scale.calibration.is_some());
        voltage.millivolts
    }

    #[test]
    fn resistors_multiply_the_voltage() {
        assert_eq!(of(Scale::new(0, 1, None), 1650), 1650);
        assert_eq!(of(Scale::new(100_000, 100_000, None), 1850), 3700);
        assert_eq!(of(Scale::new(200_000, 100_000, None), 1400), 4200);
        // 1334.7, rounded.
        assert_eq!(of(Scale::new(1000, 3000, None), 1001), 1335);
        // 10,000,000 / 47 ohm, by hand: 2200 * 10,000,047 / 47.
        assert_eq!(of(Scale::new(10_000_000, 47, None), 2200), 468_087_306);
    }

    #[test]
    fn a_calibration_gives_its_own_points_and_a_line_between_them() {
        let scale = Scale::new(1000, 1000, Some([(3000, 3060), (4000, 4100)]));
        for (pin, expected) in [(1500, 3060), (2000, 4100), (1750, 3580), (1000, 2020)] {
            assert_eq!(of(scale, pin), expected);
        }
        // Far below both points, never less than nothing.
        let scale = Scale::new(1000, 1000, Some([(3000, 2000), (4000, 4000)]));
        assert_eq!(of(scale, 100), 0);
    }

    #[test]
    fn readings_are_averaged_before_rounding() {
        // 1000 and 1001 in turn are 1000.5 on the pin.
        let mut pin = 1000;
        let read = || {
            pin ^= 1;
            Ok::<_, ()>(pin)
        };
        let scale = Scale::new(1000, 1000, None);
        assert_eq!(scale.measure(read).unwrap().millivolts, 2001);
    }

    #[test]
    fn one_failed_reading_is_an_error_and_no_voltage() {
        for bad in 1..=READINGS {
            let mut count = 0;
            let read = || {
                count += 1;
                if count == bad { Err("no") } else { Ok(1000) }
            };
            let scale = Scale::new(1000, 1000, None);
            assert_eq!(scale.measure(read), Err("no"));
            assert_eq!(count, bad);
        }
    }
}
