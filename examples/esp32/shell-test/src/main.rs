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

    const ACCESS: Access = Access {
        product: "shell-test",
    };

    #[cfg(not(feature = "commands"))]
    const COMMANDS: &Commands = shell::commands![];
    #[cfg(feature = "commands")]
    const COMMANDS: &Commands = {
        use super::commands::{count, fail, repeat, wait};
        shell::commands![count, fail, repeat, wait]
    };

    #[auris::thread(priority = 2, stack = shell::STACK)]
    pub fn console(cx: ThreadCx) -> ! {
        shell::over_cable(cx, &ACCESS, COMMANDS)
    }

    #[auris::thread(priority = 3, stack = shell::STACK)]
    pub fn second(cx: ThreadCx) -> ! {
        cx.sleep(Duration::from_millis(700));
        shell::over_cable(cx, &ACCESS, COMMANDS)
    }
}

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

/// Less urgent than the shell, so it gets what that leaves. It never sleeps.
#[cfg_attr(feature = "shell", auris::main(priority = 1, stack = 4096, threads = [with_shell::console, with_shell::second]))]
#[cfg_attr(not(feature = "shell"), auris::main(priority = 1, stack = 4096))]
fn text(cx: ThreadCx) -> ! {
    let mut next = cx.now();
    loop {
        if cx.now() < next {
            work();
            continue;
        }
        println!("shell test: running for {} ms", next.as_micros() / 1000);
        if reset::emulated() {
            // It loses an alarm whose time has just passed, which happens if two threads want to wake at
            // nearly the same time. This early one makes the kernel set the right one again. A chip has
            // to do without, so that a lost alarm would show there.
            timer::set_alarm(timer::now() + 50);
        }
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
