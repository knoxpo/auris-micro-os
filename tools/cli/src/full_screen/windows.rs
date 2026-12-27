//! Windows has no Ctrl-Z for programs, and closes the screen together with the window. Only
//! Ctrl-Break ends the command from outside. Nobody has run this yet, only compiled it.

use std::{
    io, process,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use crossterm::event::{self, Event, KeyEvent, KeyEventKind};
use windows_sys::{
    Win32::{
        Foundation::STATUS_CONTROL_C_EXIT,
        System::Console::{CTRL_BREAK_EVENT, SetConsoleCtrlHandler},
    },
    core::BOOL,
};

static ENDED: AtomicBool = AtomicBool::new(false);
static RESIZED: AtomicBool = AtomicBool::new(false);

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

pub fn resized() -> bool {
    RESIZED.swap(false, Ordering::Relaxed)
}

pub fn in_background(change: impl FnOnce()) {
    change();
}

pub fn stop() {}

/// Ends as if Ctrl-Break had never been caught, so that a script sees the same as before.
pub fn release() {
    // SAFETY: as above.
    unsafe { SetConsoleCtrlHandler(Some(note), 0) };
    if ended() {
        process::exit(STATUS_CONTROL_C_EXIT);
    }
}

pub struct Keys;

impl Keys {
    pub fn new() -> Self {
        Self
    }

    /// Waits at most this long.
    pub fn next(&mut self, mut wait: Duration) -> io::Result<Option<KeyEvent>> {
        while event::poll(wait)? {
            wait = Duration::ZERO;
            match event::read()? {
                Event::Key(key) if key.kind != KeyEventKind::Release => return Ok(Some(key)),
                Event::Resize(..) => RESIZED.store(true, Ordering::Relaxed),
                _ => {}
            }
        }
        Ok(None)
    }
}
