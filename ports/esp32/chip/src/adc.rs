//! The first analog-to-digital converter, ADC1, on pins 32 to 39. One reading at a time. ADC2
//! belongs to the radio, and nothing here reads it or changes its settings. But the two have one
//! switch for their power. So [`Adc`] turns it on and never off, not even when it is dropped. The
//! radio, and random numbers from ADC2, must not turn it off either while an [`Adc`] exists.
//!
//! When the converter gets power, pins 36 and 39 read low for about 80 ns, also as digital inputs
//! (chip fault 3.11). So [`Adc`] turns it on once, instead of at every reading, and drops
//! the edges that this causes for `Pin::watch`. An edge that is real and comes in the same few
//! microseconds is lost too. Create the `Adc` before anything relies on these two pins.

mod calibration;
pub use calibration::{Calibration, Fuses, OutOfRange, Source};

/// Weakens the voltage before the converter, so that it can read higher ones. The limits are
/// roughly what Espressif recommends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attenuation {
    /// 0.10 to 0.95 V.
    None = 0,
    /// 0.10 to 1.25 V.
    Db2_5 = 1,
    /// 0.15 to 1.75 V.
    Db6 = 2,
    /// 0.15 to about 2.2 V here. Above that the converter is not linear, see
    /// [`Calibration::millivolts`].
    Db11 = 3,
}

/// The channel of a pin, or `None` if ADC1 does not have it.
pub const fn channel(pin: u8) -> Option<u8> {
    match pin {
        36..=39 => Some(pin - 36),
        32..=35 => Some(pin - 28),
        _ => None,
    }
}

#[cfg(target_arch = "xtensa")]
mod registers;
#[cfg(target_arch = "xtensa")]
pub use registers::{Adc, Input, NoResult};

#[cfg(test)]
mod tests {
    use super::channel;

    #[test]
    fn channels_of_pins() {
        let pins = [36, 37, 38, 39, 32, 33, 34, 35];
        for (expected, pin) in pins.into_iter().enumerate() {
            assert_eq!(channel(pin), Some(expected as u8));
        }
        assert_eq!((0..=255).filter_map(channel).count(), 8);
    }
}
