//! The registers of ADC1. The low-power part of the chip controls it, by software.

use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

use super::{Attenuation, Calibration, Fuses, channel};
use crate::{
    cpu,
    pin::{Pin, Pull, forget_edges, waiting_edges},
    reg, timer,
};

const SENSORS: usize = 0x3FF4_8800;
const READ_CONTROL: usize = SENSORS;
const AMPLIFIER_WAIT: usize = SENSORS + 0x08;
const POWER: usize = SENSORS + 0x0C;
const AMPLIFIER: usize = SENSORS + 0x10;
const WIDTH: usize = SENSORS + 0x2C;
const ATTENUATION: usize = SENSORS + 0x34;
const MEASURE: usize = SENSORS + 0x54;
const HALL: usize = SENSORS + 0x58;

/// In `READ_CONTROL`: 12 bits, who controls it, and that a higher voltage reads as more.
const SAMPLE_12_BITS: u32 = 3 << 16;
const FAST_CONTROLLER: u32 = 1 << 27;
const UPRIGHT: u32 = 1 << 28;
/// In `POWER`: the amplifier always off, the converters off or on.
const POWER_BITS: u32 = 3 << 18 | 3 << 16;
const AMPLIFIER_OFF: u32 = 2 << 16;
const CONVERTERS_OFF: u32 = 2 << 18;
const CONVERTERS_ON: u32 = 3 << 18;
/// In `HALL`: only software turns the Hall sensor on, which shares pins 36 and 39. So it stays off.
const HALL_BY_SOFTWARE: u32 = 3 << 26;
/// In `MEASURE`.
const DONE: u32 = 1 << 16;
const START: u32 = 1 << 17;
const BY_SOFTWARE: u32 = 1 << 31 | 1 << 18;
const FIRST_CHANNEL: u32 = 19;

/// A reading takes some 10 microseconds.
const LIMIT_US: u64 = 1_000;
/// The pins of chip fault 3.11.
const DISTURBED: u64 = 1 << 36 | 1 << 39;

static TAKEN: AtomicBool = AtomicBool::new(false);

/// The converter gave no result. It has no power, or something else changed its settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoResult;

/// A pin that the ADC may read.
#[derive(Debug)]
pub struct Input {
    channel: u8,
}

/// The converter. Dropping it takes its power away.
pub struct Adc {
    calibration: Calibration,
}

/// # Safety
/// `address` must be a register where changing these bits is right now.
unsafe fn change(address: usize, clear: u32, set: u32) {
    // SAFETY: promised by the caller.
    unsafe { reg::write(address, reg::read(address) & !clear | set) };
}

impl Adc {
    /// Gives the converter power, or returns `None` if another [`Adc`] exists.
    pub fn new() -> Option<Self> {
        if TAKEN.swap(true, Relaxed) {
            return None;
        }
        // SAFETY: `TAKEN` makes this the only user of ADC1. Others share some registers, so only
        // its own bits change, and nothing may come in between.
        cpu::masked(|| unsafe {
            change(WIDTH, 0, 3);
            change(READ_CONTROL, FAST_CONTROLLER, SAMPLE_12_BITS | UPRIGHT);
            // The amplifier in front of the converter is not used: no steps and shortest waits.
            change(AMPLIFIER, 0xFFF0, 0);
            reg::write(AMPLIFIER_WAIT, 1 << 16 | 1);
            change(HALL, 0, HALL_BY_SOFTWARE);
            reg::write(MEASURE, BY_SOFTWARE);

            let real = waiting_edges(DISTURBED);
            change(
                POWER,
                POWER_BITS | 0xFFFF,
                AMPLIFIER_OFF | CONVERTERS_ON | 1,
            );
            reg::read(POWER);
            // 2 microseconds, much longer than the disturbance.
            cpu::wait(480);
            forget_edges(DISTURBED & !real);
        });
        Some(Self {
            calibration: Calibration::new(Fuses::read()),
        })
    }

    /// Makes an analog input of a pin, or returns `None` if it is not one of 32 to 39. For normal
    /// use without a pull. It stays with the ADC until `Pin::input` or `Pin::output`.
    ///
    /// # Panics
    /// If pins 34 to 39 should pull, which they cannot.
    pub fn input(&self, pin: Pin, pull: Pull) -> Option<Input> {
        let channel = channel(pin.number())?;
        pin.analog(pull);
        Some(Input { channel })
    }

    /// Reads once, 0 to 4095. Takes some 10 microseconds and waits in a loop.
    pub fn read(&mut self, input: &Input, attenuation: Attenuation) -> Result<u16, NoResult> {
        let place = 2 * u32::from(input.channel);
        let measure = BY_SOFTWARE | 1 << (FIRST_CHANNEL + u32::from(input.channel));
        // SAFETY: only this `Adc` uses these two registers.
        unsafe {
            change(ATTENUATION, 3 << place, (attenuation as u32) << place);
            reg::write(MEASURE, measure);
            reg::write(MEASURE, measure | START);
            let end = timer::now() + LIMIT_US;
            loop {
                // First the time, in case this thread was interrupted for long.
                let late = timer::now() > end;
                let state = reg::read(MEASURE);
                if state & DONE != 0 {
                    return Ok(state as u16 & 0xFFF);
                }
                if late {
                    return Err(NoResult);
                }
            }
        }
    }

    /// What turns readings into millivolts on this chip.
    pub const fn calibration(&self) -> &Calibration {
        &self.calibration
    }
}

impl Drop for Adc {
    fn drop(&mut self) {
        // SAFETY: as in `new`.
        cpu::masked(|| unsafe { change(POWER, POWER_BITS, AMPLIFIER_OFF | CONVERTERS_OFF) });
        TAKEN.store(false, Relaxed);
    }
}
