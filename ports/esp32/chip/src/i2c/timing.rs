//! What the controller must count for a frequency, in cycles of the 80 MHz peripheral clock.

use super::{Config, ConfigError, FREQUENCIES_HZ};

const CLOCK_HZ: u32 = 80_000_000;
/// Shorter pulses on the lines are ignored: 7 cycles, 88 ns. The most that the controller can do.
pub const FILTER: u32 = 7;
/// The controller sees a rising clock this much later, and only then counts the high time.
const HIGH_DELAY: u32 = FILTER + 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    /// The register for the low time of the clock.
    pub low: u32,
    /// The register for the high time of the clock.
    pub high: u32,
    /// From the falling clock to new data.
    pub hold: u32,
    /// From the rising clock to reading the data.
    pub sample: u32,
    /// For everything around start and stop.
    pub edge: u32,
    /// How long one bit may take before the controller gives up.
    pub limit: u32,
    /// Half a clock period, for clocking by hand.
    pub half_us: u32,
    /// One byte with its answer, without stretching.
    pub byte_us: u32,
    pub stretch_us: u32,
}

impl Timing {
    /// The clock is low for 55 % of the time, because at 400 kHz devices need 1.3 us low but only
    /// 0.6 us high.
    pub fn new(config: Config) -> Result<Self, ConfigError> {
        let Config {
            frequency_hz,
            stretch_us,
        } = config;
        if !FREQUENCIES_HZ.contains(&frequency_hz) {
            return Err(ConfigError::Frequency);
        }
        let period = CLOCK_HZ.div_ceil(frequency_hz);
        let low = (period * 55).div_ceil(100);
        let high = period - low;
        let limit = stretch_us
            .checked_mul(CLOCK_HZ / 1_000_000)
            .and_then(|stretch| stretch.checked_add(period))
            .filter(|&limit| stretch_us > 0 && limit < 1 << 20)
            .ok_or(ConfigError::Stretch)?;
        Ok(Self {
            low: low - 1,
            high: high - HIGH_DELAY,
            hold: (low / 4).min(0x3FF),
            sample: (high / 2).min(0x3FF),
            edge: low.min(0x3FF),
            limit,
            half_us: 500_000u32.div_ceil(frequency_hz),
            byte_us: 9_000_000u32.div_ceil(frequency_hz),
            stretch_us,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timing(frequency_hz: u32, stretch_us: u32) -> Result<Timing, ConfigError> {
        Timing::new(Config {
            frequency_hz,
            stretch_us,
        })
    }

    #[test]
    fn known_frequencies() {
        let standard = timing(100_000, 10_000).unwrap();
        assert_eq!((standard.low, standard.high), (439, 347));
        assert_eq!(standard.limit, 800_800);
        assert_eq!((standard.half_us, standard.byte_us), (5, 90));
        let fast = timing(400_000, 1_000).unwrap();
        assert_eq!((fast.low, fast.high), (109, 77));
    }

    /// The limits of the I2C specification, in cycles of 12.5 ns.
    #[test]
    fn every_frequency_keeps_the_times_that_devices_need() {
        for frequency_hz in (10_000..=400_000).step_by(37) {
            let t = timing(frequency_hz, 10_000).unwrap();
            let (low, high) = (t.low + 1, t.high + HIGH_DELAY);
            assert!(u64::from(low + high) * u64::from(frequency_hz) >= u64::from(CLOCK_HZ));
            let slow = frequency_hz <= 100_000;
            // Low 4.7 or 1.3 us, high 4.0 or 0.6 us, around start and stop 4.7 or 1.3 us.
            assert!(low >= if slow { 376 } else { 104 });
            assert!(high >= if slow { 320 } else { 48 });
            assert!(t.edge >= if slow { 376 } else { 104 });
            // New data is there at least 250 or 100 ns before the clock rises.
            assert!(low - t.hold >= if slow { 20 } else { 8 });
            assert!(t.sample > FILTER && t.sample < high);
            // What the registers can hold.
            assert!(t.low < 1 << 14 && t.high < 1 << 14 && t.limit < 1 << 20);
            assert!(t.hold < 1 << 10 && t.sample < 1 << 10 && t.edge < 1 << 10);
        }
    }

    #[test]
    fn refuses_what_the_controller_cannot_do() {
        for frequency_hz in [0, 9_999, 400_001, u32::MAX] {
            assert_eq!(timing(frequency_hz, 1_000), Err(ConfigError::Frequency));
        }
        for stretch_us in [0, 13_100, u32::MAX] {
            assert_eq!(timing(100_000, stretch_us), Err(ConfigError::Stretch));
        }
        assert!(timing(100_000, 13_000).is_ok());
        assert!(timing(10_000, 13_000).is_ok());
    }
}
