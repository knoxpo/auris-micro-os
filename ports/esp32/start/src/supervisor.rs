//! Runs the supervisor of a program: feeds the hardware watchdog as long as every thread that
//! matters checks in, and ends the trial of a new version.

use auris_chip_esp32::{
    LAYOUT,
    flash::{RomFlash, running_slot},
    watchdog,
};
use auris_crash::Kind;
use auris_kernel::ThreadCx;
use auris_kernel_esp32::{crash, flash::WindowedFlash};
use auris_supervisor::{Step, Supervisor, TRIAL_LIMIT, Watch};

use crate::confirm;

/// The chip resets if the supervisor itself did not run for this long, about. The clock of the
/// watchdog is not exact, and one erase of flash can take 0.4 seconds, so this is well above
/// [`auris_supervisor::STEP`].
const LIMIT_SECONDS: u32 = 3;

pub fn run(cx: ThreadCx, supervisor: &'static Supervisor) -> ! {
    let slot = running_slot();
    let on_trial = slot.is_some_and(|slot| {
        // SAFETY: every other user of flash goes through a `WindowedFlash` too.
        let mut flash = WindowedFlash::new(&cx, unsafe { RomFlash::new() });
        // If flash cannot be read, the version has to show that it works.
        auris_boot::on_trial(&mut flash, &LAYOUT, slot).unwrap_or(true)
    });
    watchdog::start(LIMIT_SECONDS);
    let mut watch = Watch::new(supervisor, on_trial, cx.now());
    #[cfg(feature = "light-sleep")]
    let mut sleeps = crate::light::long_sleeps();
    loop {
        // After a long sleep, this thread runs before those that have to check in.
        #[cfg(feature = "light-sleep")]
        if sleeps != crate::light::long_sleeps() {
            sleeps = crate::light::long_sleeps();
            watch.slept(cx.now());
        }
        match watch.step(cx.now()) {
            Step::Wait(time) => {
                watchdog::feed();
                crash::note_alive();
                cx.sleep(time);
            }
            Step::Confirm(time) => {
                watchdog::feed();
                crash::note_alive();
                match confirm(&cx) {
                    Ok(()) => watch.confirmed(),
                    Err(_) => cx.sleep(time),
                }
            }
            Step::Late { thread, limit } => give_up(
                Kind::Deadline,
                thread,
                format_args!("no check-in for {} ms", limit.as_micros() / 1000),
            ),
            Step::Failed(name) => give_up(
                Kind::SelfTest,
                name,
                format_args!(
                    "the new version did not work after {} s",
                    TRIAL_LIMIT.as_micros() / 1_000_000
                ),
            ),
        }
    }
}

/// What the log still holds is sent before the report.
#[inline(always)]
fn give_up(kind: Kind, thread: &str, message: core::fmt::Arguments) -> ! {
    #[cfg(feature = "log")]
    crash::give_up_after(kind, thread, message, crate::log::send_the_rest);
    #[cfg(not(feature = "log"))]
    crash::give_up(kind, thread, message)
}
