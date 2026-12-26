//! The Auris bootloader for the ESP32. The ROM loads it from 0x1000 and jumps to `_start`.
//!
//! `auris-boot` decides which slot to start. This file loads that slot and jumps to it.
//! It leaves the clocks as the ROM set them, so firmware sets up its own.
#![no_std]
#![no_main]

use core::{fmt::Write, panic::PanicInfo};

use auris_boot::{Choice, Flash};
use auris_chip_esp32::{
    LAYOUT,
    console::Console,
    flash::{self, FlashError, RomFlash},
    image::{self, HEADER_LEN, Header, Load, SEGMENT_HEADER_LEN},
    watchdog,
};

/// Long enough to check and load the largest image, and for firmware to take over.
const START_SECONDS: u32 = 9;
const FLASH_SIZE: u32 = 4 * 1024 * 1024;

macro_rules! say {
    ($($part:tt)*) => {{ let _ = writeln!(Console, $($part)*); }};
}

unsafe extern "C" {
    static mut _bss_start: u32;
    static mut _bss_end: u32;
}

enum LoadError {
    Flash(FlashError),
    Image(image::Error),
}

impl From<FlashError> for LoadError {
    fn from(e: FlashError) -> Self {
        LoadError::Flash(e)
    }
}

impl From<image::Error> for LoadError {
    fn from(e: image::Error) -> Self {
        LoadError::Image(e)
    }
}

#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    // SAFETY: the linker script puts only unused memory between these two, and no
    // static has been used yet.
    unsafe {
        let mut word = &raw mut _bss_start;
        while word < &raw mut _bss_end {
            word.write_volatile(0);
            word = word.add(1);
        }
    }
    watchdog::stop_rom_timer();
    watchdog::start(START_SECONDS);
    say!("\nAuris bootloader {}", env!("CARGO_PKG_VERSION"));

    // SAFETY: only this code is running: one core, interrupts not set up, nothing in flash
    // in use.
    let mut flash = unsafe {
        flash::unmap_all();
        RomFlash::new()
    };
    if let Err(e) = flash.configure(FLASH_SIZE) {
        halt(format_args!("flash setup failed: {e:?}"));
    }

    let choice = match auris_boot::choose(&mut flash, &LAYOUT) {
        Ok(choice) => choice,
        Err(e) => halt(format_args!("cannot start: {e:?}")),
    };
    let [major, minor, patch] = choice.image.version;
    say!(
        "slot {:?}, version {major}.{minor}.{patch}, {:?}",
        choice.slot,
        choice.reason
    );

    match load(&mut flash, &choice) {
        Ok(entry) => {
            Console::flush();
            // SAFETY: `load` checked that the entry point is in memory it just filled, and
            // the hash of the whole image matched.
            unsafe {
                flash::cache_on();
                core::mem::transmute::<usize, extern "C" fn() -> !>(entry as usize)()
            }
        }
        Err(LoadError::Flash(e)) => halt(format_args!("cannot read the image: {e:?}")),
        Err(LoadError::Image(e)) => halt(format_args!("cannot load the image: {e:?}")),
    }
}

/// Puts every segment where it belongs and returns the entry point.
fn load(flash: &mut RomFlash, choice: &Choice) -> Result<u32, LoadError> {
    let slot = LAYOUT.slot(choice.slot);
    let mut bytes = [0; HEADER_LEN as usize];
    flash.read(slot, &mut bytes)?;
    let header = Header::parse(&bytes)?;

    let mut at = HEADER_LEN;
    for _ in 0..header.segments {
        let mut bytes = [0; SEGMENT_HEADER_LEN as usize];
        flash.read(slot + at, &mut bytes)?;
        let (load, next) = image::plan(&bytes, slot, at, choice.image.length)?;
        match load {
            // SAFETY: `plan` only allows aligned memory set aside for firmware.
            Load::Copy {
                address,
                flash: from,
                length,
            } => unsafe {
                flash.read_to(from, address as *mut u32, length)?;
            },
            // SAFETY: the cache is off until just before the jump.
            Load::Map {
                address,
                flash: from,
                pages,
            } => unsafe {
                flash::map(address, from, pages)?;
            },
            Load::Skip => {}
        }
        at = next;
    }
    Ok(header.entry)
}

/// Says what is wrong and lets the watchdog try again. Serial recovery always works,
/// because it is in the ROM.
fn halt(why: core::fmt::Arguments) -> ! {
    say!("{why}");
    loop {
        core::hint::spin_loop();
    }
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    halt(format_args!("bootloader {info}"))
}
