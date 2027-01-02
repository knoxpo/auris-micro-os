//! Shows every two seconds where the power comes from, and whether there is enough for an update. The same
//! program works on a battery and on mains: only `source` in `auris.toml` is different.
//! `scripts/project_test.sh` builds it both ways.
//!
//! `scripts/run.sh power 20 "power ready"`
//!
//! With the feature `shell`, `auris inspect power` shows the battery. `scripts/shell_test.sh emulator power` tries it.
#![no_std]
#![no_main]

use auris::{Duration, Priority, Stack, Thread, ThreadCx, power::Supply, println};

auris::board!();

static WATCH_STACK: Stack<4096> = Stack::new();
static WATCH: Thread = Thread::new("watch", Priority::new(5), &WATCH_STACK, watch);
static UPDATES_STACK: Stack<4096> = Stack::new();
static UPDATES: Thread = Thread::new("updates", Priority::new(3), &UPDATES_STACK, updates);

#[cfg(not(feature = "shell"))]
auris::app!(WATCH, UPDATES);
#[cfg(feature = "shell")]
auris::app!(WATCH, UPDATES, console::CONSOLE);

#[cfg(feature = "shell")]
mod console {
    use auris::{
        Priority, Stack, Thread, ThreadCx,
        shell::{self, Access},
    };

    const ACCESS: Access = Access::new("power", &[]);
    static STACK: Stack<{ shell::STACK }> = Stack::new();
    pub static CONSOLE: Thread = Thread::new("console", Priority::new(2), &STACK, run);

    fn run(cx: ThreadCx) -> ! {
        shell::over_cable(cx, &ACCESS, shell::commands![])
    }
}

fn watch(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    loop {
        match board.power.measure(&cx) {
            Supply::Mains => println!("power: mains"),
            Supply::Battery {
                level,
                voltage: Ok(reading),
            } => {
                let voltage = reading.value;
                let not = if voltage.calibrated { "" } else { "not " };
                println!(
                    "power: battery, {} mV, {not}calibrated, {level:?}",
                    voltage.millivolts
                );
            }
            Supply::Battery {
                voltage: Err(error),
                ..
            } => println!("power: battery, no voltage: {error:?}"),
        }
        cx.sleep(Duration::from_millis(2000));
    }
}

/// Stands for a service that must not start without enough power. It asks without the board.
fn updates(cx: ThreadCx) -> ! {
    println!("power ready");
    let mut last = None;
    loop {
        let enough = board::enough_power();
        if last.replace(enough) != Some(enough) {
            let answer = if enough { "yes" } else { "no" };
            println!("enough for an update: {answer}");
        }
        cx.sleep(Duration::from_millis(100));
    }
}
