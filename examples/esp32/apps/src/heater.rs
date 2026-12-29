use core::{
    fmt::Write,
    sync::atomic::{AtomicU8, Ordering},
};

use auris::{
    Duration, ThreadCx,
    shell::{self, Out},
};

pub static SHELL: shell::App = shell::app!("heater", [level]);

static LEVEL: AtomicU8 = AtomicU8::new(20);

/// Sets the temperature, 5 to 30
#[auris::command]
fn level(_cx: &ThreadCx, out: &mut Out, degrees: u8) -> shell::Result {
    if !(5..=30).contains(&degrees) {
        return Err("the temperature is 5 to 30".into());
    }
    LEVEL.store(degrees, Ordering::Relaxed);
    writeln!(out, "the heater is at {degrees} degrees")?;
    Ok(())
}

#[auris::thread(priority = 4, stack = 2048)]
pub fn run(cx: ThreadCx) -> ! {
    loop {
        shell::println!(SHELL, "{} degrees", LEVEL.load(Ordering::Relaxed));
        cx.sleep(Duration::from_millis(3000));
    }
}
