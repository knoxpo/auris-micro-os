//! PWM with the high-speed half of the LED PWM controller: eight outputs, and four timers that set
//! their frequencies.
//!
//! A timer counts from 0 to its number of steps, again and again. An output goes high when a period
//! starts and low after as many steps as its duty. A new duty counts from the next period on, so no
//! pulse is cut in two. Only a duty of 0 works at once.
//!
//! **This goes beyond what the manual promises.** The hardware takes a new duty as a fade of one step,
//! and the manual does not support a second one before the first has ended (section 28.2.3, Notes).
//! That happens whenever the duty changes twice within two periods, which is up to 200 ms. The trait of
//! `embedded-hal` has no way to wait for it. Measured on an ESP32 of revision 3.1:
//!
//! - From the write to the next period, a second duty just replaces the first.
//! - In the period after that, the fade is still on. A second duty is lost then, for good.
//! - If `DUTY_START` is cleared before the new duty and set after it, that ends the fade, and the new
//!   duty counts from the next period on, whenever it comes. So this driver does that, and
//!   `pulse-test` checks it.
//!
//! The clock of 80 MHz is divided by a number with a fraction of 8 bits. The chip gets the fraction by
//! making some steps one cycle longer than others, so an edge can come up to 12.5 ns early or late.
//!
//! Source: ESP32 Technical Reference Manual 5.9, table 6.9-1 and chapter 28.

use core::ops::RangeInclusive;

use crate::block::Block;

#[cfg(test)]
mod tests;

pub const BASE: usize = 0x3FF5_9000;
/// How many pins can have PWM at once.
pub const OUTPUTS: u8 = 8;
/// How many different frequencies they can have together.
pub const TIMERS: u8 = 4;
pub const FREQUENCIES_HZ: RangeInclusive<u32> = 10..=40_000;

/// The number of this output in the GPIO matrix.
///
/// # Panics
/// If there is no such output.
pub const fn signal(output: u8) -> u32 {
    assert!(output < OUTPUTS, "the chip has no such PWM output");
    71 + output as u32
}

/// The clock of the timers.
const CLOCK_HZ: u64 = 80_000_000;
/// `embedded-hal` counts the steps with 16 bits, and the last one is one more than the timer has.
const MOST_BITS: u32 = 15;
/// The divider as the hardware takes it, with 8 bits behind the point. It has 10 before it.
const DIVIDERS: RangeInclusive<u64> = 1 << 8..=0x3_FFFF;

/// How a timer gets a frequency.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    divider: u32,
    bits: u32,
}

impl Timing {
    /// With as many steps as fit. The real frequency is at most 0.2 % beside the wanted one, because
    /// the divider has steps of 1/256. `None` outside of [`FREQUENCIES_HZ`].
    pub const fn new(frequency_hz: u32) -> Option<Self> {
        if frequency_hz < *FREQUENCIES_HZ.start() || frequency_hz > *FREQUENCIES_HZ.end() {
            return None;
        }
        let mut bits = MOST_BITS;
        loop {
            let ticks = (frequency_hz as u64) << bits;
            let divider = (CLOCK_HZ * 256 + ticks / 2) / ticks;
            if divider > *DIVIDERS.end() {
                return None;
            }
            if divider >= *DIVIDERS.start() {
                return Some(Self {
                    divider: divider as u32,
                    bits,
                });
            }
            bits -= 1;
        }
    }

    /// Of a whole period. A duty of as many steps is always on.
    pub const fn steps(self) -> u16 {
        1 << self.bits
    }

    /// What the hardware really does, in thousandths of 1 Hz.
    pub const fn millihertz(self) -> u32 {
        let ticks = (self.divider as u64) << self.bits;
        ((CLOCK_HZ * 256 * 1000 + ticks / 2) / ticks) as u32
    }

    /// The register of a timer that runs with it, from the 80 MHz clock.
    const fn register(self) -> u32 {
        1 << 25 | self.divider << 5 | self.bits
    }
}

const TIMER_RESET: u32 = 1 << 24;
const fn timer_config(timer: u8) -> usize {
    0x140 + 8 * timer as usize
}

const OUTPUT_ON: u32 = 1 << 2;
/// Takes over the duty with the next period: one step of a fade, which changes nothing.
const TAKE_OVER: u32 = 1 << 31 | 1 << 30 | 1 << 20 | 1 << 10;
const fn output_config(output: u8) -> usize {
    0x14 * output as usize
}
/// Relative to [`output_config`].
const START_STEP: usize = 0x04;
const DUTY: usize = 0x08;
const FADE: usize = 0x0C;

/// Which timer each output has, plus 1, in 4 bits for each. Returns that with the new output, and
/// whether nobody had the timer before. `None` if the output is taken.
fn claim(users: u32, output: u8, timer: u8) -> Option<(u32, bool)> {
    let own = |output: u8| users >> (4 * output) & 0xF;
    if own(output) != 0 {
        return None;
    }
    let mine = u32::from(timer) + 1;
    let first = (0..OUTPUTS).all(|other| own(other) != mine);
    Some((users | mine << (4 * output), first))
}

/// One output of the block.
struct Channel<B> {
    block: B,
    output: u8,
    timer: u8,
    timing: Timing,
}

impl<B: Block> Channel<B> {
    /// Starts the timer if nobody had it. The output stays off. `false` if the timer runs with
    /// another frequency.
    fn start(&mut self, first: bool) -> bool {
        let at = timer_config(self.timer);
        let wanted = self.timing.register();
        if first {
            self.block.write(at, wanted | TIMER_RESET);
            self.block.write(at, wanted);
        } else if self.block.read(at) != wanted {
            return false;
        }
        self.block.write(output_config(self.output) + START_STEP, 0);
        self.set(0);
        true
    }

    fn set(&mut self, duty: u16) {
        let at = output_config(self.output);
        let duty = duty.min(self.timing.steps());
        // With as many steps as the timer has, the output never finds its end, and stays high.
        // With 0 steps, start and end would come together, and the manual does not say what
        // happens then. So the output is turned off instead, and that is low.
        self.block.write(at + FADE, 0);
        self.block.write(at + DUTY, u32::from(duty.max(1)) << 4);
        self.block.write(at + FADE, TAKE_OVER);
        let on = if duty == 0 { 0 } else { OUTPUT_ON };
        self.block.write(at, on | u32::from(self.timer));
    }
}

#[cfg(target_arch = "xtensa")]
mod registers {
    use core::{
        convert::Infallible,
        fmt,
        sync::atomic::{AtomicU32, Ordering::Relaxed},
    };

    use embedded_hal::pwm::{ErrorType, SetDutyCycle};

    use super::{BASE, Channel, TIMERS, Timing, claim, signal};
    use crate::{
        block::Real,
        cpu,
        peripheral::{Peripheral, share},
        pin::{INVERTED, Pin},
    };

    static USERS: AtomicU32 = AtomicU32::new(0);

    /// A pin with PWM. It is off at first, after a drop and after a panic.
    pub struct Pwm {
        channel: Channel<Real>,
        pin: Pin,
        active_low: bool,
    }

    impl Pwm {
        /// `output` is one of [`OUTPUTS`](super::OUTPUTS). Those with the same `timer`, one of
        /// [`TIMERS`], have the same frequency. With `active_low`, on means a low pin.
        ///
        /// # Panics
        /// If the output is taken, if the timer runs with another frequency, if the frequency is
        /// none of [`FREQUENCIES_HZ`](super::FREQUENCIES_HZ), and for a pin that is only an input.
        pub fn new(pin: Pin, output: u8, timer: u8, frequency_hz: u32, active_low: bool) -> Self {
            let signal = signal(output) | if active_low { INVERTED } else { 0 };
            assert!(timer < TIMERS, "the chip has no such PWM timer");
            let timing = Timing::new(frequency_hz).expect("PWM cannot have this frequency");
            share(Peripheral::Ledc, || {});
            let mut channel = Channel {
                // SAFETY: the clock is on, and `USERS` gives this output to nobody else, and the
                // timer to nobody who wants another frequency.
                block: unsafe { Real::new(BASE) },
                output,
                timer,
                timing,
            };
            let started = cpu::masked(|| {
                let (users, first) = claim(USERS.load(Relaxed), output, timer)?;
                channel.start(first).then(|| USERS.store(users, Relaxed))
            });
            assert!(
                started.is_some(),
                "the PWM output is taken, or its timer has another frequency"
            );
            // Last, so that the pin never has a wrong level.
            pin.output_from(signal, active_low);
            Self {
                channel,
                pin,
                active_low,
            }
        }

        pub const fn timing(&self) -> Timing {
            self.channel.timing
        }
    }

    /// Whether a pin has PWM now, with a duty above 0. In light sleep its clock stops, and the pin would stay at the
    /// level that it happens to have.
    #[cfg(feature = "light-sleep")]
    pub fn any_on() -> bool {
        let users = USERS.load(Relaxed);
        (0..super::OUTPUTS)
            .filter(|output| users >> (4 * output) & 0xF != 0)
            // SAFETY: the clock is on, because somebody has this output, and reading changes nothing.
            .any(|output| unsafe {
                crate::reg::read(BASE + super::output_config(output)) & super::OUTPUT_ON != 0
            })
    }

    impl Drop for Pwm {
        fn drop(&mut self) {
            self.pin.end_output(self.active_low);
            self.channel.set(0);
            let own = 0xF << (4 * self.channel.output);
            USERS.fetch_and(!own, Relaxed);
        }
    }

    impl fmt::Debug for Pwm {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.debug_tuple("Pwm").field(&self.pin).finish()
        }
    }

    impl ErrorType for Pwm {
        type Error = Infallible;
    }

    impl SetDutyCycle for Pwm {
        fn max_duty_cycle(&self) -> u16 {
            self.channel.timing.steps()
        }

        /// More than the maximum is the maximum.
        fn set_duty_cycle(&mut self, duty: u16) -> Result<(), Infallible> {
            self.channel.set(duty);
            Ok(())
        }
    }
}
#[cfg(target_arch = "xtensa")]
pub use registers::Pwm;
#[cfg(all(target_arch = "xtensa", feature = "light-sleep"))]
pub use registers::any_on;
