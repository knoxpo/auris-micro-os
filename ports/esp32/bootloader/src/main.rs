//! The Auris bootloader for the ESP32. The ROM loads it from 0x1000 and jumps to `_start`.
//!
//! `auris-boot` decides which slot to start, and this file loads it and jumps to it. If none can start,
//! it waits for a program on the serial line. It leaves the clocks as the ROM set them.
//!
//! After deep sleep it does the same, with every check, but faster and without a word.
#![no_std]
#![no_main]

use core::{fmt::Write, panic::PanicInfo};

use auris_boot::{
    BOOTLOADER_MARK_LEN, Choice, Flash,
    recovery::{MAX_REPLY, MAX_REQUEST, Next, Recovery, Reply, next},
};
use auris_chip_esp32::{
    FLASH, LAYOUT,
    console::Console,
    flash::{self, FlashError, RomFlash},
    image::{self, HEADER_LEN, Header, Load, SEGMENT_HEADER_LEN},
    serial, sleep, watchdog,
};
use auris_link::{Receiver, Writer, encode, room};

/// Goes up by one with each change of the bootloader that a program could need. The manifest of an
/// update names the oldest one that will do.
const NUMBER: u32 = 1;

/// `boot.x` puts it where `image::bootloader_number` looks.
#[used]
#[unsafe(link_section = ".auris.number")]
static MARK: [u32; BOOTLOADER_MARK_LEN / 4] = auris_boot::bootloader_mark(NUMBER);

/// Long enough to check and load the largest image, and for firmware to take over. In recovery, the
/// computer has to send a request within this time.
const START_SECONDS: u32 = 9;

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
    let mut slept = sleep::woken();
    let fast = slept.is_some();
    if fast {
        // The check of the program takes most of the time. If this goes wrong, the watchdog restarts, and
        // that is no wake-up any more.
        sleep::begin_fast_start();
    } else {
        say!(
            "\nAuris bootloader {}, number {NUMBER}",
            env!("CARGO_PKG_VERSION")
        );
        #[cfg(feature = "signed-start")]
        auris_chip_esp32::signed_start::show();
    }
    // SAFETY: only this code is running: one core, no interrupts, and nothing in flash is in use.
    let mut flash = unsafe {
        flash::unmap_all();
        RomFlash::new()
    };
    if let Err(e) = flash.configure(FLASH.visible) {
        halt(format_args!("flash setup failed: {e:?}"));
    }

    let choice = loop {
        match next(auris_boot::choose(&mut flash, &LAYOUT)) {
            Next::Start(choice) => break choice,
            Next::Recover => {
                recover(&mut flash);
                slept = None;
            }
            Next::Retry(e) => halt(format_args!("cannot start: {e:?}")),
        }
    };
    if slept != Some(choice.slot) {
        // This is no wake-up for the program that starts, and it may not know that its pins were held.
        sleep::forget();
        let [major, minor, patch] = choice.image.version;
        say!(
            "slot {:?}, version {major}.{minor}.{patch}, {:?}",
            choice.slot,
            choice.reason
        );
    }

    match load(&mut flash, &choice) {
        Ok(entry) => {
            Console::flush();
            if fast {
                sleep::end_fast_start();
            }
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

/// Takes a program from the serial line, and returns when one is in a slot.
///
/// Only a request in an undamaged frame feeds the watchdog. Without one, the chip restarts and
/// checks the slots again, in case they were only read wrongly.
fn recover(flash: &mut RomFlash) {
    say!("no program can start, waiting for `auris ota recover`");
    watchdog::feed();
    let mut line = Receiver::<{ room(MAX_REQUEST) }>::new();
    let mut recovery = Recovery::new(&LAYOUT, NUMBER);
    loop {
        let Some(frame) = serial::poll().and_then(|byte| line.take(byte)) else {
            continue;
        };
        let Some(reply) = recovery.answer(flash, frame.kind, frame.message) else {
            continue;
        };
        watchdog::feed();
        let mut buffer = [0; room(MAX_REPLY)];
        let write = |to: &mut Writer| reply.write(&mut |bytes| to.put(bytes));
        if let Ok(bytes) = encode(&mut buffer, reply.kind(), frame.number, write) {
            while !Console::send_together(bytes) {}
        }
        if reply == Reply::Starts {
            return;
        }
    }
}

/// Says what is wrong and lets the watchdog try again. The serial mode in the ROM always works.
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
