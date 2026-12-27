//! The first analog-to-digital converter, ADC1, on pins 32 to 39. One reading at a time. ADC2
//! belongs to the radio, and nothing here reads it or changes its settings. But the two have one
//! switch for their power. So [`Adc`] turns it on and never off, not even when it is dropped. The
//! radio must not turn it off either while an [`Adc`] exists. The noise source of
//! [`random`](crate::random) changes the settings of both, so it holds the same [`Claim`] as an
//! [`Adc`], and only one of the two can exist at a time.
//!
//! When the converter gets power, pins 36 and 39 read low for about 80 ns, also as digital inputs
//! (chip fault 3.11). So [`Adc`] turns it on once, instead of at every reading, and drops
//! the edges that this causes for `Pin::watch`. An edge that is real and comes in the same few
//! microseconds is lost too. Create the `Adc` before anything relies on these two pins.

mod calibration;
pub use calibration::{Calibration, OutOfRange, Source};

use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

static TAKEN: AtomicBool = AtomicBool::new(false);

/// The right to change the settings of ADC1. There is one at a time, until it is dropped.
#[derive(Debug)]
pub(crate) struct Claim(());

#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
impl Claim {
    /// `None` if something else has it.
    pub(crate) fn take() -> Option<Self> {
        // Not `then_some`: that makes a claim in any case, and dropping it would free the first one.
        (!TAKEN.swap(true, Relaxed)).then(|| Self(()))
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        TAKEN.store(false, Relaxed);
    }
}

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
    use super::{Claim, channel};

    #[test]
    fn one_claim_at_a_time() {
        let first = Claim::take();
        assert!(first.is_some());
        // Being refused must not free the claim of the first.
        for _ in 0..3 {
            assert!(Claim::take().is_none());
        }
        drop(first);
        assert!(Claim::take().is_some());
    }

    #[test]
    fn channels_of_pins() {
        let pins = [36, 37, 38, 39, 32, 33, 34, 35];
        for (expected, pin) in pins.into_iter().enumerate() {
            assert_eq!(channel(pin), Some(expected as u8));
        }
        assert_eq!((0..=255).filter_map(channel).count(), 8);
    }
}
