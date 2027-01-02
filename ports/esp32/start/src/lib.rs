//! Starts a program that is written with the `auris` package: stores the record of the last
//! crash, and starts the threads that `app!` names. Once the program has run for a while, it
//! confirms a new version to the bootloader, if there are two slots. With a supervisor, that
//! decides when. `auris-runtime-esp32` has set up the chip before.
#![no_std]
#![cfg(target_arch = "xtensa")]

use auris_boot::Error;
use auris_chip_esp32::{
    LAYOUT,
    flash::{self, FlashError, RomFlash},
    watchdog,
};
use auris_crash::Record;
use auris_kernel::{Priority, Stack, Thread, ThreadCx, spawn_raw, start};
use auris_kernel_esp32::{crash, flash::WindowedFlash};
#[doc(hidden)]
pub use auris_runtime_esp32::print;
use auris_runtime_esp32::println;
use auris_supervisor::{Supervisor, TRIAL};

mod supervisor;

#[cfg(feature = "settings")]
pub mod settings;
#[cfg(feature = "storage")]
pub mod storage;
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

/// The chip resets if the trial has not ended by then.
const TRIAL_LIMIT_SECONDS: u32 = 10;

unsafe extern "Rust" {
    /// Defined by `app!` in the program.
    static AURIS_APP_THREADS: &'static [&'static Thread];
    /// So is this. The linker sees that it is `None`, and leaves the supervisor out.
    static AURIS_APP_SUPERVISOR: Option<&'static Supervisor>;
}

#[cfg(feature = "panic-handler")]
#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    on_panic(info)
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

    // SAFETY: `app!` defines it with this type.
    if unsafe { AURIS_APP_SUPERVISOR }.is_some() {
        // It feeds the watchdog as soon as the kernel runs.
        watchdog::start(TRIAL_LIMIT_SECONDS);
        static STACK: Stack<3072> = Stack::new();
        spawn("auris supervisor", &STACK, supervise);
    } else if TRIALS {
        static STACK: Stack<2048> = Stack::new();
        spawn("auris trial", &STACK, end_trial);
    } else {
        watchdog::stop();
    }
    // SAFETY: `app!` defines it with this type.
    start(unsafe { AURIS_APP_THREADS })
}

/// Adds the thread of the system. `main` calls this once, and gives it a stack of its own.
fn spawn<const N: usize>(
    name: &'static str,
    stack: &'static Stack<N>,
    entry: extern "C" fn(usize) -> !,
) {
    // SAFETY: only this thread gets the stack, because `main` runs once.
    unsafe {
        spawn_raw(
            name,
            Priority::MAX,
            core::ptr::from_ref(stack).cast_mut().cast(),
            N,
            entry,
            0,
        )
    }
    .expect("the first thread has room");
}

extern "C" fn supervise(_: usize) -> ! {
    // SAFETY: the entry function of a thread, and `app!` defines the static with this type.
    let (cx, supervisor) = unsafe { (ThreadCx::new(), AURIS_APP_SUPERVISOR) };
    supervisor::run(cx, supervisor.expect("`main` has seen it"))
}

/// Tells the bootloader that this version works, if it is on trial. A program that panics
/// or hangs before this resets, and then the bootloader goes back to the last version.
extern "C" fn end_trial(_: usize) -> ! {
    // SAFETY: the entry function of a thread.
    let cx = unsafe { ThreadCx::new() };
    cx.sleep(TRIAL);
    if let Err(e) = confirm(&cx) {
        println!("could not confirm this version: {e:?}");
    }
    watchdog::stop();
    cx.exit()
}

fn confirm(cx: &ThreadCx) -> Result<(), Error<FlashError>> {
    let Some(slot) = flash::running_slot() else {
        return Ok(());
    };
    // SAFETY: every other user of flash goes through a `WindowedFlash` too.
    let mut flash = WindowedFlash::new(cx, unsafe { RomFlash::new() });
    match auris_boot::confirm(&mut flash, &LAYOUT, slot) {
        Err(Error::NotOnTrial) => Ok(()),
        result => result,
    }
}

/// See `auris::crash_record`.
pub fn crash_record(cx: &ThreadCx, newer: u32) -> Option<Record> {
    // SAFETY: every other user of flash goes through a `WindowedFlash` too.
    let mut flash = WindowedFlash::new(cx, unsafe { RomFlash::new() });
    crash::AREA.nth_latest(&mut flash, newer).ok().flatten()
}

// At the end, because messages of a panic hold line numbers. So a program without these features stays the
// same to the byte.
#[cfg(any(
    all(feature = "shell", not(feature = "shell-off")),
    feature = "update",
    feature = "clock"
))]
mod cable;
#[cfg(feature = "clock")]
pub mod clock;
pub mod io;
#[cfg(feature = "sleep")]
pub mod itself;
#[cfg(feature = "light-sleep")]
pub mod light;
#[cfg(feature = "schedule")]
pub mod schedule;
#[cfg(feature = "shell")]
pub mod shell;
#[cfg(feature = "sleep")]
pub mod sleep;

#[cfg(feature = "log")]
pub mod log;

/// What the log still holds is sent before the report. It often says what led to it.
#[cfg(feature = "panic-handler")]
#[inline(always)]
fn on_panic(info: &core::panic::PanicInfo) -> ! {
    #[cfg(feature = "log")]
    crash::on_panic_after(info, log::send_the_rest);
    #[cfg(not(feature = "log"))]
    crash::on_panic(info)
}

// At the end, so that no line number of a panic above changes in a program without tests.
/// For `auris::test` and `auris::bench`.
#[doc(hidden)]
pub use auris_chip_esp32::{cpu::cycles, pin::outputs_off};
