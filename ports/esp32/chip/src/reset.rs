//! Which chip this is, and why it started.

#[cfg(target_arch = "xtensa")]
use crate::reg;

/// Fuse words 3 and 5 of block 0. The chip loads them into registers at each reset.
#[cfg(target_arch = "xtensa")]
const FUSES: [usize; 2] = [0x3FF5_A00C, 0x3FF5_A014];
#[cfg(target_arch = "xtensa")]
const SYSTEM_DATE: usize = 0x3FF6_607C;
#[cfg(target_arch = "xtensa")]
const RESET_STATE: usize = 0x3FF4_8034;

/// Whether this is Espressif's emulator and not a chip. For tests, to skip what it cannot do,
/// and for the timers, whose alarms it can lose.
#[cfg(target_arch = "xtensa")]
#[inline(always)]
pub fn emulated() -> bool {
    /// Holds this number in the emulator alone.
    const EMULATOR: usize = 0x3FF6_6078;
    // SAFETY: reading this register changes nothing.
    unsafe { reg::read(EMULATOR) == 0x5145_4D55 }
}

/// Chip revision, such as (3, 1).
#[cfg(target_arch = "xtensa")]
pub fn revision() -> (u8, u8) {
    // SAFETY: reading these registers changes nothing. They only show the fuses.
    unsafe {
        decode_revision(
            reg::read(FUSES[0]),
            reg::read(FUSES[1]),
            reg::read(SYSTEM_DATE),
        )
    }
}

/// Each major revision sets one more of three bits, in three places.
#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
fn decode_revision(fuses3: u32, fuses5: u32, system_date: u32) -> (u8, u8) {
    let bits = (system_date >> 31) << 2 | (fuses5 >> 20 & 1) << 1 | (fuses3 >> 15 & 1);
    let major = match bits {
        0b001 => 1,
        0b011 => 2,
        0b111 => 3,
        _ => 0,
    };
    (major, (fuses5 >> 24 & 3) as u8)
}

/// Why core 0 started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reset {
    /// Power, or the reset pin.
    PowerOn,
    Software,
    DeepSleep,
    Sdio,
    /// The watchdog in timer group 0 or 1.
    TimerWatchdog,
    /// The RTC watchdog, which `watchdog::start` uses.
    RtcWatchdog,
    /// The supply voltage was too low.
    BrownOut,
    Unknown(u8),
}

#[cfg(target_arch = "xtensa")]
pub fn reason() -> Reset {
    // SAFETY: reading this register changes nothing.
    decode_reason((unsafe { reg::read(RESET_STATE) } & 0x3F) as u8)
}

/// Whether this start came with everything in the clock part set back, the slow clock too. So nothing that was
/// kept with a time on that clock is right any more.
#[cfg(target_arch = "xtensa")]
pub fn slow_clock_restarted() -> bool {
    // SAFETY: reading this register changes nothing.
    resets_slow_clock((unsafe { reg::read(RESET_STATE) } & 0x3F) as u8)
}

/// Power or the reset pin, a low voltage, and the last stage of the RTC watchdog. The other two of its reasons
/// leave the clock part as it is.
#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
fn resets_slow_clock(code: u8) -> bool {
    matches!(code, 0x01 | 0x0F | 0x10)
}

#[cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]
fn decode_reason(code: u8) -> Reset {
    match code {
        0x01 => Reset::PowerOn,
        0x03 | 0x0C => Reset::Software,
        0x05 => Reset::DeepSleep,
        0x06 => Reset::Sdio,
        0x07 | 0x08 | 0x0B => Reset::TimerWatchdog,
        0x09 | 0x0D | 0x10 => Reset::RtcWatchdog,
        0x0F => Reset::BrownOut,
        other => Reset::Unknown(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_revisions() {
        let rev1 = 1 << 15;
        let rev2 = 1 << 20;
        let rev3 = 1 << 31;
        assert_eq!(decode_revision(0, 0, 0), (0, 0));
        assert_eq!(decode_revision(rev1, 0, 0), (1, 0));
        assert_eq!(decode_revision(rev1, rev2, 0), (2, 0));
        assert_eq!(decode_revision(rev1, rev2 | 1 << 24, rev3), (3, 1));
        // All other bits set must not matter.
        assert_eq!(decode_revision(!rev1, !(rev2 | 3 << 24), !rev3), (0, 0));
    }

    #[test]
    fn decodes_reset_reasons() {
        assert_eq!(decode_reason(1), Reset::PowerOn);
        assert_eq!(decode_reason(3), Reset::Software);
        assert_eq!(decode_reason(16), Reset::RtcWatchdog);
        assert_eq!(decode_reason(0), Reset::Unknown(0));
    }

    #[test]
    fn knows_which_resets_stop_the_slow_clock() {
        for code in 0..64 {
            let expected = [0x01, 0x0F, 0x10].contains(&code);
            assert_eq!(resets_slow_clock(code), expected, "{code}");
        }
    }
}
