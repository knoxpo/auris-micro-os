//! Deep and light sleep: the slow clock that goes on, the ways to wake, and pins that keep their level.
//!
//! What the registers mean is in the Technical Reference Manual, chapters 6 and 9. It does not say in which
//! order to set them. That order, and which of them matter, are facts from ESP-IDF v5.5:
//! `components/esp_hw_support/port/esp32/rtc_sleep.c` and `sleep_modes.c`, and for the times to wait,
//! `include/soc/rtc.h` beside them.

use auris_boot::Slot;

/// A pin that the low-power part of the chip has too.
#[cfg_attr(not(all(target_arch = "xtensa", feature = "sleep")), allow(dead_code))]
struct LowPower {
    pin: u8,
    /// Its number there.
    number: u8,
    /// Its bit in the register that holds pins. The bits are not in the order of the numbers.
    hold: u8,
    /// Its own register, and in that the bits for its digital input and for whose it is.
    register: u8,
    input: u8,
    select: u8,
}

const fn low_power(
    pin: u8,
    number: u8,
    hold: u8,
    register: u8,
    [input, select]: [u8; 2],
) -> LowPower {
    LowPower {
        pin,
        number,
        hold,
        register,
        input,
        select,
    }
}

static LOW_POWER: [LowPower; 18] = [
    low_power(36, 0, 4, 0x7C, [19, 27]),
    low_power(37, 1, 5, 0x7C, [14, 26]),
    low_power(38, 2, 6, 0x7C, [9, 25]),
    low_power(39, 3, 7, 0x7C, [4, 24]),
    low_power(34, 4, 0, 0x80, [23, 29]),
    low_power(35, 5, 1, 0x80, [18, 28]),
    low_power(25, 6, 2, 0x84, [11, 17]),
    low_power(26, 7, 3, 0x88, [11, 17]),
    low_power(33, 8, 17, 0x8C, [11, 18]),
    low_power(32, 9, 16, 0x8C, [5, 17]),
    low_power(4, 10, 8, 0x94, [13, 19]),
    low_power(0, 11, 9, 0x98, [13, 19]),
    low_power(2, 12, 10, 0x9C, [13, 19]),
    low_power(15, 13, 11, 0xA0, [13, 19]),
    low_power(13, 14, 12, 0xA4, [13, 19]),
    low_power(12, 15, 13, 0xA8, [13, 19]),
    low_power(14, 16, 14, 0xAC, [13, 19]),
    low_power(27, 17, 15, 0xB0, [13, 19]),
];

fn find(pin: u8) -> Option<&'static LowPower> {
    LOW_POWER.iter().find(|low| low.pin == pin)
}

/// The bit that holds a pin which only the digital part of the chip has.
#[cfg_attr(not(all(target_arch = "xtensa", feature = "sleep")), allow(dead_code))]
fn digital_hold(pin: u8) -> Option<u32> {
    let bit = match pin {
        5 => 8,
        16..=19 => pin - 7,
        21..=23 => pin - 7,
        _ => return None,
    };
    Some(1 << bit)
}

/// The two ways of the chip to wake by a pin, set for some pins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ways {
    /// The number of one pin in the low-power part, and the level that wakes.
    one: Option<(u8, bool)>,
    /// A bit for each number. Wakes if any of them is high, or if **all** of them are low.
    several: u32,
    any_high: bool,
}

/// Why pins cannot wake the chip from deep sleep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoWay {
    /// The low-power part does not have this pin.
    Pin(u8),
    /// Two at most, or one if another pin wakes with the high level.
    TooManyLow,
}

impl Ways {
    /// `high` and `low` have a bit for each pin that wakes with that level.
    pub fn new(high: u64, low: u64) -> Result<Self, NoWay> {
        let mut ways = Self::default();
        for pin in (0..64).filter(|pin| (high | low) >> pin & 1 != 0) {
            let bit = 1 << find(pin).ok_or(NoWay::Pin(pin))?.number;
            if high >> pin & 1 != 0 {
                ways.several |= bit;
                ways.any_high = true;
            }
        }
        for low in LOW_POWER.iter().filter(|p| low >> p.pin & 1 != 0) {
            if ways.one.is_none() {
                ways.one = Some((low.number, false));
            } else if ways.several == 0 {
                // "All of one pin" is that pin.
                ways.several = 1 << low.number;
            } else {
                return Err(NoWay::TooManyLow);
            }
        }
        Ok(ways)
    }
}

/// A bit for each pin, from a bit for each number.
#[cfg_attr(not(all(target_arch = "xtensa", feature = "sleep")), allow(dead_code))]
fn pins_of(numbers: u32) -> u64 {
    let those = LOW_POWER.iter().filter(|p| numbers >> p.number & 1 != 0);
    those.fold(0, |pins, p| pins | 1 << p.pin)
}

/// Which numbers ended a sleep by the way for several pins. The chip only names those that were high, seen on
/// revision 3.1. If all of them had to be low, it was all that were chosen.
#[cfg_attr(not(all(target_arch = "xtensa", feature = "sleep")), allow(dead_code))]
fn several_woke(named: u32, chosen: u32, any_high: bool) -> u32 {
    let which = if any_high { named } else { chosen };
    which & 0x3_FFFF
}

/// Stands in a register that nothing but power off clears. It says that the program in this slot sleeps.
const NOTE: u32 = 0x5EE9_0000;
/// Not really: it restarted instead.
const PRETENDED: u32 = 2;

#[cfg_attr(not(all(target_arch = "xtensa", feature = "sleep")), allow(dead_code))]
fn note(slot: Slot, pretended: bool) -> u32 {
    let slot = match slot {
        Slot::A => 0,
        Slot::B => 1,
    };
    NOTE | slot | if pretended { PRETENDED } else { 0 }
}

#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
fn noted(note: u32, pretended: bool) -> Option<Slot> {
    match note ^ NOTE ^ if pretended { PRETENDED } else { 0 } {
        0 => Some(Slot::A),
        1 => Some(Slot::B),
        _ => None,
    }
}

#[cfg(target_arch = "xtensa")]
mod registers {
    use super::*;
    use crate::{clock, console::Console, cpu, reg, reset};

    pub(super) const CONTROL: usize = 0x3FF4_8000;
    const UPDATE: usize = CONTROL + 0x0C;
    const TIME_LOW: usize = CONTROL + 0x10;
    const TIME_HIGH: usize = CONTROL + 0x14;
    pub(super) const NOTE_REGISTER: usize = CONTROL + 0x54;
    pub(super) const HOLD: usize = CONTROL + 0xC8;

    pub(super) const PINS: usize = 0x3FF4_8400;
    pub(super) const DIGITAL_HOLD: usize = PINS + 0x74;

    /// Clears these bits of a register, and then sets those.
    ///
    /// # Safety
    /// As for [`reg::write`], and no interrupt may change the register meanwhile.
    pub(super) unsafe fn change(address: usize, clear: u32, set: u32) {
        // SAFETY: promised by the caller.
        unsafe { reg::write(address, reg::read(address) & !clear | set) }
    }

    /// The slow clock in ticks. It has 48 bits, goes on through sleep and most resets, and begins at 0 with
    /// power.
    pub fn ticks() -> u64 {
        // SAFETY: asks for a copy of the counter, and nothing else uses the copy.
        cpu::masked(|| unsafe {
            reg::write(UPDATE, 1 << 31);
            while reg::read(UPDATE) & 1 << 30 == 0 {}
            u64::from(reg::read(TIME_HIGH) & 0xFFFF) << 32 | u64::from(reg::read(TIME_LOW))
        })
    }

    /// The slot of the program that slept, if this start is a wake-up.
    pub fn woken() -> Option<Slot> {
        // The bootloader of these tests has no room for a fast start, and no program in them sleeps.
        if cfg!(feature = "cut-points") {
            return None;
        }
        // SAFETY: reading changes nothing.
        let note = unsafe { reg::read(NOTE_REGISTER) };
        match reset::reason() {
            reset::Reset::DeepSleep => noted(note, false),
            reset::Reset::Software if cfg!(feature = "pretended-sleep") => noted(note, true),
            _ => None,
        }
    }

    #[cfg(feature = "pretended-sleep")]
    pub(crate) fn forget_note() {
        // SAFETY: nothing else uses this register.
        unsafe { reg::write(NOTE_REGISTER, 0) };
    }

    /// Lets every pin go, and gives them back to the digital part of the chip, as after power on.
    ///
    /// # Safety
    /// Nothing else may use these pins, and interrupts must be masked.
    #[inline(always)]
    pub(super) unsafe fn let_all_go() {
        // SAFETY: promised by the caller.
        unsafe {
            for low in &LOW_POWER {
                let bits = 1 << low.select | 1 << low.input;
                change(PINS + usize::from(low.register), bits, 0);
            }
            reg::write(HOLD, 0);
            reg::write(DIGITAL_HOLD, 0);
        }
    }

    /// Lets every pin go. This start is no wake-up any more. For the bootloader, if the program that starts is
    /// not the one that slept.
    pub fn forget() {
        // SAFETY: nothing else uses these pins yet.
        cpu::masked(|| unsafe {
            let_all_go();
            reg::write(NOTE_REGISTER, 0);
        });
    }

    /// Makes the start after a wake-up fast. [`end_fast_start`] has to follow.
    pub fn begin_fast_start() {
        clock::set(clock::Speed::Mhz240);
    }

    /// Leaves the clocks and the serial port as the ROM does. Programs count on that.
    pub fn end_fast_start() {
        Console::flush();
        clock::use_crystal();
        Console::set_clock(40_000_000);
    }
}

#[cfg(all(target_arch = "xtensa", feature = "pretended-sleep"))]
pub(crate) use registers::forget_note;
#[cfg(target_arch = "xtensa")]
pub use registers::{begin_fast_start, end_fast_start, forget, ticks, woken};

/// Only for programs that sleep.
#[cfg(all(target_arch = "xtensa", feature = "sleep"))]
mod falling {
    use super::{registers::*, *};
    use crate::{
        clock, cpu,
        pin::{Pin, outputs_for_sleep},
        reg, timer, watchdog,
    };

    const OPTIONS: usize = CONTROL;
    const ALARM_LOW: usize = CONTROL + 0x04;
    /// The upper 16 bits, and whether it is on.
    const ALARM_HIGH: usize = CONTROL + 0x08;
    const ALARM_ON: u32 = 1 << 16;
    const STATE: usize = CONTROL + 0x18;
    const FALL_ASLEEP: u32 = 1 << 31;
    /// How long parts of the chip take to get their power back, in ticks of the slow clock. Two parts in
    /// each, with 9 bits to wait and 7 bits for the power.
    const POWER_UP_RADIO_AND_ROM: usize = CONTROL + 0x24;
    const POWER_UP_PINS_AND_DIGITAL: usize = CONTROL + 0x28;
    const POWER_UP_SLOW_MEMORY: usize = CONTROL + 0x2C;
    const SHORTEST: u32 = 1 | 1 << 9 | 1 << 16 | 1 << 25;
    const ANALOG: usize = CONTROL + 0x30;
    const RESET_STATE: usize = CONTROL + 0x34;
    /// Otherwise it starts in RTC memory.
    const START_IN_ROM: u32 = 1 << 13;
    const WAKE_UP: usize = CONTROL + 0x38;
    const INTERRUPTS_CLEAR: usize = CONTROL + 0x48;
    const PIN_LEVELS: usize = CONTROL + 0x60;
    const ANY_HIGH: u32 = 1 << 31;
    const REJECT: usize = CONTROL + 0x64;
    const CLOCKS: usize = CONTROL + 0x70;
    const FLASH_POWER: usize = CONTROL + 0x74;
    const BIAS: usize = CONTROL + 0x78;
    const VOLTAGES: usize = CONTROL + 0x7C;
    const PINS_AND_MEMORY: usize = CONTROL + 0x80;
    const DIGITAL: usize = CONTROL + 0x84;
    const ISOLATION: usize = CONTROL + 0x88;
    /// The ROM runs code in RTC memory first, if the first one holds the check sum of that memory.
    const ROM_STUB: [usize; 2] = [CONTROL + 0xB8, CONTROL + 0xBC];
    const SEVERAL: usize = CONTROL + 0xCC;
    const SEVERAL_CLEAR: u32 = 1 << 18;
    const SEVERAL_WOKE: usize = CONTROL + 0xD0;
    const ONE: usize = PINS + 0xBC;

    const BY_ONE: u32 = 1 << 0;
    const BY_SEVERAL: u32 = 1 << 1;
    const BY_TIME: u32 = 1 << 3;
    /// What ended the last pretended sleep: these bits, and from [`PRETENDED_PINS`] on one for each number.
    /// Like the real cause, it survives the restart, and each sleep writes it anew.
    const PRETENDED_CAUSE: usize = CONTROL + 0x58;
    const PRETENDED_PINS: u32 = 4;

    /// Timer group 0 counts the slow clock against the crystal.
    const COUNT: usize = 0x3FF5_F068;
    const COUNTED: usize = 0x3FF5_F06C;
    pub const CRYSTAL_MHZ: u32 = 40;

    /// How many cycles of the crystal this many ticks of the slow clock take. That is about 7 ms for 1024.
    /// `None` if it takes much longer. Only one thread may call this at a time.
    pub fn count(ticks: u16) -> Option<u32> {
        let config = u32::from(ticks) << 16;
        // SAFETY: nothing else uses this counter. Clock 0 is the slow one.
        unsafe {
            reg::write(COUNT, config);
            reg::write(COUNT, config | 1 << 31);
            // The bit for a finished count needs a moment to go away. If it is still that of the count before,
            // the result is too. So nobody looks at it for most of the time that this one takes: 6.7 us for
            // each tick at 150 kHz. ESP-IDF waits before its first look too.
            let start = timer::now();
            while timer::now() - start < u64::from(ticks) * 5 {}
            let start = cpu::cycles();
            while reg::read(COUNT) & 1 << 15 == 0 {
                // 40 us for each tick, at 240 MHz.
                if cpu::cycles().wrapping_sub(start) > u32::from(ticks) * 9600 {
                    return None;
                }
            }
            Some(reg::read(COUNTED) >> 7)
        }
    }

    /// What woke the chip: whether it was the time, and a bit for each pin. Only after a wake-up, and before
    /// the next sleep.
    pub fn cause() -> (bool, u64) {
        if cfg!(feature = "pretended-sleep") {
            // SAFETY: reading changes nothing.
            let cause = unsafe { reg::read(PRETENDED_CAUSE) };
            return (cause & BY_TIME != 0, pins_of(cause >> PRETENDED_PINS));
        }
        // SAFETY: reading changes nothing.
        unsafe {
            let cause = reg::read(WAKE_UP);
            let mut numbers = 0;
            if cause & BY_ONE != 0 {
                numbers |= 1 << (reg::read(ONE) >> 27);
            }
            if cause & BY_SEVERAL != 0 {
                let any_high = reg::read(PIN_LEVELS) & ANY_HIGH != 0;
                numbers |= several_woke(reg::read(SEVERAL_WOKE), reg::read(SEVERAL), any_high);
            }
            (cause & BY_TIME != 0, pins_of(numbers))
        }
    }

    /// Takes a pin back that was held. Call it when the pin has its new set-up, so that its level does not
    /// change in between.
    pub(crate) fn let_go(pin: Pin) {
        // SAFETY: only affects this pin.
        cpu::masked(|| unsafe {
            if let Some(low) = find(pin.number()) {
                // The ADC gets pins 32 to 39 there, so their set-up says itself whose they are.
                if low.pin < 32 {
                    let bits = 1 << low.select | 1 << low.input;
                    change(PINS + usize::from(low.register), bits, 0);
                }
                change(HOLD, 1 << low.hold, 0);
            } else if let Some(bit) = digital_hold(pin.number()) {
                change(DIGITAL_HOLD, bit, 0);
            }
        });
    }

    /// The pin keeps its level from now on, whatever the chip does, until [`let_go`].
    fn hold(pin: Pin) {
        // SAFETY: only affects this pin, and `enter` has masked the interrupts.
        unsafe {
            if let Some(low) = find(pin.number()) {
                change(HOLD, 0, 1 << low.hold);
            } else if let Some(bit) = digital_hold(pin.number()) {
                change(DIGITAL_HOLD, 0, bit);
            }
        }
    }

    #[derive(Clone, Copy, Debug)]
    pub struct Sleep {
        /// The slot of the program.
        pub slot: Slot,
        /// When to wake, in [`ticks`].
        pub alarm: Option<u64>,
        pub ways: Ways,
        /// A bit for each output that keeps its level. The others go to the level that switches them off.
        pub keep: u64,
    }

    /// Sends the chip to deep sleep. It comes back with a new start. If it does not fall asleep, it
    /// restarts.
    ///
    /// # Safety
    /// Interrupts must be masked up to level 5, no flash operation may be under way, and the radio must be
    /// off.
    pub unsafe fn enter(sleep: Sleep) -> ! {
        // SAFETY: promised by the caller.
        unsafe { set_outputs(&sleep) };
        if cfg!(feature = "pretended-sleep") {
            pretend(sleep);
        }
        // The voltage goes down in `set_up`, and only the crystal is slow enough for that.
        clock::use_crystal();
        // SAFETY: nothing else runs any more, and the chip starts anew after this.
        unsafe {
            set_up(sleep);
            watchdog::stop();
            fall_asleep()
        }
    }

    /// Gives each pin the level that it has during this sleep. [`enter`] does it.
    ///
    /// # Safety
    /// Interrupts must be masked, and nothing may set a pin after this.
    pub unsafe fn set_outputs(sleep: &Sleep) {
        let is_off = sleep.alarm.is_none() && sleep.ways == Ways::default();
        if is_off {
            // An output that was held in the sleep before, and that this start has not set up yet, would keep
            // its level for good. A resistor on the board decides then, as after power on.
            // SAFETY: promised by the caller.
            unsafe { let_all_go() };
        }
        outputs_for_sleep(sleep.keep, hold);
    }

    /// Waits until it is time, and restarts. No pin ends it, but without a time a pin counts as pressed at once.
    fn pretend(sleep: Sleep) -> ! {
        while sleep.alarm.is_some_and(|alarm| ticks() < alarm) {
            watchdog::start(2);
            // The emulator is slow at reading registers, and fast at this.
            for i in 0..100_000u32 {
                core::hint::black_box(i);
            }
        }
        let numbers = sleep.ways.several | sleep.ways.one.map_or(0, |(number, _)| 1 << number);
        let cause = match sleep.alarm {
            Some(_) => BY_TIME,
            None => BY_SEVERAL | numbers << PRETENDED_PINS,
        };
        // SAFETY: nothing else uses these registers.
        unsafe {
            reg::write(PRETENDED_CAUSE, cause);
            reg::write(NOTE_REGISTER, note(sleep.slot, true));
        }
        watchdog::reset_now()
    }

    /// What wakes the chip, and what stays on.
    ///
    /// # Safety
    /// As for [`enter`].
    unsafe fn set_up(sleep: Sleep) {
        let Sleep { alarm, ways, .. } = sleep;
        // SAFETY: promised by the caller.
        unsafe {
            reg::write(NOTE_REGISTER, note(sleep.slot, false));
            for register in ROM_STUB {
                reg::write(register, 0);
            }

            reg::write(ALARM_HIGH, 0);
            if let Some(alarm) = alarm {
                reg::write(ALARM_LOW, alarm as u32);
                reg::write(ALARM_HIGH, (alarm >> 32) as u32 & 0xFFFF | ALARM_ON);
            }
            let mut wake = if alarm.is_some() { BY_TIME } else { 0 };
            let mut numbers = ways.several;
            let mut levels = 0;
            if let Some((number, high)) = ways.one {
                wake |= BY_ONE;
                numbers |= 1 << number;
                levels |= u32::from(high) << 30;
                reg::write(ONE, u32::from(number) << 27);
            }
            if ways.several != 0 {
                wake |= BY_SEVERAL;
                levels |= if ways.any_high { ANY_HIGH } else { 0 };
            }
            // These pins now belong to the low-power part, as inputs. Their pulls are there already.
            for low in LOW_POWER.iter().filter(|p| numbers >> p.number & 1 != 0) {
                let bits = 1 << low.select | 1 << low.input;
                change(PINS + usize::from(low.register), 0, bits);
            }
            change(PIN_LEVELS, 3 << 30, levels);
            reg::write(SEVERAL, SEVERAL_CLEAR);
            reg::write(SEVERAL, ways.several);
            change(WAKE_UP, 0x7FF << 11, wake << 11);
            // A pin that has its level already wakes the chip at once, and is not lost.
            change(REJECT, 0xF << 24, 0);

            // The PLL off, and the bias with the fast clock inside the chip.
            change(
                OPTIONS,
                1 << 7 | 1 << 13 | 1 << 16 | 1 << 19 | 1 << 22,
                clock::PLL_OFF | 1 << 14 | 1 << 17 | 1 << 20,
            );
            reg::write(POWER_UP_RADIO_AND_ROM, SHORTEST);
            reg::write(POWER_UP_PINS_AND_DIGITAL, SHORTEST);
            // At least 128 ticks of sleep.
            change(POWER_UP_SLOW_MEMORY, !0xFF, 1 << 25 | 1 << 16 | 128 << 8);
            change(ANALOG, 1 << 27 | 1 << 28 | 1 << 30 | 1 << 31, 0);
            change(CLOCKS, 1 << 26, 0);
            change(FLASH_POWER, 1 << 22, 1 << 21);
            change(BIAS, 0, 3 << 24);
            // About 0.90 V while it sleeps and 1.10 V when it wakes, for both parts of the chip.
            change(
                VOLTAGES,
                7 << 8 | 7 << 11 | 7 << 22 | 7 << 25 | 1 << 29 | 1 << 31,
                4 << 11 | 4 << 25 | 1 << 28,
            );

            // The slow memory stays on: crash records and what programs keep. The fast one goes off, and
            // so does the part with the pins if nothing needs it. Their pulls, one of the ways to wake and
            // the hold of digital pins are in it.
            let pins = numbers != 0 || reg::read(DIGITAL_HOLD) != 0;
            change(
                PINS_AND_MEMORY,
                0x3F | 0x3F << 6 | 0x3F << 12 | 1 << 20,
                1 << 2 | 1 << 11 | 1 << 14 | 1 << 16 | u32::from(!pins) << 20,
            );
            // The radio, and everything else that is digital.
            change(DIGITAL, 0x1F_FFF0 & !(1 << 17), 1 << 30 | 1 << 31);
            change(ISOLATION, 0xAAAA_0000 | 7 << 12, 0);

            change(RESET_STATE, 0, START_IN_ROM);
            reg::write(INTERRUPTS_CLEAR, 1 << 0 | 1 << 1 | 1 << 8);
        }
    }

    /// In RAM, because the flash loses its power.
    ///
    /// # Safety
    /// As for [`enter`].
    #[inline(never)]
    #[unsafe(link_section = ".rwtext.auris.sleep")]
    unsafe extern "C" fn fall_asleep() -> ! {
        // SAFETY: promised by the caller. The restart is for a chip that did not fall asleep.
        unsafe {
            reg::write(STATE, reg::read(STATE) | FALL_ASLEEP);
            // Some ticks of the slow clock would do. This is 25 ms.
            cpu::wait(1_000_000);
            reg::write(OPTIONS, reg::read(OPTIONS) | watchdog::SYSTEM_RESET);
        }
        loop {
            core::hint::spin_loop();
        }
    }

    /// Light sleep: the program stays as it is, and goes on behind the call.
    #[cfg(feature = "light-sleep")]
    pub(super) mod light {
        use super::*;

        /// How long the PLL, the crystal and the fast clock inside the chip take, and the processor.
        const WAITS: usize = CONTROL + 0x1C;
        const INTERRUPTS: usize = CONTROL + 0x40;
        const WOKE: u32 = 1 << 0;
        const REJECTED: u32 = 1 << 1;
        const BY_PINS: u32 = 1 << 2;

        /// All that is different while it sleeps. It gets its value back afterwards, so that nothing else has
        /// to know of light sleep.
        const CHANGED: [usize; 13] = [
            OPTIONS,
            WAITS,
            POWER_UP_RADIO_AND_ROM,
            POWER_UP_PINS_AND_DIGITAL,
            POWER_UP_SLOW_MEMORY,
            ANALOG,
            REJECT,
            CLOCKS,
            FLASH_POWER,
            BIAS,
            VOLTAGES,
            PINS_AND_MEMORY,
            DIGITAL,
        ];

        /// What ended a light sleep.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Woke {
            Time,
            /// One that [`Pin::await_level`] names.
            Pins,
            /// It did not fall asleep.
            Never,
        }

        /// Sleeps until the slow clock has `alarm`, or until a pin wakes it, as [`Pin::await_level`] says. The
        /// clock of `timer` stands still meanwhile, and the caller has to move it and to set its alarm again.
        ///
        /// `crystal_wait` is how long the crystal gets to start, in ticks.
        ///
        /// # Safety
        /// Interrupts must be masked up to level 5. No flash operation may be under way, the send buffer
        /// must be empty, and the radio must be off.
        pub unsafe fn light(alarm: u64, crystal_wait: u16) -> Woke {
            if cfg!(feature = "pretended-sleep") {
                return pretend(alarm);
            }
            let speed = clock::speed();
            // As for deep sleep: the voltage goes down.
            clock::use_crystal();
            // SAFETY: nothing else runs, and everything gets its old value back.
            unsafe {
                let before = CHANGED.map(|register| reg::read(register));
                set_up(alarm, crystal_wait);
                let slept = sleep();
                let cause = reg::read(WAKE_UP);
                change(WAKE_UP, 0x7FF << 11, 0);
                reg::write(ALARM_HIGH, 0);
                reg::write(INTERRUPTS_CLEAR, WOKE | REJECTED | 1 << 8);
                for (register, value) in CHANGED.into_iter().zip(before) {
                    reg::write(register, value);
                }
                clock::set(speed);
                match cause {
                    _ if !slept => Woke::Never,
                    cause if cause & BY_PINS != 0 => Woke::Pins,
                    _ => Woke::Time,
                }
            }
        }

        /// # Safety
        /// As for [`light`].
        unsafe fn set_up(alarm: u64, crystal_wait: u16) {
            // SAFETY: promised by the caller.
            unsafe {
                reg::write(ALARM_HIGH, 0);
                reg::write(ALARM_LOW, alarm as u32);
                reg::write(ALARM_HIGH, (alarm >> 32) as u32 & 0xFFFF | ALARM_ON);
                change(WAKE_UP, 0x7FF << 11, (BY_TIME | BY_PINS) << 11);
                // A pin that has its level already wakes the chip at once.
                change(REJECT, 0xF << 24, 0);

                // The PLL and the crystal off.
                change(
                    OPTIONS,
                    1 << 7 | 1 << 13 | 1 << 16 | 1 << 19 | 1 << 22,
                    clock::PLL_OFF | 1 << 14 | 1 << 17 | 1 << 20,
                );
                let crystal_wait = u32::from(crystal_wait.min(0x3FF));
                change(WAITS, !0x3F, 1 << 24 | crystal_wait << 14 | 4 << 6);
                reg::write(POWER_UP_RADIO_AND_ROM, SHORTEST);
                reg::write(POWER_UP_PINS_AND_DIGITAL, SHORTEST);
                // At least 128 ticks of sleep.
                change(POWER_UP_SLOW_MEMORY, !0xFF, 1 << 25 | 1 << 16 | 128 << 8);
                change(ANALOG, 1 << 27 | 1 << 28 | 1 << 30 | 1 << 31, 0);
                change(CLOCKS, 1 << 26, 0);
                // The flash keeps its power.
                change(FLASH_POWER, 1 << 21 | 1 << 22, 0);
                change(BIAS, 3 << 24, 0);
                // About 1.10 V all the time, for both parts of the chip.
                change(
                    VOLTAGES,
                    7 << 8 | 7 << 11 | 7 << 22 | 7 << 25 | 1 << 29,
                    4 << 8 | 4 << 11 | 4 << 22 | 4 << 25 | 1 << 28,
                );
                // Nothing goes off: neither the memories and pins of the low-power part, nor the digital one.
                change(
                    PINS_AND_MEMORY,
                    1 << 14 | 1 << 17 | 1 << 20,
                    1 << 0 | 1 << 2 | 1 << 8 | 1 << 11 | 1 << 13 | 1 << 16,
                );
                change(DIGITAL, 1 << 4 | 0xFF << 24, 0);
                reg::write(INTERRUPTS_CLEAR, WOKE | REJECTED | 1 << 8);
            }
        }

        /// In RAM, because the clock of the flash stops. Returns whether the chip slept.
        ///
        /// # Safety
        /// As for [`light`].
        #[inline(never)]
        #[unsafe(link_section = ".rwtext.auris.light_sleep")]
        unsafe extern "C" fn sleep() -> bool {
            // SAFETY: promised by the caller.
            unsafe {
                reg::write(STATE, reg::read(STATE) | FALL_ASLEEP);
                let start = cpu::cycles();
                loop {
                    if reg::read(INTERRUPTS) & (WOKE | REJECTED) != 0 {
                        return reg::read(INTERRUPTS) & REJECTED == 0;
                    }
                    // The counter stands still in sleep, so this is 25 ms awake.
                    if cpu::cycles().wrapping_sub(start) > 1_000_000 {
                        reg::write(STATE, reg::read(STATE) & !FALL_ASLEEP);
                        return false;
                    }
                }
            }
        }

        /// Waits until the time, or until an interrupt wants to come. Then the clock gets the time from
        /// before, as if it had stood still.
        fn pretend(alarm: u64) -> Woke {
            let before = crate::timer::now();
            // A clock that stands still raises no alarm. The caller sets it again.
            crate::timer::set_alarm(u64::MAX);
            let woke = loop {
                if ticks() >= alarm {
                    break Woke::Time;
                }
                if cpu::interrupt_waits() {
                    break Woke::Pins;
                }
                for i in 0..1_000u32 {
                    core::hint::black_box(i);
                }
            };
            let cause = if woke == Woke::Time { BY_TIME } else { BY_PINS };
            // SAFETY: the caller moves the clock right after this, and nothing else uses the register.
            unsafe {
                reg::write(PRETENDED_CAUSE, cause);
                crate::timer::set(before);
            }
            woke
        }
    }
}

#[cfg(all(target_arch = "xtensa", feature = "sleep"))]
pub(crate) use falling::let_go;
#[cfg(all(target_arch = "xtensa", feature = "light-sleep"))]
pub use falling::light::{Woke, light};
#[cfg(all(target_arch = "xtensa", feature = "sleep"))]
pub use falling::{CRYSTAL_MHZ, Sleep, cause, count, enter, set_outputs};

#[cfg(test)]
mod tests {
    use super::*;

    const fn bits<const N: usize>(pins: [u8; N]) -> u64 {
        let (mut bits, mut i) = (0, 0);
        while i < N {
            bits |= 1 << pins[i];
            i += 1;
        }
        bits
    }

    /// The registers of an ESP32 with buttons to ground on GPIO32 and GPIO4, after GPIO4 was pressed, and with
    /// buttons to 3.3 V there.
    #[test]
    fn a_pin_that_wakes_with_the_low_level_has_its_name() {
        let low = Ways::new(0, bits([32, 4])).unwrap();
        assert_eq!(
            pins_of(several_woke(0, low.several, low.any_high)),
            bits([4])
        );
        let high = Ways::new(bits([32, 4]), 0).unwrap();
        assert_eq!(
            pins_of(several_woke(0x400, high.several, high.any_high)),
            bits([4])
        );
    }

    #[test]
    fn each_pin_has_its_own_number_and_hold() {
        let all = |bit: fn(&LowPower) -> u8| LOW_POWER.iter().fold(0u32, |a, p| a | 1 << bit(p));
        assert_eq!(all(|p| p.number), 0x3_FFFF);
        assert_eq!(all(|p| p.hold), 0x3_FFFF);
        for number in 0..=255 {
            let known = crate::pin::Pin::new(number).is_some();
            let held = [find(number).is_some(), digital_hold(number).is_some()];
            assert_eq!(
                held.iter().filter(|held| **held).count(),
                usize::from(known)
            );
        }
        // From table 6.13-1 of the manual.
        for (pin, bit) in [
            (5, 8),
            (16, 9),
            (17, 10),
            (18, 11),
            (19, 12),
            (21, 14),
            (23, 16),
        ] {
            assert_eq!(digital_hold(pin), Some(1 << bit), "pin {pin}");
        }
    }

    #[test]
    fn any_number_to_the_supply_and_two_to_ground() {
        let ways = |high, low| Ways::new(high, low);
        // Numbers 9 and 8.
        let high = ways(bits([32, 33]), 0).unwrap();
        assert_eq!(
            (high.one, high.several, high.any_high),
            (None, 3 << 8, true)
        );
        let mixed = ways(bits([32, 33]), bits([4])).unwrap();
        assert_eq!(mixed.one, Some((10, false)));
        assert_eq!((mixed.several, mixed.any_high), (3 << 8, true));
        let low = ways(0, bits([32, 33])).unwrap();
        assert_eq!(low.one, Some((8, false)));
        assert_eq!((low.several, low.any_high), (1 << 9, false));
        assert_eq!(ways(0, bits([32, 33, 4])), Err(NoWay::TooManyLow));
        assert_eq!(ways(bits([32]), bits([33, 4])), Err(NoWay::TooManyLow));
        assert_eq!(ways(bits([23]), 0), Err(NoWay::Pin(23)));
        assert_eq!(ways(0, bits([5])), Err(NoWay::Pin(5)));
        assert_eq!(ways(0, 0), Ok(Ways::default()));
    }

    #[test]
    fn names_the_pin_that_woke_it() {
        assert_eq!(pins_of(0), 0);
        assert_eq!(pins_of(1 << 8 | 1 << 9), bits([32, 33]));
        assert_eq!(pins_of(1 << 10 | 1), bits([4, 36]));
        for pin in [0, 2, 4, 12, 13, 14, 15, 25, 26, 27, 32, 33, 34, 35, 36, 39] {
            let ways = Ways::new(1 << pin, 0).unwrap();
            assert_eq!(pins_of(ways.several), 1 << pin);
        }
    }

    #[test]
    fn a_note_names_the_slot_and_nothing_else_does() {
        for pretended in [false, true] {
            for slot in [Slot::A, Slot::B] {
                assert_eq!(noted(note(slot, pretended), pretended), Some(slot));
                assert_eq!(noted(note(slot, pretended), !pretended), None);
            }
        }
        for noise in [0, u32::MAX, NOTE | 4, NOTE | 1 << 15] {
            assert_eq!(noted(noise, false), None);
        }
    }
}
