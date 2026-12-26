//! Bare start: reports the chip and the reset reason, tests the memory map, then confirms
//! itself to the bootloader. Links no Espressif package.
#![no_std]
#![no_main]

use core::panic::PanicInfo;

use auris_boot::Error;
use auris_chip_esp32::{
    LAYOUT,
    flash::{self, RomFlash},
    reset, watchdog,
};
use auris_runtime_esp32::println;

auris_runtime_esp32::entry!(main);

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    auris_runtime_esp32::on_panic(info)
}

/// How long firmware on trial has to confirm itself.
const TRIAL_SECONDS: u32 = 5;

/// Left alone below the stack pointer, for the functions that the test calls.
const STACK_ROOM: usize = 2048;
/// The runtime allows no write to 64 bytes that start on a multiple of 64 at the end of the stack.
const STACK_GUARD: usize = 128;

unsafe extern "C" {
    static _iram_end: u32;
    static _bss_end: u32;
    static _upper_end: u32;
}

struct Region {
    name: &'static str,
    /// Everything that section 5.3 of the plan gives to this region.
    start: usize,
    end: usize,
    /// The part that nothing uses now, so it can be overwritten.
    free: (usize, usize),
}

fn regions() -> [Region; 5] {
    let here = 0u32;
    let stack = &raw const here as usize & !3;
    let region = |name, start, end, free| Region {
        name,
        start,
        end,
        free,
    };
    let iram_end = &raw const _iram_end as usize;
    let bss_end = &raw const _bss_end as usize;
    let upper_end = &raw const _upper_end as usize;
    [
        region(
            "Bluetooth data RAM",
            0x3FFB_0000,
            0x3FFC_0000,
            (0x3FFB_0000, 0x3FFC_0000),
        ),
        region(
            "main data RAM",
            0x3FFC_0000,
            0x3FFE_0000,
            (bss_end + STACK_GUARD, stack - STACK_ROOM),
        ),
        region(
            "upper data RAM",
            0x3FFE_7E30,
            0x4000_0000,
            (upper_end, 0x4000_0000),
        ),
        region(
            "instruction RAM",
            0x4008_0400,
            0x400A_0000,
            (iram_end, 0x400A_0000),
        ),
        // The bootloader's code was here. The plan does not count it.
        region(
            "cache RAM of core 1",
            0x4007_8000,
            0x4008_0000,
            (0x4007_8000, 0x4008_0000),
        ),
    ]
}

/// Fills all regions before it reads any of them back, so two addresses for the same memory
/// would show up. The second round uses the opposite of every bit. Returns the bad words.
fn test_memory(regions: &[Region; 5]) -> [usize; 5] {
    let mut bad = [0; 5];
    for flip in [0, !0] {
        let pattern = |at: usize| (at as u32).wrapping_mul(0x9E37_79B9) ^ flip;
        for at in regions.iter().flat_map(|r| (r.free.0..r.free.1).step_by(4)) {
            // SAFETY: the free part of a region is memory that nothing uses, and it starts
            // and ends on a whole word.
            unsafe { (at as *mut u32).write_volatile(pattern(at)) };
        }
        for (r, bad) in regions.iter().zip(&mut bad) {
            for at in (r.free.0..r.free.1).step_by(4) {
                // SAFETY: as above, and the loop before has written it.
                let read = unsafe { (at as *const u32).read_volatile() };
                *bad += usize::from(read != pattern(at));
            }
        }
    }
    bad
}

/// Tells the bootloader that this version works.
fn confirm() {
    let Some(slot) = flash::running_slot() else {
        println!("not started from an Auris slot, nothing to confirm");
        return;
    };
    // SAFETY: nothing else in this program uses flash commands, the second core was never
    // started and no interrupt is enabled.
    let mut flash = unsafe { RomFlash::new() };
    match auris_boot::confirm(&mut flash, &LAYOUT, slot) {
        Ok(()) => println!("slot {slot:?}: confirmed"),
        Err(Error::NotOnTrial) => println!("slot {slot:?}: not on trial"),
        Err(e) => println!("slot {slot:?}: could not confirm: {e:?}"),
    }
}

fn main() -> ! {
    watchdog::start(TRIAL_SECONDS);

    let (major, minor) = reset::revision();
    println!("\n{} {}", auris_kernel::NAME, auris_kernel::VERSION);
    println!("chip revision: {major}.{minor}");
    println!("reset reason: {:?}", reset::reason());

    let regions = regions();
    let bad = test_memory(&regions);
    for (r, bad) in regions.iter().zip(bad) {
        println!(
            "{}: {:08x} to {:08x}, {} bytes, {} tested, {bad} bad words",
            r.name,
            r.start,
            r.end,
            r.end - r.start,
            r.free.1 - r.free.0,
        );
    }

    if cfg!(feature = "fail-trial") {
        println!("fail-trial build: hanging on purpose");
        loop {
            core::hint::spin_loop();
        }
    }
    if bad == [0; 5] {
        confirm();
        watchdog::stop();
        println!("bare start done");
    } else {
        println!("self-test failed, not confirming");
    }
    loop {
        core::hint::spin_loop();
    }
}
