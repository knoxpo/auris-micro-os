//! Starts a program that is written with the `auris` package: stores the record of the last
//! crash, and starts the threads that `app!` names. Once the program has run for a while, it
//! confirms a new version to the bootloader, if there are two slots. `auris-runtime-esp32` has set
//! up the chip before.
#![no_std]
#![cfg(target_arch = "xtensa")]

use auris_boot::Error;
use auris_chip_esp32::{
    LAYOUT,
    flash::{self, RomFlash},
    watchdog,
};
use auris_kernel::{Duration, Priority, Stack, Thread, ThreadCx, spawn_raw, start};
use auris_kernel_esp32::{crash, flash::WindowedFlash};
#[doc(hidden)]
pub use auris_runtime_esp32::print;
use auris_runtime_esp32::println;

#[cfg(feature = "update")]
pub mod update;

/// What the board module is made of.
pub mod wiring {
    use auris_chip_esp32::i2c::{Bus, Config};
    pub use auris_chip_esp32::{
        i2c::Error as I2cError,
        pin::{Input, Output, Pin, Pull},
        wiring::pin,
    };
    pub use auris_kernel_esp32::{
        adc::{AnalogError, AnalogPin},
        i2c::{I2cBus, ThreadBus},
    };

    /// `number` is that of the chip's I2C controller.
    ///
    /// # Panics
    /// If there is no such controller, or as [`I2cBus::new`] does.
    pub const fn i2c_bus(number: u8, sda: Pin, scl: Pin, frequency_hz: u32) -> I2cBus {
        let bus = match number {
            0 => Bus::Zero,
            1 => Bus::One,
            _ => panic!("the chip has no such bus"),
        };
        I2cBus::new(bus, scl, sda, Config::new(frequency_hz))
    }

    /// Swapped lines would look like a missing device, so the compiler checks them.
    const _: () = {
        let (clock, data) = i2c_bus(0, pin(21), pin(22), 100_000).__lines();
        assert!(data.number() == 21 && clock.number() == 22);
    };
}

auris_runtime_esp32::entry!(main);

/// How long a program must run before it counts as working.
const TRIAL: Duration = Duration::from_millis(5000);
/// The chip resets if the trial has not ended by then.
const TRIAL_LIMIT_SECONDS: u32 = 10;

unsafe extern "Rust" {
    /// Defined by `app!` in the program.
    static AURIS_APP_THREADS: &'static [&'static Thread];
}

#[cfg(feature = "panic-handler")]
#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    crash::on_panic(info)
}

fn main() -> ! {
    // Without slot B there is no other version to go back to, so there is no trial.
    const TRIALS: bool = LAYOUT.slot_b.is_some();
    if TRIALS {
        watchdog::start(TRIAL_LIMIT_SECONDS);
    }

    // SAFETY: nothing else uses flash commands, and the kernel has not started.
    match unsafe { crash::collect(&mut RomFlash::new()) } {
        Ok(None) => {}
        Ok(Some(r)) => println!(
            "last crash: {:?} in thread {:?}: {}",
            r.kind,
            r.thread,
            r.message.as_str()
        ),
        Err(e) => println!("could not store the crash record: {e:?}"),
    }

    if TRIALS {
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
    } else {
        watchdog::stop();
    }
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
        // SAFETY: all other users of flash, such as `update`, go through a `WindowedFlash` too.
        let mut flash = WindowedFlash::new(&cx, unsafe { RomFlash::new() });
        match auris_boot::confirm(&mut flash, &LAYOUT, slot) {
            Ok(()) | Err(Error::NotOnTrial) => {}
            Err(e) => println!("could not confirm this version: {e:?}"),
        }
    }
    watchdog::stop();
    cx.exit()
}
