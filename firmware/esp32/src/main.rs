//! Bare start (PRD steps 0.3 and 0.4): reports the chip, the reset reason and the memory
//! map, then confirms itself to the bootloader.
#![no_std]
#![no_main]

use core::{mem::MaybeUninit, ptr};

use auris_boot::Error;
use auris_port_esp32::{
    LAYOUT,
    console::Console,
    flash::{self, RomFlash},
    watchdog,
};
use esp_backtrace as _;
use esp_hal::{delay::Delay, efuse, main, ram, rtc_cntl, system::Cpu};
use esp_println::println;

esp_bootloader_esp_idf::esp_app_desc!();

/// How long firmware on trial has to confirm itself.
const TRIAL_SECONDS: u32 = 5;

const UPPER_RAM_WORDS: usize = 96 * 1024 / 4;

/// Claims all of the upper data RAM in PRD 5.3, so the link fails if it is smaller.
#[ram(reclaimed)]
static mut UPPER_RAM: MaybeUninit<[u32; UPPER_RAM_WORDS]> = MaybeUninit::uninit();

unsafe extern "C" {
    static _data_start: u8;
    static _bss_end: u8;
    static _stack_start_cpu0: u8;
}

/// Writes a different value to every word, then reads them all back. Returns the bad words.
fn check_upper_ram(start: *mut u32) -> usize {
    let pattern = |i: usize| (i as u32).wrapping_mul(0x9E37_79B9) ^ 0xA5A5_5A5A;
    for i in 0..UPPER_RAM_WORDS {
        // SAFETY: `start` covers UPPER_RAM_WORDS words that only this function uses.
        unsafe { start.add(i).write_volatile(pattern(i)) };
    }
    (0..UPPER_RAM_WORDS)
        // SAFETY: as above, and every word was written by the loop before.
        .filter(|&i| unsafe { start.add(i).read_volatile() } != pattern(i))
        .count()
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

#[main]
fn main() -> ! {
    let _peripherals = esp_hal::init(esp_hal::Config::default());

    // The HAL has just moved the peripheral clock to 80 MHz and stopped the watchdog.
    Console::set_clock(80_000_000);
    watchdog::start(TRIAL_SECONDS);

    let revision = efuse::chip_revision();
    println!();
    println!("{} {}", auris_kernel::NAME, auris_kernel::VERSION);
    println!("chip revision: {}.{}", revision.major, revision.minor);
    println!("reset reason: {:?}", rtc_cntl::reset_reason(Cpu::ProCpu));

    println!(
        "main data RAM: statics {:p} to {:p}, stack top {:p}",
        &raw const _data_start, &raw const _bss_end, &raw const _stack_start_cpu0,
    );
    let upper = ptr::addr_of_mut!(UPPER_RAM).cast::<u32>();
    let bad = check_upper_ram(upper);
    println!(
        "upper data RAM: {} bytes at {:p}, {} bad words",
        UPPER_RAM_WORDS * 4,
        upper,
        bad
    );

    if cfg!(feature = "fail-trial") {
        println!("fail-trial build: hanging on purpose");
        loop {
            core::hint::spin_loop();
        }
    }
    if bad == 0 {
        confirm();
        watchdog::stop();
        println!("bare start done");
    } else {
        println!("self-test failed, not confirming");
    }

    let delay = Delay::new();
    loop {
        delay.delay_millis(1000);
    }
}
