//! The processor clock.
//!
//! The 40 MHz crystal drives a PLL, and the processor runs from that. The PLL also gives the
//! peripheral clock, always 80 MHz, and the radio needs both later. So call [`set`] at start,
//! before anything uses a peripheral. Once the radio is on, [`set`] refuses.

use crate::{console::Console, cpu, radio, reg};

/// The peripheral clock after [`set`].
pub const PERIPHERAL_HZ: u32 = 80_000_000;

const CPU_PERIOD: usize = 0x3FF0_003C;
const OPTIONS: usize = 0x3FF4_8000;
const CLOCK_CONFIG: usize = 0x3FF4_8070;
const REGULATOR: usize = 0x3FF4_807C;
/// Two registers without a function of their own. The ROM, and the radio library later, look
/// there for the frequency of the crystal in MHz and of the peripheral clock in units of 4096 Hz.
/// Each half of the word holds the same number.
const CRYSTAL_NOTE: usize = 0x3FF4_80B0;
const PERIPHERAL_NOTE: usize = 0x3FF4_80B4;
const PRE_DIVIDER: usize = 0x3FF6_6000;
/// The ROM's delays multiply by this number of cycles per microsecond.
const ROM_CYCLES_PER_US: usize = 0x3FFE_01E0;
const FUSES5: usize = 0x3FF5_A014;

const SOURCE: u32 = 3 << 27;
const SOURCE_PLL: u32 = 1 << 27;
/// Forces the PLL and what it needs to stay off.
pub(crate) const PLL_OFF: u32 = 1 << 6 | 1 << 8 | 1 << 10 | 1 << 18;
const CRYSTAL_MHZ: u32 = 40;

/// The ROM's function for the analog registers, which have a bus of their own: block, host,
/// register, value.
const ROM_ANALOG_WRITE: usize = 0x4000_41A4;
type RomAnalogWrite = unsafe extern "C" fn(u8, u8, u8, u8);
/// Block and host of the PLL.
const PLL: (u8, u8) = (0x66, 4);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speed {
    Mhz160,
    Mhz240,
}

impl Speed {
    pub const fn mhz(self) -> u32 {
        match self {
            Speed::Mhz160 => 160,
            Speed::Mhz240 => 240,
        }
    }
}

/// What differs between the two speeds.
struct Settings {
    /// Core voltage, in steps. 4 is about 1.10 V and 7 about 1.25 V.
    voltage: u32,
    /// The registers of the PLL that set 320 or 480 MHz, as (register, value).
    pll: [(u8, u8); 3],
    /// Selects PLL / 2 for the processor.
    period: u32,
    mhz: u32,
}

/// Runs the processor from the PLL and sets the serial port for the new peripheral clock.
/// Time stands still for a moment, so start `timer` afterwards.
///
/// # Panics
/// If the radio is on, which needs the clocks to stay as they are.
pub fn set(speed: Speed) {
    let settings = match speed {
        Speed::Mhz160 => Settings {
            voltage: 4,
            pll: [(11, 0x43), (9, 0x84), (3, 32)],
            period: 1,
            mhz: 160,
        },
        Speed::Mhz240 => Settings {
            // The factory noted in the fuses how far this chip can stay below the maximum.
            // SAFETY: reading the register changes nothing. It only shows the fuses.
            voltage: 7 - (unsafe { reg::read(FUSES5) } >> 22 & 3),
            pll: [(11, 0xC3), (9, 0x74), (3, 28)],
            period: 2,
            mhz: 240,
        },
    };
    // The byte that is being sent would change its speed halfway.
    Console::flush();
    cpu::masked(|| {
        // In here, so that no other thread can switch the radio on in between.
        assert!(!radio::is_on(), "the radio needs the clock as it is");
        #[cfg(feature = "second-core")]
        assert!(
            !crate::second_core::is_released(),
            "set the clock before core 1 starts"
        );
        // SAFETY: `switch` runs from RAM, and nothing else runs meanwhile. The settings are the
        // ones that this chip needs with a 40 MHz crystal.
        unsafe { switch(&settings) }
    });
    Console::set_clock(PERIPHERAL_HZ);
}

/// Goes back to the crystal, as after power-on. A software reset does not do this.
pub(crate) fn use_crystal() {
    // SAFETY: as in `set`. The caller resets the chip next.
    cpu::masked(|| unsafe { crystal() });
}

/// # Safety
/// Interrupts must be masked.
#[inline(never)]
#[unsafe(link_section = ".rwtext.auris.crystal")]
unsafe extern "C" fn crystal() {
    // SAFETY: the crystal always runs. This is in RAM, so the flash, whose clock changes too, is
    // idle.
    unsafe {
        reg::write(CLOCK_CONFIG, reg::read(CLOCK_CONFIG) & !SOURCE);
        reg::write(PRE_DIVIDER, reg::read(PRE_DIVIDER) & !0x3FF);
        reg::write(ROM_CYCLES_PER_US, CRYSTAL_MHZ);
        reg::write(PERIPHERAL_NOTE, note(CRYSTAL_MHZ * 1_000_000 >> 12));
        // Reads back, to wait for the writes. A few cycles later the clock has changed.
        reg::read(CLOCK_CONFIG);
        cpu::wait(CRYSTAL_MHZ);
    }
}

/// # Safety
/// Interrupts must be masked, and `settings` must fit the chip.
#[inline(never)]
#[unsafe(link_section = ".rwtext.auris.clock")]
unsafe extern "C" fn switch(settings: &Settings) {
    // SAFETY: this is the only code that touches these registers. The PLL is not in use while it
    // changes, the voltage rises before the speed, and the ROM's function has this signature.
    unsafe {
        // A copy, because the compiler may have put the settings in flash.
        let settings = core::ptr::from_ref(settings).read_volatile();
        // The PLL may still be in use, after a software reset.
        crystal();

        let regulator = reg::read(REGULATOR) & !(7 << 11);
        reg::write(REGULATOR, regulator | settings.voltage << 11);
        reg::read(REGULATOR);
        cpu::wait(10 * CRYSTAL_MHZ);

        reg::write(OPTIONS, reg::read(OPTIONS) & !PLL_OFF);
        let write = core::mem::transmute::<usize, RomAnalogWrite>(ROM_ANALOG_WRITE);
        let (block, host) = PLL;
        // Calibration of the PLL, at its defaults.
        write(block, host, 0, 0x18);
        write(block, host, 1, 0x20);
        write(block, host, 4, 0x9A);
        write(block, host, 10, 0);
        write(block, host, 12, 0);
        // The frequency. Registers 2 and 5 only depend on the crystal.
        for (register, value) in settings.pll {
            write(block, host, register, value);
        }
        write(block, host, 2, 0);
        write(block, host, 5, 0xC6);
        // Time to lock.
        cpu::wait(160 * CRYSTAL_MHZ);

        reg::write(CPU_PERIOD, reg::read(CPU_PERIOD) & !3 | settings.period);
        reg::write(CLOCK_CONFIG, reg::read(CLOCK_CONFIG) & !SOURCE | SOURCE_PLL);
        reg::write(ROM_CYCLES_PER_US, settings.mhz);
        reg::write(CRYSTAL_NOTE, note(CRYSTAL_MHZ));
        reg::write(PERIPHERAL_NOTE, note(PERIPHERAL_HZ >> 12));
        reg::read(CLOCK_CONFIG);
        cpu::wait(settings.mhz);
    }
}

const fn note(value: u32) -> u32 {
    value << 16 | value
}

/// How fast the processor runs, to go back to it after light sleep.
#[cfg(feature = "light-sleep")]
pub(crate) fn speed() -> Speed {
    // SAFETY: reading changes nothing.
    match unsafe { reg::read(CPU_PERIOD) } & 3 {
        2 => Speed::Mhz240,
        _ => Speed::Mhz160,
    }
}
