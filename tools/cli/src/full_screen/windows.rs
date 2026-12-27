//! Windows has no Ctrl-Z for programs, and closes the screen together with the window. Only
//! Ctrl-Break ends the command from outside. Nobody has run this yet, only compiled it.

use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::{
    Win32::System::Console::{CTRL_BREAK_EVENT, SetConsoleCtrlHandler},
    core::BOOL,
};

static ENDED: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn note(event: u32) -> BOOL {
    let known = event == CTRL_BREAK_EVENT;
    if known {
        ENDED.store(true, Ordering::Relaxed);
    }
    known.into()
}

pub fn catch() {
    // SAFETY: the handler lives as long as the program.
    unsafe { SetConsoleCtrlHandler(Some(note), 1) };
}

pub fn ended() -> bool {
    ENDED.load(Ordering::Relaxed)
}

pub fn stopped() -> bool {
    false
}

pub fn continued() -> bool {
    false
}

pub fn stop() {}

pub fn release() {
    // SAFETY: as above.
    unsafe { SetConsoleCtrlHandler(Some(note), 0) };
}
