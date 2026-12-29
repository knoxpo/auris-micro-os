//! Continuous rising-edge counters. Unlike RMT capture, a read never pauses the input.
//! ESP32 Technical Reference Manual 5.9, chapters 4 (GPIO matrix) and 23 (PCNT).

use crate::block::Block;

const LIMIT: u32 = 32_767;
const CTRL: usize = 0xb0;
const RAW: usize = 0x80;
const CLEAR: usize = 0x8c;
const SIGNAL: [u32; 8] = [39, 43, 47, 51, 55, 71, 75, 79];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CounterError {
    /// Several counter wraps may have been lost between observations.
    Lost,
}

fn configure(hw: &mut impl Block, unit: usize) {
    let reset = 1 << (2 * unit);
    hw.change(CTRL, 0, reset);
    // CH0 increments on rising edges. Reject levels shorter than 800 APB clocks
    // (10 us). Enable only the high limit event, which resets the count to zero.
    hw.write(unit * 12, (1 << 18) | (1 << 12) | (1 << 10) | 800);
    hw.write(unit * 12 + 8, LIMIT);
    hw.write(CLEAR, 1 << unit);
    hw.change(CTRL, reset | (reset << 1), 0);
}

#[derive(Clone, Copy, Debug, Default)]
struct Reading {
    at: u64,
    last: u32,
    total: u64,
}

impl Reading {
    fn sample(&mut self, hw: &mut impl Block, unit: usize, now: u64) -> Result<u64, CounterError> {
        let offset = 0x60 + 4 * unit;
        let mut count = hw.read(offset) & 0xffff;
        // A wrap between reading the count and checking the flag belongs to
        // this snapshot. Read again after acknowledging that unit alone.
        let wrapped = hw.read(RAW) & (1 << unit) != 0;
        if wrapped {
            hw.write(CLEAR, 1 << unit);
            count = hw.read(offset) & 0xffff;
        }
        // At 10 us per level, at most 25,001 edges can arrive in 500 ms.
        // A single event bit cannot distinguish multiple wraps after a long gap.
        if count >= LIMIT || (wrapped && now.wrapping_sub(self.at) > 500_000) {
            return Err(CounterError::Lost);
        }
        let delta = (count + if wrapped { LIMIT } else { 0 })
            .checked_sub(self.last)
            .ok_or(CounterError::Lost)?;
        self.total = self
            .total
            .checked_add(delta.into())
            .ok_or(CounterError::Lost)?;
        self.last = count;
        self.at = now;
        Ok(self.total)
    }
}

#[cfg(target_arch = "xtensa")]
mod hardware {
    use super::*;
    use crate::{
        block::Real,
        cpu,
        peripheral::{self, Peripheral, Taken},
        pin::{Pin, Pull},
        timer,
    };
    use core::cell::Cell;

    static UNITS: Taken = Taken::new();
    const BASE: usize = 0x3ff5_7000;

    /// A board-owned PCNT unit. Poll at least twice a second. A lost count
    /// stays invalid until the counter is reinitialized.
    #[derive(Debug)]
    pub struct PulseCounter {
        unit: usize,
        reading: Cell<Option<Reading>>,
    }

    impl PulseCounter {
        #[doc(hidden)]
        pub fn new(pin: Pin, unit: u8) -> Self {
            assert!(
                unit < 8 && UNITS.take(unit.into()),
                "invalid or busy pulse counter"
            );
            peripheral::share(Peripheral::Pcnt, || {});
            let unit = usize::from(unit);
            pin.input(Pull::None);
            pin.feed(SIGNAL[unit]);
            // SAFETY: the shared PCNT clock is enabled. Only this owner writes
            // the unit. CTRL uses masked read-modify-write, CLEAR is write-one.
            configure(&mut unsafe { Real::new(BASE) }, unit);
            Self {
                unit,
                reading: Cell::new(Some(Reading {
                    at: timer::now(),
                    ..Reading::default()
                })),
            }
        }

        pub fn count(&self) -> Result<u64, CounterError> {
            let mut reading = self.reading.take().ok_or(CounterError::Lost)?;
            // SAFETY: the unit remains reserved and the clock stays enabled.
            let mut hw = unsafe { Real::new(BASE) };
            let total = cpu::masked(|| reading.sample(&mut hw, self.unit, timer::now()))?;
            self.reading.set(Some(reading));
            Ok(total)
        }
    }

    impl Drop for PulseCounter {
        fn drop(&mut self) {
            // SAFETY: stop only our unit while it is reserved.
            unsafe { Real::new(BASE) }.change(CTRL, 0, 1 << (2 * self.unit));
            UNITS.free(self.unit as u32);
        }
    }
}

#[cfg(target_arch = "xtensa")]
pub use hardware::PulseCounter;

#[cfg(test)]
mod tests {
    use super::*;
    struct Mock([u32; 45]);
    impl Block for Mock {
        fn read(&self, offset: usize) -> u32 {
            self.0[offset / 4]
        }
        fn write(&mut self, offset: usize, value: u32) {
            if offset == CLEAR {
                self.0[RAW / 4] &= !value;
            }
            self.0[offset / 4] = value;
        }
        fn change(&mut self, offset: usize, clear: u32, set: u32) {
            self.write(offset, self.read(offset) & !clear | set)
        }
    }

    #[test]
    fn a_snapshot_never_resets_other_channels() {
        let mut hw = Mock([0; 45]);
        hw.write(CTRL, 0xffff);
        configure(&mut hw, 7);
        assert_eq!(hw.read(CTRL), 0x3fff);
        let mut r = Reading::default();
        hw.write(0x7c, LIMIT - 2);
        assert_eq!(r.sample(&mut hw, 7, 2_000_000), Ok(32_765));
        hw.write(0x7c, 3);
        hw.write(RAW, 0x81);
        assert_eq!(r.sample(&mut hw, 7, 2_001_000), Ok(32_770));
        assert_eq!(hw.read(RAW), 1);
        assert_eq!(r.sample(&mut hw, 7, 2_002_000), Ok(32_770));
        hw.write(RAW, 0x80);
        assert_eq!(r.sample(&mut hw, 7, 3_002_000), Err(CounterError::Lost));
    }
}
