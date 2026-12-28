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
        shell::{self, Access},
    };

    const ACCESS: Access = Access {
        product: "shell-test",
    };

    #[auris::thread(priority = 2, stack = shell::STACK)]
    pub fn console(cx: ThreadCx) -> ! {
        shell::over_cable(cx, &ACCESS)
    }

    #[auris::thread(priority = 3, stack = shell::STACK)]
    pub fn second(cx: ThreadCx) -> ! {
        cx.sleep(Duration::from_millis(700));
        shell::over_cable(cx, &ACCESS)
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
