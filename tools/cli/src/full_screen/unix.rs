//! What can happen to the command while it has the screen: somebody ends it, or stops it with
//! Ctrl-Z. The screen has to be given back first, so the handlers only take a note.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

use libc::{SIG_DFL, SIGCONT, SIGHUP, SIGQUIT, SIGTERM, SIGTSTP, c_int, sighandler_t};

static ENDED: AtomicI32 = AtomicI32::new(0);
static STOPPED: AtomicBool = AtomicBool::new(false);
static CONTINUED: AtomicBool = AtomicBool::new(false);

extern "C" fn note(signal: c_int) {
    match signal {
        SIGTSTP => STOPPED.store(true, Ordering::Relaxed),
        SIGCONT => CONTINUED.store(true, Ordering::Relaxed),
        _ => {
            ENDED.store(signal, Ordering::Relaxed);
            // The second one ends it at once, also if the terminal takes no more output.
            set(signal, SIG_DFL);
        }
    }
}

fn set(signal: c_int, handler: sighandler_t) {
    // SAFETY: the handler only stores flags and calls `signal`, which is allowed at any moment.
    unsafe { libc::signal(signal, handler) };
}

pub fn catch() {
    let handler = note as extern "C" fn(c_int) as sighandler_t;
    for signal in [SIGTERM, SIGHUP, SIGQUIT, SIGTSTP, SIGCONT] {
        set(signal, handler);
    }
}

/// Whether the command has to end.
pub fn ended() -> bool {
    ENDED.load(Ordering::Relaxed) != 0
}

/// Whether another program asked it to stop, as Ctrl-Z does.
pub fn stopped() -> bool {
    STOPPED.swap(false, Ordering::Relaxed)
}

/// Whether it was stopped and goes on. The shell has used the terminal since.
pub fn continued() -> bool {
    CONTINUED.swap(false, Ordering::Relaxed)
}

/// Stops here until the shell continues it, with every program that was started together with it.
pub fn stop() {
    set(SIGTSTP, SIG_DFL);
    // SAFETY: the call only sends a signal.
    unsafe { libc::kill(0, SIGTSTP) };
    catch();
}

/// Ends as if the signal had never been caught, so that the shell sees the same as before.
pub fn release() {
    for signal in [SIGTERM, SIGHUP, SIGQUIT, SIGTSTP, SIGCONT] {
        set(signal, SIG_DFL);
    }
    let signal = ENDED.load(Ordering::Relaxed);
    if signal != 0 {
        // SAFETY: the call only sends a signal, which ends this process.
        unsafe { libc::raise(signal) };
    }
}
