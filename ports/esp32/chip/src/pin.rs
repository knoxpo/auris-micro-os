//! Pins as plain inputs and outputs, with pulls and edge interrupts. [`Input`] and [`Output`]
//! offer the same to drivers that take the `embedded-hal` traits.

/// A pin that a program may use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pin(u8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pull {
    None,
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Rising = 1,
    Falling = 2,
    Both = 3,
}

impl Pin {
    /// `None` for a pin that does not exist, or that the flash (6 to 11) or the serial port
    /// (1 and 3) needs. Pins 0, 2, 5, 12 and 15 also decide how the chip starts, so what is wired
    /// to them must not pull them the wrong way at a reset.
    pub const fn new(number: u8) -> Option<Self> {
        match number {
            0 | 2 | 4 | 5 | 12..=19 | 21..=23 | 25..=27 | 32..=39 => Some(Self(number)),
            _ => None,
        }
    }

    pub const fn number(self) -> u8 {
        self.0
    }

    /// Pins 34 to 39 are inputs without pulls.
    pub const fn is_input_only(self) -> bool {
        self.0 >= 34
    }
}

#[cfg(target_arch = "xtensa")]
mod registers {
    use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

    use super::{Edge, Pin, Pull};
    use crate::{cpu, reg};

    const GPIO: usize = 0x3FF4_4000;
    // For pins 0 to 31. Those of pins 32 to 39 come 12 bytes later, except where noted.
    const OUT: usize = GPIO + 0x04;
    const OUT_SET: usize = GPIO + 0x08;
    const OUT_CLEAR: usize = GPIO + 0x0C;
    const ENABLE_SET: usize = GPIO + 0x24;
    const ENABLE_CLEAR: usize = GPIO + 0x28;
    const EDGE_CLEAR: usize = GPIO + 0x4C;
    const IN: [usize; 2] = [GPIO + 0x3C, GPIO + 0x40];
    /// The edges seen on pins that interrupt core 0.
    const EDGES: [usize; 2] = [GPIO + 0x68, GPIO + 0x7C];
    /// One register for each pin: its interrupt, and whether it is an open drain.
    const INTERRUPT: usize = GPIO + 0x88;
    /// One register for each signal that a peripheral takes from a pin.
    const IN_SOURCE: usize = GPIO + 0x130;
    const OUT_SOURCE: usize = GPIO + 0x530;

    const OPEN_DRAIN: u32 = 1 << 2;
    const EDGE_KIND: u32 = 7 << 7;
    const INTERRUPT_CORE_0: u32 = 1 << 15;
    /// The output is what `OUT_SET` and `ENABLE_SET` say, not a peripheral.
    const PLAIN_OUTPUT: u32 = 0x100;
    /// The signal comes from a pin, not from the one pin that is wired to the peripheral.
    const FROM_PIN: u32 = 1 << 7;

    const PAD: usize = 0x3FF4_9000;
    /// The offset of each pin's pad register. Pins that `Pin::new` refuses have 0.
    static PAD_OF_PIN: [u8; 40] = [
        0x44, 0, 0x40, 0, 0x48, 0x6C, 0, 0, 0, 0, 0, 0, 0x34, 0x38, 0x30, 0x3C, 0x4C, 0x50, 0x70,
        0x74, 0, 0x7C, 0x80, 0x8C, 0, 0x24, 0x28, 0x2C, 0, 0, 0, 0, 0x1C, 0x20, 0x14, 0x18, 0x04,
        0x08, 0x0C, 0x10,
    ];
    const PLAIN_PIN: u32 = 2 << 12;
    const NORMAL_STRENGTH: u32 = 2 << 10;
    const INPUT_ON: u32 = 1 << 9;
    const PULL_UP: u32 = 1 << 8;
    const PULL_DOWN: u32 = 1 << 7;

    /// Pins that the low-power part of the chip can use too have their pulls there (chip fault
    /// 3.6): the register, and the bit for up. Down is the next bit.
    fn low_power_pull(pin: Pin) -> Option<(usize, u32)> {
        let (offset, up) = match pin.0 {
            4 => (0x94, 27),
            0 => (0x98, 27),
            2 => (0x9C, 27),
            15 => (0xA0, 27),
            13 => (0xA4, 27),
            12 => (0xA8, 27),
            14 => (0xAC, 27),
            27 => (0xB0, 27),
            25 => (0x84, 27),
            26 => (0x88, 27),
            32 => (0x8C, 22),
            33 => (0x8C, 27),
            _ => return None,
        };
        Some((0x3FF4_8400 + offset, up))
    }

    /// Pins 32 to 39 can also belong to the low-power part of the chip, and the ADC only gets them
    /// there: the register, the bit that hands the pin over, and the bit for its digital input.
    fn low_power_select(pin: Pin) -> Option<(usize, u32, u32)> {
        let (offset, select, input) = match pin.0 {
            32 => (0x8C, 17, 5),
            33 => (0x8C, 18, 11),
            34 => (0x80, 29, 23),
            35 => (0x80, 28, 18),
            36 => (0x7C, 27, 19),
            37 => (0x7C, 26, 14),
            38 => (0x7C, 25, 9),
            39 => (0x7C, 24, 4),
            _ => return None,
        };
        Some((0x3FF4_8400 + offset, 1 << select, 1 << input))
    }

    /// Pins that are an `Output` with this level when it is off, first low and then high. One bit
    /// for each pin, in two groups of 32.
    static OFF: [[AtomicU32; 2]; 2] = [const { [const { AtomicU32::new(0) }; 2] }; 2];

    pub fn outputs_off() {
        for (level, groups) in OFF.iter().enumerate() {
            for (group, pins) in groups.iter().enumerate() {
                set_all(group, pins.load(Relaxed), level == 1);
            }
        }
    }

    impl Pin {
        /// From now on, [`outputs_off`] sets this pin to that level.
        pub(super) fn remember_off(self, high: bool) {
            OFF[usize::from(high)][usize::from(self.0 / 32)].fetch_or(self.bit(), Relaxed);
        }

        /// Every other set-up of the pin calls this, so that [`outputs_off`] leaves it alone.
        fn forget_off(self) {
            for groups in &OFF {
                groups[usize::from(self.0 / 32)].fetch_and(!self.bit(), Relaxed);
            }
        }

        const fn bit(self) -> u32 {
            1 << (self.0 % 32)
        }

        /// The register of this pin's group.
        const fn of(self, first: usize) -> usize {
            first + self.0 as usize / 32 * 12
        }

        fn set_pad(self, pull: Pull, analog: bool) {
            let mut pad = PLAIN_PIN | NORMAL_STRENGTH;
            if !analog {
                pad |= INPUT_ON;
            }
            // SAFETY: these registers only belong to this pin, except that some share the one
            // for the pull. So no interrupt may come in between.
            cpu::masked(|| unsafe {
                if let Some((register, select, input)) = low_power_select(self) {
                    let others = reg::read(register) & !(select | input);
                    reg::write(register, others | if analog { select } else { 0 });
                }
                if let Some((register, up)) = low_power_pull(self) {
                    let wanted = match pull {
                        Pull::None => 0,
                        Pull::Up => 1,
                        Pull::Down => 2,
                    };
                    reg::write(register, reg::read(register) & !(3 << up) | wanted << up);
                } else {
                    pad |= match pull {
                        Pull::None => 0,
                        Pull::Up => PULL_UP,
                        Pull::Down => PULL_DOWN,
                    };
                }
                reg::write(PAD + usize::from(PAD_OF_PIN[usize::from(self.0)]), pad);
            });
        }

        fn set_open_drain(self, on: bool) {
            let register = INTERRUPT + 4 * usize::from(self.0);
            // SAFETY: only affects this pin, and leaves its interrupt as it is.
            cpu::masked(|| unsafe {
                let others = reg::read(register) & !OPEN_DRAIN;
                reg::write(register, others | if on { OPEN_DRAIN } else { 0 });
            });
        }

        fn check_pull(self, pull: Pull) {
            assert!(
                pull == Pull::None || !self.is_input_only(),
                "pin {} has no pulls",
                self.0
            );
        }

        /// Makes it an input.
        ///
        /// # Panics
        /// If pins 34 to 39 should pull, which they cannot.
        pub fn input(self, pull: Pull) {
            self.check_pull(pull);
            self.forget_off();
            // SAFETY: only affects this pin.
            unsafe { reg::write(self.of(ENABLE_CLEAR), self.bit()) };
            self.set_pad(pull, false);
        }

        /// Hands it to the ADC. [`input`](Self::input) and [`output`](Self::output) take it back.
        ///
        /// # Panics
        /// For pins that ADC1 does not have, and as [`input`](Self::input) does.
        pub(crate) fn analog(self, pull: Pull) {
            assert!(
                low_power_select(self).is_some(),
                "pin {} is not on ADC1",
                self.0
            );
            self.check_pull(pull);
            self.forget_off();
            // SAFETY: only affects this pin.
            unsafe { reg::write(self.of(ENABLE_CLEAR), self.bit()) };
            self.set_pad(pull, true);
        }

        /// Changes only the pull of a digital pin. What drives the pin stays.
        ///
        /// # Panics
        /// As [`input`](Self::input) does.
        pub fn set_pull(self, pull: Pull) {
            self.check_pull(pull);
            self.set_pad(pull, false);
        }

        /// Makes it an output that starts at this level. [`read`](Self::read) then shows what is
        /// really on the pin.
        ///
        /// # Panics
        /// For pins 34 to 39, which are only inputs.
        pub fn output(self, high: bool) {
            self.start_output(high, false, Pull::None);
        }

        /// Makes it an output that pulls the pin low for `false`, and lets go of it for `true`.
        ///
        /// # Panics
        /// As [`output`](Self::output) does.
        pub fn open_drain(self, high: bool, pull: Pull) {
            self.start_output(high, true, pull);
        }

        fn start_output(self, high: bool, open_drain: bool, pull: Pull) {
            assert!(!self.is_input_only(), "pin {} is only an input", self.0);
            self.forget_off();
            self.set(high);
            self.set_open_drain(open_drain);
            self.leave_peripheral();
            self.set_pad(pull, false);
            // SAFETY: as above. Last, so that the pin never has a wrong level.
            unsafe { reg::write(self.of(ENABLE_SET), self.bit()) };
        }

        /// An output that shows this signal of a peripheral from now on.
        #[inline(always)]
        pub(crate) fn follow(self, signal: u32) {
            // SAFETY: only affects this pin.
            unsafe { reg::write(OUT_SOURCE + 4 * usize::from(self.0), signal) };
        }

        /// An output that shows what [`set`](Self::set) says again.
        #[inline(always)]
        pub(crate) fn leave_peripheral(self) {
            self.follow(PLAIN_OUTPUT);
        }

        /// Gives the level of this pin to a peripheral, as this signal.
        pub(crate) fn feed(self, signal: u32) {
            // SAFETY: only affects the peripheral that takes this signal, and only its driver
            // names it.
            unsafe {
                reg::write(
                    IN_SOURCE + 4 * signal as usize,
                    FROM_PIN | u32::from(self.0),
                )
            };
        }

        /// Whether [`set`](Self::set) was last called with `true`.
        #[inline]
        pub fn is_set(self) -> bool {
            // SAFETY: reading changes nothing.
            unsafe { reg::read(self.of(OUT)) & self.bit() != 0 }
        }

        #[inline]
        pub fn set(self, high: bool) {
            let register = if high { OUT_SET } else { OUT_CLEAR };
            // SAFETY: only affects this pin.
            unsafe { reg::write(self.of(register), self.bit()) };
        }

        #[inline]
        pub fn read(self) -> bool {
            // SAFETY: reading changes nothing.
            unsafe { reg::read(IN[usize::from(self.0 / 32)]) & self.bit() != 0 }
        }

        /// Raises `Source::PINS` at each such edge, or no longer.
        ///
        /// # Panics
        /// If another pin of the same group already does. The groups are pins 0 to 31 and 32 to
        /// 39, and one edge interrupt disturbs all others in its group (chip fault 3.14).
        pub fn watch(self, edge: Option<Edge>) {
            let register = |pin: u8| INTERRUPT + 4 * usize::from(pin);
            let group = if self.0 < 32 { 0..32 } else { 32..40 };
            // SAFETY: these registers only set what interrupts.
            cpu::masked(|| unsafe {
                let open_drain = reg::read(register(self.0)) & OPEN_DRAIN;
                reg::write(register(self.0), open_drain);
                reg::write(self.of(EDGE_CLEAR), self.bit());
                if let Some(edge) = edge {
                    for other in group {
                        let used = reg::read(register(other)) & EDGE_KIND;
                        // Interrupts by a level do not disturb anything.
                        let used = (RISING..=BOTH).contains(&used);
                        assert!(!used, "pin {other} already watches for edges");
                    }
                    reg::write(
                        register(self.0),
                        open_drain | INTERRUPT_CORE_0 | (edge as u32) << 7,
                    );
                }
            });
        }
    }

    /// Sets several pins of a group, one bit each: pins 0 to 31 are group 0, the others group 1.
    pub(super) fn set_all(group: usize, pins: u32, high: bool) {
        let register = if high { OUT_SET } else { OUT_CLEAR };
        // SAFETY: only affects these pins.
        unsafe { reg::write(register + 12 * group, pins) };
    }

    /// As [`outputs_off`], but leaves out the pins in `keep`, one bit each. Then it calls `hold` with each
    /// output.
    #[cfg(feature = "sleep")]
    pub(crate) fn outputs_for_sleep(keep: u64, hold: impl Fn(Pin)) {
        for (level, groups) in OFF.iter().enumerate() {
            for (group, pins) in groups.iter().enumerate() {
                let pins = pins.load(Relaxed);
                for number in (0..32).filter(|number| pins >> number & 1 != 0) {
                    let pin = Pin(32 * group as u8 + number);
                    if keep >> pin.0 & 1 == 0 {
                        pin.set(level == 1);
                        pin.leave_peripheral();
                    }
                    hold(pin);
                }
            }
        }
    }

    /// Drops the edges of these pins, one bit each, that nobody has taken yet.
    pub(crate) fn forget_edges(pins: u64) {
        // SAFETY: clears nothing but these edges.
        unsafe {
            reg::write(EDGE_CLEAR, pins as u32);
            reg::write(EDGE_CLEAR + 12, (pins >> 32) as u32);
        }
    }

    /// Which of these pins, one bit each, saw an edge that nobody has taken yet. They keep it.
    pub(crate) fn waiting_edges(pins: u64) -> u64 {
        // SAFETY: reading changes nothing.
        let (low, high) = unsafe { (reg::read(EDGES[0]), reg::read(EDGES[1])) };
        pins & (u64::from(high) << 32 | u64::from(low))
    }

    const RISING: u32 = (Edge::Rising as u32) << 7;
    const BOTH: u32 = (Edge::Both as u32) << 7;

    #[cfg(feature = "light-sleep")]
    mod levels {
        use super::*;

        const LOW: u32 = 4 << 7;
        const HIGH: u32 = 5 << 7;
        const WAKES: u32 = 1 << 10;
        /// The input of the serial line. No program gets it as a pin.
        pub const CABLE: Pin = Pin(3);

        impl Pin {
            /// Raises `Source::PINS` and wakes the chip from light sleep as soon as the pin has this level,
            /// and as long as it does. The handler has to end that with [`ignore`](Self::ignore).
            pub fn await_level(self, high: bool) {
                let register = INTERRUPT + 4 * usize::from(self.0);
                let level = if high { HIGH } else { LOW };
                // SAFETY: this register only belongs to this pin.
                cpu::masked(|| unsafe {
                    let open_drain = reg::read(register) & OPEN_DRAIN;
                    reg::write(register, open_drain | WAKES | level | INTERRUPT_CORE_0);
                });
            }

            /// Whether somebody waits for a level of this pin.
            pub fn is_awaited(self) -> bool {
                // SAFETY: reading changes nothing.
                let set_up = unsafe { reg::read(INTERRUPT + 4 * usize::from(self.0)) };
                set_up & WAKES != 0
            }

            /// Ends [`await_level`](Self::await_level).
            pub fn ignore(self) {
                self.watch(None);
            }
        }

        /// The pins that have the level somebody waits for, one bit each. Ends [`Pin::await_level`] for them.
        /// The handler of `Source::PINS` must call this, or it comes again at once.
        pub fn take_levels() -> u64 {
            let pins = waiting_edges(u64::MAX);
            for pin in (0..40).filter(|pin| pins >> pin & 1 != 0) {
                Pin(pin).ignore();
            }
            pins
        }

        /// The pins that had the level somebody waits for, one bit each, also if they have lost it since then. Ends
        /// nothing. The chip notes that only while its clock runs, so a signal that was over before it woke is
        /// not in it.
        pub fn seen_levels() -> u64 {
            waiting_edges(u64::MAX)
        }

        /// Whether a pin watches for edges. Light sleep would miss them.
        pub fn any_edges() -> bool {
            // SAFETY: reading changes nothing.
            let kind = |pin: usize| unsafe { reg::read(INTERRUPT + 4 * pin) } & EDGE_KIND;
            (0..40).any(|pin| (RISING..=BOTH).contains(&kind(pin)))
        }
    }

    #[cfg(feature = "light-sleep")]
    pub use levels::{CABLE, any_edges, seen_levels, take_levels};

    /// The pins that saw an edge since the last call, one bit each. The handler of
    /// `Source::PINS` must call this, or it comes again at once.
    #[inline(always)]
    pub fn take_edges() -> u64 {
        // SAFETY: clears exactly the edges that it returns.
        unsafe {
            let (low, high) = (reg::read(EDGES[0]), reg::read(EDGES[1]));
            reg::write(EDGE_CLEAR, low);
            reg::write(EDGE_CLEAR + 12, high);
            u64::from(high) << 32 | u64::from(low)
        }
    }

    // Down here, because messages of a panic hold the line numbers from above.

    /// The output shows the opposite of the signal. Goes with the number of a signal.
    pub(crate) const INVERTED: u32 = 1 << 9;

    /// Pins that [`Pin::output_from`] gave to a peripheral: 0 to 31, and the others. It only counts
    /// while the pin is in `OFF` too, so other set-ups of the pin need not know about this.
    ///
    /// Two statics and not one array: the compiler then sees early that a program without such a
    /// driver never writes them, and leaves out all that reads them.
    static FOLLOWING_LOW: AtomicU32 = AtomicU32::new(0);
    static FOLLOWING_HIGH: AtomicU32 = AtomicU32::new(0);

    /// Takes these pins back from their peripherals. They already have the level for off, so they
    /// change to it at once.
    #[inline(always)]
    pub(super) fn take_back() {
        let low = FOLLOWING_LOW.load(Relaxed);
        if low != 0 {
            take_back_group(0, low);
        }
        let high = FOLLOWING_HIGH.load(Relaxed);
        if high != 0 {
            take_back_group(1, high);
        }
    }

    fn take_back_group(group: usize, pins: u32) {
        let owned = OFF[0][group].load(Relaxed) | OFF[1][group].load(Relaxed);
        let mut left = pins & owned;
        while left != 0 {
            Pin((32 * group) as u8 + left.trailing_zeros() as u8).leave_peripheral();
            left &= left - 1;
        }
    }

    impl Pin {
        /// Makes it an output that shows this signal of a peripheral. `off` is the level before
        /// that, after [`end_output`](Self::end_output) and after a panic: the one that does no harm
        /// to what is connected.
        ///
        /// It also pulls to that level. While the chip resets, no output drives its pin, and one that
        /// nothing holds follows the hum around it: `panic-test` saw that. For a pin that the low-power
        /// part has too, the pull stays through a restart by software. For all others, and for a reset
        /// by the RTC watchdog, only a resistor on the board helps.
        ///
        /// # Panics
        /// As [`output`](Self::output) does.
        pub(crate) fn output_from(self, signal: u32, off: bool) {
            self.start_output(off, false, if off { Pull::Up } else { Pull::Down });
            self.remember_off(off);
            let following = if self.0 < 32 {
                &FOLLOWING_LOW
            } else {
                &FOLLOWING_HIGH
            };
            following.fetch_or(self.bit(), Relaxed);
            self.follow(signal);
            // As in `Output::new`: deep sleep held it at the level for off.
            #[cfg(feature = "sleep")]
            crate::sleep::let_go(self);
        }

        /// Makes it an input that a peripheral listens to, as this signal. It has a pull-up, so that a
        /// line without a device is high, but pins 34 to 39 have none.
        pub(crate) fn input_to(self, signal: u32) {
            self.input(if self.is_input_only() {
                Pull::None
            } else {
                Pull::Up
            });
            self.feed(signal);
        }

        /// Takes the pin back from the peripheral and leaves it at the level for off.
        pub(crate) fn end_output(self, off: bool) {
            self.set(off);
            self.leave_peripheral();
        }
    }

    /// Gives a peripheral this level instead of a pin, as this signal. For a driver that ends.
    pub(crate) fn feed_level(signal: u32, high: bool) {
        // Section 6.2 of the ESP32 Technical Reference Manual 5.9.
        let level = if high { 0x38 } else { 0x30 };
        // SAFETY: as in `feed`.
        unsafe { reg::write(IN_SOURCE + 4 * signal as usize, FROM_PIN | level) };
    }

    impl Pin {
        /// Whether the pin drives its line, whether as an open drain, and whether its level can be read.
        pub fn set_up(self) -> (bool, bool, bool) {
            const ENABLE: usize = GPIO + 0x20;
            let interrupt = INTERRUPT + 4 * usize::from(self.0);
            let pad = PAD + usize::from(PAD_OF_PIN[usize::from(self.0)]);
            // SAFETY: reading changes nothing.
            unsafe {
                (
                    reg::read(self.of(ENABLE)) & self.bit() != 0,
                    reg::read(interrupt) & OPEN_DRAIN != 0,
                    reg::read(pad) & INPUT_ON != 0,
                )
            }
        }
    }
}

#[cfg(all(target_arch = "xtensa", feature = "sleep"))]
pub(crate) use registers::outputs_for_sleep;
#[cfg(target_arch = "xtensa")]
pub use registers::take_edges;
#[cfg(all(target_arch = "xtensa", feature = "light-sleep"))]
pub use registers::{CABLE, any_edges, seen_levels, take_levels};
#[cfg(target_arch = "xtensa")]
pub(crate) use registers::{INVERTED, feed_level, forget_edges, waiting_edges};

/// Sets every pin that is an [`Output`] to the level it started with, which has to be the one that
/// switches it off, also if the [`Output`] was dropped. For a panic: nothing may set a pin after
/// this. Pins that were set up in another way since then stay as they are.
///
/// Only software does this. While the chip resets, no output drives its pin, so only a resistor on
/// the board decides its level then. A PWM output also has the chip's own pull towards off, which by
/// the chip's design stays on pins 0, 2, 4, 12 to 15, 25 to 27, 32 and 33 through a restart by software.
#[cfg(target_arch = "xtensa")]
#[inline(always)]
pub fn outputs_off() {
    levels_off();
    registers::take_back();
}

/// Its own function, so that a program without outputs of a peripheral stays the same to the byte.
#[cfg(target_arch = "xtensa")]
fn levels_off() {
    registers::outputs_off();
}

/// The `embedded-hal` traits. An `Input` cannot be set and an `Output` always drives its pin.
#[cfg(target_arch = "xtensa")]
mod traits {
    use core::convert::Infallible;

    use embedded_hal::digital::{ErrorType, InputPin, OutputPin, StatefulOutputPin};

    use super::{Pin, Pull};

    /// A pin as an input.
    #[derive(Debug)]
    pub struct Input(Pin);

    impl Input {
        /// # Panics
        /// As [`Pin::input`] does.
        pub fn new(pin: Pin, pull: Pull) -> Self {
            pin.input(pull);
            #[cfg(feature = "sleep")]
            crate::sleep::let_go(pin);
            Self(pin)
        }

        /// Which pin it is, to wake the chip by it.
        #[cfg(feature = "sleep")]
        pub fn number(&self) -> u8 {
            self.0.number()
        }
    }

    impl ErrorType for Input {
        type Error = Infallible;
    }

    impl InputPin for Input {
        fn is_high(&mut self) -> Result<bool, Infallible> {
            Ok(self.0.read())
        }
        fn is_low(&mut self) -> Result<bool, Infallible> {
            Ok(!self.0.read())
        }
    }

    /// A pin as an output.
    #[derive(Debug)]
    pub struct Output(Pin);

    impl Output {
        /// `high` is the level that switches off what is connected. A panic goes back to it.
        ///
        /// # Panics
        /// As [`Pin::output`] does.
        pub fn new(pin: Pin, high: bool) -> Self {
            pin.output(high);
            pin.remember_off(high);
            // Only now, so that a level which was held in deep sleep does not change in between.
            #[cfg(feature = "sleep")]
            crate::sleep::let_go(pin);
            Self(pin)
        }
    }

    impl ErrorType for Output {
        type Error = Infallible;
    }

    impl OutputPin for Output {
        fn set_low(&mut self) -> Result<(), Infallible> {
            self.0.set(false);
            Ok(())
        }
        fn set_high(&mut self) -> Result<(), Infallible> {
            self.0.set(true);
            Ok(())
        }
    }

    impl StatefulOutputPin for Output {
        fn is_set_high(&mut self) -> Result<bool, Infallible> {
            Ok(self.0.is_set())
        }
        fn is_set_low(&mut self) -> Result<bool, Infallible> {
            Ok(!self.0.is_set())
        }
    }
}

#[cfg(target_arch = "xtensa")]
pub use traits::{Input, Output};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_pins_that_are_taken_or_missing() {
        for number in [1, 3, 6, 7, 8, 9, 10, 11, 20, 24, 28, 29, 30, 31, 40, 255] {
            assert_eq!(Pin::new(number), None);
        }
        assert_eq!((0..=255).filter_map(Pin::new).count(), 26);
        assert!(Pin::new(34).unwrap().is_input_only());
        assert!(!Pin::new(33).unwrap().is_input_only());
    }
}
