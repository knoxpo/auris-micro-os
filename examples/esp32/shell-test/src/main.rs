//! A program with a shell, which prints text on the same line all the time. A second thread asks for the
//! cable too, and does not get it. `scripts/shell_test.sh` sends commands, and measures.
#![no_std]
#![no_main]

use auris::{Duration, ThreadCx, println};
use auris_chip_esp32::{reset, timer};

#[cfg(feature = "shell")]
mod with_shell {
    use auris::{
        Duration, ThreadCx,
        shell::{self, Access, Commands},
    };

    #[cfg(feature = "key")]
    const ACCESS: Access = Access::new(
        "shell-test",
        &[(2, include_bytes!(concat!(env!("OUT_DIR"), "/key.pub")))],
    );
    #[cfg(not(feature = "key"))]
    const ACCESS: Access = Access::new("shell-test", &[]);

    #[cfg(not(any(
        feature = "commands",
        feature = "settings",
        feature = "files",
        feature = "tree"
    )))]
    const COMMANDS: &Commands = shell::commands![];
    #[cfg(feature = "settings")]
    const COMMANDS: &Commands = {
        use super::settings::{get, set, settings, unset};
        shell::commands![settings, get, set, unset]
    };
    #[cfg(all(feature = "tree", not(any(feature = "files", feature = "key"))))]
    const COMMANDS: &Commands = {
        use super::tree::{cat, ls, stat};
        shell::commands![ls, cat, stat]
    };
    // Nobody measures this one, so it can have `pins` to compare with.
    #[cfg(all(feature = "tree", feature = "key", not(feature = "files")))]
    const COMMANDS: &Commands = {
        use super::{
            board::pins,
            tree::{cat, ls, stat},
        };
        shell::commands![ls, cat, stat, pins]
    };
    #[cfg(all(feature = "tree", feature = "files"))]
    const COMMANDS: &Commands = {
        use super::{
            storage::{cp, mkdir, mv, rm, space, write},
            tree::{cat, ls, stat},
        };
        shell::commands![ls, cat, stat, write, cp, mv, rm, mkdir, space]
    };
    #[cfg(all(feature = "files", not(feature = "tree")))]
    const COMMANDS: &Commands = {
        use super::storage::{cat, cp, ls, mkdir, mv, rm, space, write};
        shell::commands![ls, cat, write, cp, mv, rm, mkdir, space]
    };
    #[cfg(all(feature = "commands", not(feature = "settings")))]
    const COMMANDS: &Commands = {
        use super::{
            board::pins,
            commands::{count, fail, repeat, wait},
        };
        shell::commands![count, fail, pins, repeat, wait]
    };

    #[cfg(not(feature = "updates"))]
    #[auris::thread(priority = 2, stack = shell::STACK)]
    pub fn console(cx: ThreadCx) -> ! {
        shell::over_cable(cx, &ACCESS, COMMANDS)
    }

    /// It takes no update, because it has no key. But it keeps its security epoch in the settings.
    #[cfg(feature = "updates")]
    #[auris::thread(priority = 2, stack = auris::update::STACK)]
    pub fn console(cx: ThreadCx) -> ! {
        use auris::update::{self, Epoch, Product};
        const PRODUCT: Product = Product {
            name: "shell-test",
            board_revision: 1,
            epoch: Epoch::new(3),
            keys: &[],
        };
        update::with_shell(cx, &PRODUCT, || Ok(()), &ACCESS, COMMANDS)
    }

    #[auris::thread(priority = 3, stack = shell::STACK)]
    pub fn second(cx: ThreadCx) -> ! {
        cx.sleep(Duration::from_millis(700));
        shell::over_cable(cx, &ACCESS, COMMANDS)
    }

    #[cfg(feature = "log")]
    #[auris::thread(priority = 4, stack = auris::log::STACK)]
    pub fn logs(cx: ThreadCx) -> ! {
        auris::log::over_cable(cx)
    }
}

#[cfg(feature = "settings")]
mod settings {
    use auris::settings::Text;

    auris::settings! {
        /// In percent.
        brightness: u8 = 40,
        offset: i16 = -5,
        night: bool = false,
        name: Text<16> = Text::new("Lamp"),
    }
}

#[cfg(feature = "files")]
auris::storage!();
#[cfg(all(feature = "tree", feature = "files"))]
auris::tree!(board, storage);
#[cfg(all(feature = "tree", not(feature = "files")))]
auris::tree!(board);

/// What the commands for files find.
#[cfg(feature = "files")]
mod volumes {
    use auris::ThreadCx;

    use super::storage::{self, Error, File, Open};

    /// Mounts two of the volumes, each with a file that fills a part of it. Returns one that stays open. In flash,
    /// another test may have left something else, which is lost.
    pub fn prepare(cx: &ThreadCx) -> Result<File<'_>, Error> {
        for (volume, lines) in [
            (storage::volume!("data"), 192),
            (storage::volume!("scratch"), 24),
        ] {
            let files = match volume.mount(cx) {
                // Lite and Nano have no room for volumes in flash.
                Err(Error::DiskOutside) => continue,
                Err(_) => volume.format(cx)?,
                Ok(files) => files,
            };
            let mut file = files.open(cx, "big", Open::Replace)?;
            for _ in 0..lines {
                file.write(&[b'.'; 63])?;
                file.write(b"\n")?;
            }
            file.close()?;
        }
        let scratch = storage::mount!(cx, "scratch")?;
        scratch.put(cx, "held", b"\x1b[2J")?;
        scratch.open(cx, "held", Open::Read)
    }
}

// The pins and devices of `boards/pins.toml`, and the command that shows the pins.
#[cfg(any(feature = "commands", feature = "tree"))]
auris::board!();

/// Commands of the program, which is a single app here. `examples/esp32/apps` has two.
#[cfg(feature = "commands")]
mod commands {
    use core::fmt::Write;

    use auris::{
        Duration, ThreadCx,
        shell::{self, Out},
    };

    /// Prints this many lines of 100 characters
    #[auris::command]
    pub fn count(_cx: &ThreadCx, out: &mut Out, lines: u32) -> shell::Result {
        for line in 1..=lines {
            writeln!(out, "{line:099}")?;
        }
        Ok(())
    }

    /// Does not work
    #[auris::command]
    pub fn fail(_cx: &ThreadCx, _out: &mut Out) -> shell::Result {
        Err("this command never works".into())
    }

    /// Prints a text several times
    ///
    /// Only the line above is the help.
    #[auris::command]
    pub fn repeat(
        _cx: &ThreadCx,
        out: &mut Out,
        text: &str,
        times: u8,
        loud: bool,
    ) -> shell::Result {
        for _ in 0..times {
            writeln!(out, "{text}{}", if loud { "!" } else { "" })?;
        }
        Ok(())
    }

    /// Says nothing for this time, and then how long it was
    #[auris::command]
    pub fn wait(cx: &ThreadCx, out: &mut Out, seconds: u16) -> shell::Result {
        cx.sleep(Duration::from_millis(u64::from(seconds) * 1000));
        writeln!(out, "waited {seconds} s")?;
        Ok(())
    }
}

/// Reads a voltage each millisecond, and counts how often it got none. The emulator has no ADC, so there it
/// only sees that nothing else keeps it.
#[cfg(feature = "adc")]
mod voltages {
    use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

    use auris::{
        Duration, ThreadCx,
        wiring::{AnalogError, AnalogPin},
    };
    use auris_chip_esp32::{pin::Pin, reset};

    pub static READ: AtomicU32 = AtomicU32::new(0);
    /// Something else had the ADC.
    pub static REFUSED: AtomicU32 = AtomicU32::new(0);
    pub static FAILED: AtomicU32 = AtomicU32::new(0);

    /// More urgent than the shell, so it also comes while that takes random numbers.
    #[auris::thread(priority = 4, stack = 2048)]
    pub fn voltage(cx: ThreadCx) -> ! {
        let mut pin = AnalogPin::new(Pin::new(34).expect("the chip has it"));
        loop {
            // Nothing is connected, so any voltage is right, also one that is out of range.
            match pin.millivolts(&cx) {
                Err(AnalogError::InUse) => _ = REFUSED.fetch_add(1, Relaxed),
                Err(AnalogError::NoResult) => _ = FAILED.fetch_add(1, Relaxed),
                _ => {}
            }
            READ.fetch_add(1, Relaxed);
            // Waiting for no result makes the emulator slow.
            let pause = if reset::emulated() { 100 } else { 1 };
            cx.sleep(Duration::from_millis(pause));
        }
    }
}

/// The emulator has no noise source, so it could make no random numbers, and nobody could sign in. After 10 s,
/// this says there is one. The numbers are random enough for a test, and nothing but a test may do this. A
/// chip takes its numbers from the ADC here.
#[cfg(feature = "key")]
fn pretend_noise() {
    auris_chip_esp32::random::pretend_noise();
    println!("shell test: the emulator pretends to have noise");
}

/// A thread that uses the settings or files needs more.
const TEXT_STACK: usize = if cfg!(any(feature = "settings", feature = "files")) {
    8192
} else {
    4096
};

/// Less urgent than the shell, so it gets what that leaves. It never sleeps.
#[cfg_attr(all(feature = "log", feature = "adc"), auris::main(priority = 1, stack = TEXT_STACK, threads = [with_shell::console, with_shell::second, with_shell::logs, voltages::voltage]))]
#[cfg_attr(all(feature = "log", not(feature = "adc")), auris::main(priority = 1, stack = TEXT_STACK, threads = [with_shell::console, with_shell::second, with_shell::logs]))]
#[cfg_attr(all(feature = "shell", feature = "adc", not(feature = "log")), auris::main(priority = 1, stack = TEXT_STACK, threads = [with_shell::console, with_shell::second, voltages::voltage]))]
#[cfg_attr(all(feature = "shell", not(any(feature = "adc", feature = "log"))), auris::main(priority = 1, stack = TEXT_STACK, threads = [with_shell::console, with_shell::second]))]
#[cfg_attr(not(feature = "shell"), auris::main(priority = 1, stack = TEXT_STACK))]
fn text(cx: ThreadCx) -> ! {
    let mut next = cx.now();
    // Sets the pins up, and keeps them.
    #[cfg(feature = "commands")]
    let _board = board::Board::take();
    #[cfg(feature = "files")]
    let _held = volumes::prepare(&cx);
    #[cfg(feature = "files")]
    match &_held {
        Ok(_) => println!("shell test: the volumes are ready"),
        Err(e) => println!("shell test: no volumes: {e:?}"),
    }
    #[cfg(feature = "key")]
    let mut pretend = reset::emulated();
    loop {
        #[cfg(feature = "key")]
        if pretend && cx.now().as_micros() > 10_000_000 {
            pretend = false;
            pretend_noise();
        }
        if cx.now() < next {
            work();
            continue;
        }
        println!("shell test: running for {} ms", next.as_micros() / 1000);
        #[cfg(feature = "settings")]
        match settings::SETTINGS.brightness.get(&cx) {
            Ok(percent) => println!("shell test: the brightness is {percent}"),
            Err(e) => println!("shell test: no brightness: {e:?}"),
        }
        #[cfg(feature = "log")]
        auris::log::info!("beside the shell for {} ms", next.as_micros() / 1000);
        if reset::emulated() {
            // It loses an alarm whose time has just passed, which happens if two threads want to wake at
            // nearly the same time. This early one makes the kernel set the right one again. A chip has
            // to do without, so that a lost alarm would show there.
            timer::set_alarm(timer::now() + 50);
        }
        #[cfg(feature = "adc")]
        println!(
            "shell test: {} voltages, {} refused, {} failed",
            voltages::READ.load(core::sync::atomic::Ordering::Relaxed),
            voltages::REFUSED.load(core::sync::atomic::Ordering::Relaxed),
            voltages::FAILED.load(core::sync::atomic::Ordering::Relaxed)
        );
        next += Duration::from_millis(200);
        #[cfg(feature = "crash-once")]
        if next.as_micros() / 1000 == 1000 && auris::crash_record(&cx, 0).is_none() {
            // The code would clear the screen, if the shell let it through.
            panic!("made for this test \x1b[2J");
        }
    }
}

/// Takes about 1 ms. Asking for the time without a pause would make the emulator very slow.
fn work() {
    for i in 0..50_000u32 {
        core::hint::black_box(i);
    }
}
