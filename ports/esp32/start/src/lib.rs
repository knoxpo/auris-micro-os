//! Starts a program that is written with the `auris` package: sets up the chip, stores the
//! record of the last crash, and starts the threads that `app!` names. Once the program has
//! run for a while, it confirms a new version to the bootloader.
//!
//! `esp-hal` still does the first part. Nothing public here mentions it.
#![no_std]
#![cfg(target_arch = "xtensa")]

use core::fmt;

use auris_boot::Error;
use auris_chip_esp32::{
    LAYOUT,
    console::Console,
    flash::{self, RomFlash},
    watchdog,
};
use auris_kernel::{Duration, Priority, Stack, Thread, ThreadCx, spawn_raw, start};
use auris_kernel_esp32::{crash, flash::WindowedFlash};
use esp_hal::clock::CpuClock;

// Only for `espflash save-image`, which refuses a program without it.
esp_bootloader_esp_idf::esp_app_desc!();

/// How long a program must run before it counts as working.
const TRIAL: Duration = Duration::from_millis(5000);
/// The chip resets if the trial has not ended by then.
const TRIAL_LIMIT_SECONDS: u32 = 10;

unsafe extern "Rust" {
    /// Defined by `app!` in the program.
    static AURIS_APP_THREADS: &'static [&'static Thread];
}

#[doc(hidden)]
pub fn print(line: fmt::Arguments) {
    let _ = fmt::Write::write_fmt(&mut Console, line);
}

macro_rules! say {
    ($($part:tt)*) => { print(format_args!("{}\n", format_args!($($part)*))) };
}

#[cfg(feature = "panic-handler")]
#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    crash::on_panic(info)
}

#[esp_hal::main]
fn main() -> ! {
    let _peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    // The HAL has just moved the peripheral clock to 80 MHz and stopped the watchdog.
    Console::set_clock(80_000_000);
    watchdog::start(TRIAL_LIMIT_SECONDS);

    // SAFETY: nothing else uses flash commands, and the kernel has not started.
    match unsafe { crash::collect(&mut RomFlash::new()) } {
        Ok(None) => {}
        Ok(Some(r)) => say!(
            "last crash: {:?} in thread {:?}: {}",
            r.kind,
            r.thread,
            r.message.as_str()
        ),
        Err(e) => say!("could not store the crash record: {e:?}"),
    }

    static STACK: Stack<2048> = Stack::new();
    // SAFETY: only this thread gets the stack, because `main` runs once.
    unsafe {
        spawn_raw(
            "auris trial",
            Priority::MAX,
            (&raw const STACK).cast_mut().cast(),
            size_of_val(&STACK),
            end_trial,
            0,
        )
    }
    .expect("the first thread has room");
    // SAFETY: `app!` defines it with this type.
    start(unsafe { AURIS_APP_THREADS })
}

/// Tells the bootloader that this version works, if it is on trial. A program that panics
/// or hangs before this resets, and then the bootloader goes back to the last version.
extern "C" fn end_trial(_: usize) -> ! {
    // SAFETY: the entry function of a thread.
    let cx = unsafe { ThreadCx::new() };
    cx.sleep(TRIAL);
    if let Some(slot) = flash::running_slot() {
        // SAFETY: programs have no access to flash yet, so nothing else uses flash commands.
        let mut flash = WindowedFlash::new(&cx, unsafe { RomFlash::new() });
        match auris_boot::confirm(&mut flash, &LAYOUT, slot) {
            Ok(()) | Err(Error::NotOnTrial) => {}
            Err(e) => say!("could not confirm this version: {e:?}"),
        }
    }
    watchdog::stop();
    cx.exit()
}
