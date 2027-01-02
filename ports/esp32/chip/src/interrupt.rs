//! The interrupt matrix: which peripheral raises which of the processor's 32 interrupt lines.
//! The level of each line is fixed in silicon. Handlers are up to `auris-runtime-esp32`.

/// The lines of each level, starting with level 1. Level 4 and 5 are for this port alone, and no
/// Rust code may handle them.
pub const LINES: [u32; 5] = [
    0x0006_37FF,
    0x0038_0000,
    0x28C0_8800,
    0x5300_0000,
    0x8401_0000,
];

/// The lines of level 1 to 3 that a peripheral can hold until it was served. The others belong to
/// the processor itself or only see an edge.
pub const PERIPHERAL_LINES: u32 = 0x0006_333F | 0x0038_0000 | 0x0880_0000;

/// The radio library expects these for itself.
pub const RADIO_LINES: u32 = 1 << 5 | 1 << 7 | 1 << 8;

/// Something that can interrupt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source(u32);

impl Source {
    /// The alarm of `timer`.
    pub const TIMER: Self = Self(14);
    /// The alarm of `second_timer`.
    pub const SECOND_TIMER: Self = Self(15);
    /// The edges that `pin` watches, for all pins together.
    pub const PINS: Self = Self(22);
    /// Requests by software, which [`raise`](Self::raise) makes. The runtime uses the first one. The second one
    /// stops core 1 for a flash write, so a program that has started core 1 cannot use it.
    pub const SOFTWARE: [Self; 4] = [Self(24), Self(25), Self(26), Self(27)];
    /// The input of `serial`.
    pub const SERIAL: Self = Self(34);
    /// The two buses of `i2c`.
    pub const I2C: [Self; 2] = [Self(49), Self(50)];
    /// UART1 and UART2.
    pub const UART: [Self; 2] = [Self(35), Self(36)];
    /// SPI2 and SPI3.
    pub const SPI: [Self; 2] = [Self(30), Self(31)];
    /// All channels of `rmt` together.
    pub const RMT: Self = Self(47);

    /// Raises this line of core 0 from now on.
    ///
    /// # Safety
    /// The line must have a handler once it is enabled, and no other source.
    #[cfg(target_arch = "xtensa")]
    #[cfg_attr(feature = "second-core", track_caller)]
    pub unsafe fn connect(self, line: u32) {
        const LINE_OF_SOURCE_0: usize = 0x3FF0_0104;
        #[cfg(feature = "second-core")]
        crate::second_core::check_source(self);
        // SAFETY: each source has its own register, and only this module makes sources.
        unsafe { crate::reg::write(LINE_OF_SOURCE_0 + 4 * self.0 as usize, line) };
    }

    /// The register of a software request.
    #[cfg(target_arch = "xtensa")]
    #[inline(always)]
    #[cfg_attr(feature = "second-core", track_caller)]
    fn request(self) -> usize {
        #[cfg(feature = "second-core")]
        crate::second_core::check_source(self);
        debug_assert!(Self::SOFTWARE.contains(&self));
        0x3FF0_00DC + 4 * (self.0 & 3) as usize
    }

    /// Raises one of [`SOFTWARE`](Self::SOFTWARE), until [`clear`](Self::clear). It arrives a few
    /// cycles later.
    #[cfg(target_arch = "xtensa")]
    #[inline(always)]
    #[cfg_attr(feature = "second-core", track_caller)]
    pub fn raise(self) {
        // SAFETY: the address is always one of the four request registers.
        unsafe { crate::reg::write(self.request(), 1) };
    }

    /// Ends the request, and waits until the processor no longer sees it.
    #[cfg(target_arch = "xtensa")]
    #[inline(always)]
    #[cfg_attr(feature = "second-core", track_caller)]
    pub fn clear(self) {
        // SAFETY: as in `raise`. Reading back waits for the write.
        unsafe {
            crate::reg::write(self.request(), 0);
            crate::reg::read(self.request());
        }
    }

    /// Whether [`raise`](Self::raise) was called and [`clear`](Self::clear) was not.
    #[cfg(target_arch = "xtensa")]
    #[inline(always)]
    pub fn is_raised(self) -> bool {
        // SAFETY: as in `raise`. Reading changes nothing.
        unsafe { crate::reg::read(self.request()) != 0 }
    }
}

/// The line that only software raises, among those for the radio library.
#[cfg(target_arch = "xtensa")]
pub const RADIO_SOFTWARE_LINE: u32 = 7;

/// Raises [`RADIO_SOFTWARE_LINE`]. The runtime clears it before it calls the handler.
#[cfg(target_arch = "xtensa")]
#[inline(always)]
pub fn raise_radio_software_line() {
    // SAFETY: the processor accepts this for its two software lines, and it only raises one.
    unsafe {
        core::arch::asm!("wsr.intset {0}", "rsync", in(reg) 1u32 << RADIO_SOFTWARE_LINE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_have_one_level_each() {
        let mut seen = 0;
        for lines in LINES {
            assert_eq!(seen & lines, 0);
            seen |= lines;
        }
        // All but the one that cannot be masked.
        assert_eq!(seen, !(1 << 14));
        assert_eq!(PERIPHERAL_LINES & !(LINES[0] | LINES[1] | LINES[2]), 0);
        // Timers, software, profiling and edges.
        for line in [6, 7, 10, 11, 15, 22, 29] {
            assert_eq!(PERIPHERAL_LINES & 1 << line, 0);
        }
    }
}
