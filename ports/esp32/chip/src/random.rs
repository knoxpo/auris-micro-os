//! Random numbers, and whether they really are random.
//!
//! The chip always gives numbers that look random. They only are while a noise source feeds the
//! generator: the radio, or the ADC as [`AdcNoise`] sets it up. Without one, somebody else could
//! work out the numbers. So [`word`] and [`fill`] refuse then.
//!
//! [`noise`] says what is switched on. It cannot see how good the noise is.

/// What feeds the generator now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Noise {
    Off,
    Adc,
    Radio,
}

/// No noise source is on, so there are no random numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoNoise;

/// What the registers say.
#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
struct Hardware {
    generator_on: bool,
    /// The ADC is still set up the way [`AdcNoise`] left it.
    adc_as_set: bool,
    radio_clock_on: bool,
}

/// A source counts only if its owner has started it and the registers agree.
#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
fn judge(started: Noise, hardware: &Hardware) -> Noise {
    let agrees = match started {
        Noise::Off => false,
        Noise::Adc => hardware.adc_as_set,
        Noise::Radio => hardware.radio_clock_on,
    };
    if agrees && hardware.generator_on {
        started
    } else {
        Noise::Off
    }
}

/// Bits of a register that must have a value: address, bits, value.
#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
type Setting = (usize, u32, u32);

/// ADC2 measures the chip's own 1.1 V reference again and again. These belong to the ADC.
#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
const ADC: [Setting; 11] = [
    // Puts the reference on the test input.
    (0x3FF4_80A8, 7 << 29, 2 << 30 | 1 << 29),
    // ADC2 listens to the test input, and the low-power processor starts nothing.
    (0x3FF4_882C, 1 << 4 | 3 << 8, 1 << 4),
    // What to measure: 16 times the same, the test input with 12 bits.
    (0x3FF6_602C, !0, 0xADAD_ADAD),
    (0x3FF6_6030, !0, 0xADAD_ADAD),
    (0x3FF6_6034, !0, 0xADAD_ADAD),
    (0x3FF6_6038, !0, 0xADAD_ADAD),
    // Power on.
    (0x3FF4_880C, 3 << 18, 3 << 18),
    // The fast controller has ADC1 and ADC2, not the low-power one.
    (0x3FF4_8800, 1 << 27, 1 << 27),
    (0x3FF4_8890, 1 << 28, 1 << 28),
    // Waiting times of that controller.
    (0x3FF6_6018, 0xFF << 16 | 0xFF, 10 << 16 | 8),
    // Only ADC2, its clock divided by 4, and the results go to I2S.
    (
        0x3FF6_6010,
        1 << 2 | 3 << 3 | 1 << 5 | 0xFF << 7 | 1 << 25 | 1 << 26,
        1 << 2 | 1 << 5 | 4 << 7 | 1 << 26,
    ),
];

/// I2S0 receives, which makes the ADC measure. The last one starts it.
#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
const I2S: [Setting; 3] = [
    (0x3FF4_F0B0, 0x3F << 6, 20 << 6),
    (0x3FF4_F0A8, 7 << 3 | 1, 7 << 3),
    (0x3FF4_F008, 1 << 5, 1 << 5),
];

#[cfg(target_arch = "xtensa")]
mod registers {
    use core::sync::atomic::{AtomicU8, Ordering::SeqCst};

    use super::{ADC, Hardware, I2S, NoNoise, Noise, Setting, judge};
    use crate::{adc::Claim, cpu, radio, reg};

    const DATA: usize = 0x6003_5144;
    const PERIPHERAL_CLOCK: usize = 0x3FF0_00C0;
    const PERIPHERAL_RESET: usize = 0x3FF0_00C4;
    const I2S0: u32 = 1 << 4;
    const RADIO_CLOCK: usize = 0x3FF0_00CC;
    const GENERATOR_ON: u32 = 1 << 15;
    /// The clocks that Wi-Fi and Bluetooth both need for the analog part of the radio.
    const RADIO_ON: u32 = 0x3C9;

    /// The source that somebody has started, as a number of `Noise`.
    static STARTED: AtomicU8 = AtomicU8::new(Noise::Off as u8);

    fn started() -> Noise {
        const ADC: u8 = Noise::Adc as u8;
        const RADIO: u8 = Noise::Radio as u8;
        match STARTED.load(SeqCst) {
            ADC => Noise::Adc,
            RADIO => Noise::Radio,
            _ => Noise::Off,
        }
    }

    fn change(from: Noise, to: Noise) -> bool {
        STARTED
            .compare_exchange(from as u8, to as u8, SeqCst, SeqCst)
            .is_ok()
    }

    /// # Safety
    /// The caller must own these bits, and nothing else may change the register meanwhile.
    unsafe fn put((address, bits, value): Setting) {
        // SAFETY: promised by the caller.
        unsafe { reg::write(address, reg::read(address) & !bits | value) }
    }

    fn holds(&(address, bits, value): &Setting) -> bool {
        // SAFETY: only used for the settings above and for clocks. Reading those changes nothing.
        unsafe { reg::read(address) & bits == value }
    }

    #[cfg(feature = "pretend-noise")]
    static PRETENDS: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

    /// From now on, [`noise`] says in the emulator that the radio is on. The numbers there are good enough for a
    /// test. A chip ignores this.
    #[cfg(feature = "pretend-noise")]
    pub fn pretend_noise() {
        PRETENDS.store(true, SeqCst);
    }

    /// What feeds the generator now.
    pub fn noise() -> Noise {
        #[cfg(feature = "pretend-noise")]
        if PRETENDS.load(SeqCst) && crate::reset::emulated() {
            return Noise::Radio;
        }
        judge(
            started(),
            &Hardware {
                generator_on: holds(&(RADIO_CLOCK, GENERATOR_ON, GENERATOR_ON)),
                // I2S0 comes last: without its clock, its registers say nothing.
                adc_as_set: ADC.iter().all(holds)
                    && holds(&(PERIPHERAL_CLOCK, I2S0, I2S0))
                    && holds(&(PERIPHERAL_RESET, I2S0, 0))
                    && I2S.iter().all(holds),
                radio_clock_on: holds(&(RADIO_CLOCK, RADIO_ON, RADIO_ON)),
            },
        )
    }

    /// The radio driver calls this once the analog part of the radio is on.
    ///
    /// # Panics
    /// If a source is already on. [`AdcNoise`] has to be dropped before the radio starts, because
    /// the radio needs the ADC too.
    pub fn radio_started() {
        assert!(
            change(Noise::Off, Noise::Radio),
            "a noise source is already on"
        );
    }

    /// The radio driver calls this before it switches the analog part of the radio off, also when
    /// that is only for a while.
    ///
    /// # Panics
    /// If the radio was not on.
    pub fn radio_stopped() {
        assert!(change(Noise::Radio, Noise::Off), "the radio was not on");
    }

    /// Feeds the generator from the ADC while it exists, for random numbers without the radio.
    /// Pins 36 and 39 can see a short pulse when it starts (chip fault 3.11).
    pub struct AdcNoise {
        /// What was in the bits that `ADC` sets.
        before: [u32; ADC.len()],
        _claim: Claim,
    }

    impl AdcNoise {
        /// `None` if a source is already on, if the radio has its power already, or if an
        /// [`Adc`](crate::adc::Adc) exists.
        ///
        /// # Safety
        /// Nothing else may use ADC2 or I2S0 while this exists. The processor must run from
        /// the PLL, as after `clock::set`, because I2S0 needs it.
        pub unsafe fn start() -> Option<Self> {
            let claim = Claim::take()?;
            // It measures with the ADC while it starts, and is the noise source after that.
            if radio::is_on() || !change(Noise::Off, Noise::Adc) {
                return None;
            }
            // SAFETY: the claim gives us ADC1, and the caller ADC2 and I2S0. Other drivers use other
            // bits of the clock and reset registers, so no interrupt may come in between.
            Some(cpu::masked(|| unsafe {
                put((PERIPHERAL_CLOCK, I2S0, I2S0));
                put((PERIPHERAL_RESET, I2S0, I2S0));
                put((PERIPHERAL_RESET, I2S0, 0));
                let before = ADC.map(|(address, bits, _)| reg::read(address) & bits);
                ADC.into_iter().chain(I2S).for_each(|setting| put(setting));
                Self {
                    before,
                    _claim: claim,
                }
            }))
        }
    }

    impl Drop for AdcNoise {
        fn drop(&mut self) {
            // SAFETY: as in `start`. The reset stops I2S0 and clears its settings.
            cpu::masked(|| unsafe {
                put((PERIPHERAL_RESET, I2S0, I2S0));
                put((PERIPHERAL_CLOCK, I2S0, 0));
                put((PERIPHERAL_RESET, I2S0, 0));
                for ((address, bits, _), before) in ADC.into_iter().zip(self.before).rev() {
                    put((address, bits, before));
                }
            });
            change(Noise::Adc, Noise::Off);
        }
    }

    /// Cycles at 240 MHz until the noise has renewed the generator. A slower processor only waits
    /// longer. Upstream reads every 16 cycles of the peripheral clock with the radio. The ADC is
    /// much slower: one bit in about 0.5 us. This leaves 64 us, twice what 64 bits need.
    const RADIO_WAIT: u32 = 16 * 3;
    const ADC_WAIT: u32 = 64 * 240;

    fn after(cycles: u32) -> u32 {
        cpu::wait(cycles);
        // SAFETY: reading this register only takes a number.
        unsafe { reg::read(DATA) }
    }

    /// A random number. Takes about 64 us with [`Noise::Adc`], and less than 1 us with
    /// [`Noise::Radio`].
    pub fn word() -> Result<u32, NoNoise> {
        let source = noise();
        let word = after(match source {
            Noise::Off => return Err(NoNoise),
            Noise::Adc => ADC_WAIT,
            Noise::Radio => RADIO_WAIT,
        });
        // The source may have stopped meanwhile.
        if noise() == source {
            Ok(word)
        } else {
            Err(NoNoise)
        }
    }

    /// Fills `bytes` with random numbers, or with zeros if it fails.
    pub fn fill(bytes: &mut [u8]) -> Result<(), NoNoise> {
        for at in (0..bytes.len()).step_by(4) {
            let Ok(word) = word() else {
                bytes.fill(0);
                return Err(NoNoise);
            };
            let end = bytes.len().min(at + 4);
            bytes[at..end].copy_from_slice(&word.to_le_bytes()[..end - at]);
        }
        Ok(())
    }

    /// A number that may be guessable, with or without a noise source. Good for a random delay,
    /// never for a key.
    pub fn weak_word() -> u32 {
        after(RADIO_WAIT)
    }
}

#[cfg(all(target_arch = "xtensa", feature = "pretend-noise"))]
pub use registers::pretend_noise;
#[cfg(target_arch = "xtensa")]
pub use registers::{AdcNoise, fill, noise, radio_started, radio_stopped, weak_word, word};

#[cfg(test)]
mod tests {
    extern crate std;
    use std::vec::Vec;

    use super::*;

    #[test]
    fn counts_a_source_only_if_the_registers_agree() {
        for bits in 0..8 {
            let hardware = Hardware {
                generator_on: bits & 1 != 0,
                adc_as_set: bits & 2 != 0,
                radio_clock_on: bits & 4 != 0,
            };
            assert_eq!(judge(Noise::Off, &hardware), Noise::Off);
            let adc = if bits & 3 == 3 {
                Noise::Adc
            } else {
                Noise::Off
            };
            assert_eq!(judge(Noise::Adc, &hardware), adc);
            let radio = if bits & 5 == 5 {
                Noise::Radio
            } else {
                Noise::Off
            };
            assert_eq!(judge(Noise::Radio, &hardware), radio);
        }
    }

    /// Otherwise `noise` could never find the ADC as it was set.
    #[test]
    fn settings_fit_their_bits_and_registers() {
        let all: Vec<Setting> = ADC.into_iter().chain(I2S).collect();
        for (n, &(address, bits, value)) in all.iter().enumerate() {
            assert_eq!(value & !bits, 0, "{address:x}");
            assert!(address.is_multiple_of(4));
            assert!(all[..n].iter().all(|other| other.0 != address));
        }
    }
}
