use core::{
    fmt::Write,
    sync::atomic::{AtomicU8, Ordering},
};

use auris::{
    Duration, ThreadCx,
    shell::{self, Out},
};

pub static SHELL: shell::App = shell::app!("lights", [level, off]);

static LEVEL: AtomicU8 = AtomicU8::new(0);

/// Sets the brightness, 0 to 100
#[auris::command]
fn level(_cx: &ThreadCx, out: &mut Out, percent: u8) -> shell::Result {
    if percent > 100 {
        return Err("the brightness is 0 to 100".into());
    }
    LEVEL.store(percent, Ordering::Relaxed);
    writeln!(out, "the lights are at {percent} %")?;
    Ok(())
}

/// Switches the lights off
#[auris::command]
fn off(cx: &ThreadCx, out: &mut Out) -> shell::Result {
    level(cx, out, 0)
}

#[auris::thread(priority = 5, stack = 2048)]
pub fn run(cx: ThreadCx) -> ! {
    loop {
        // With the name of the app in front, so that `auris shell --app lights` shows it.
        shell::println!(SHELL, "brightness {} %", LEVEL.load(Ordering::Relaxed));
        cx.sleep(Duration::from_millis(2000));
    }
}
