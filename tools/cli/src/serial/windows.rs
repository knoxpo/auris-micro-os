//! The serial port on Windows. Nobody has run this yet, only compiled it.

use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
    ptr::null_mut,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread::sleep,
    time::Duration,
};

use windows_sys::{
    Win32::{
        Devices::Communication::{
            CLRDTR, CLRRTS, COMMTIMEOUTS, ClearCommError, DCB, ESCAPE_COMM_FUNCTION,
            EscapeCommFunction, GetCommState, NOPARITY, ONESTOPBIT, PURGE_RXCLEAR, PurgeComm,
            SETRTS, SetCommState, SetCommTimeouts,
        },
        Foundation::{
            ERROR_ACCESS_DENIED, ERROR_INVALID_FUNCTION, ERROR_SHARING_VIOLATION, HANDLE,
        },
        System::Console::{CTRL_C_EVENT, SetConsoleCtrlHandler},
    },
    core::BOOL,
};

use crate::{output::Failure, port};

/// Of the flags in a DCB, only fBinary, which Windows requires. So nothing changes the data, and
/// DTR and RTS stay off.
const BINARY: u32 = 1;

static STOP: OnceLock<&AtomicBool> = OnceLock::new();

/// Sets this when somebody presses Ctrl-C, in place of ending the program.
pub fn on_ctrl_c(flag: &'static AtomicBool) {
    STOP.get_or_init(|| flag);
    // SAFETY: the handler lives as long as the program.
    unsafe { SetConsoleCtrlHandler(Some(stop), 1) };
}

/// Windows calls this in a thread of its own. Returns whether the event was handled.
unsafe extern "system" fn stop(event: u32) -> BOOL {
    match STOP.get() {
        Some(flag) if event == CTRL_C_EVENT => {
            flag.store(true, Ordering::Relaxed);
            1
        }
        _ => 0,
    }
}

/// Whether this error means that the port cannot reset a board.
pub fn has_no_lines(e: &io::Error) -> bool {
    is(e, ERROR_INVALID_FUNCTION)
}

pub struct Port(File);

impl Port {
    pub fn open(port: &Path) -> Result<Self, Failure> {
        // Without this start, only COM1 to COM9 can be opened.
        let name = format!(r"\\.\{}", port.display());
        let mut options = OpenOptions::new();
        // No other program can open it meanwhile.
        options.read(true).write(true).share_mode(0);
        let file = options.open(name).map_err(|e| {
            if is(&e, ERROR_ACCESS_DENIED) || is(&e, ERROR_SHARING_VIOLATION) {
                port::in_use(port, "another program")
            } else {
                Failure::device(format!("cannot open {}: {e}", port.display()))
            }
        })?;
        let serial = Self(file);
        serial.set_up().map_err(|_| port::not_serial(port))?;
        Ok(serial)
    }

    /// 115200 baud, 8 bits, and nothing that changes the data.
    fn set_up(&self) -> io::Result<()> {
        // RTS first. DTR off while RTS is on would restart the board.
        self.line(CLRRTS)?;
        self.line(CLRDTR)?;
        // Return at once with what is there.
        let timeouts = COMMTIMEOUTS {
            ReadIntervalTimeout: u32::MAX,
            // A write waits until there is room, but not forever.
            WriteTotalTimeoutConstant: 1000,
            ..Default::default()
        };
        // SAFETY: the port is open, and the settings live as long as the calls run.
        unsafe {
            let mut settings = DCB {
                DCBlength: size_of::<DCB>() as u32,
                ..Default::default()
            };
            check(GetCommState(self.handle(), &mut settings))?;
            settings.BaudRate = 115_200;
            settings._bitfield = BINARY;
            settings.ByteSize = 8;
            settings.Parity = NOPARITY;
            settings.StopBits = ONESTOPBIT;
            check(SetCommState(self.handle(), &settings))?;
            check(SetCommTimeouts(self.handle(), &timeouts))
        }
    }

    /// RTS on with DTR off holds the chip in reset.
    pub fn reset(&self) -> io::Result<()> {
        self.line(SETRTS)?;
        // The driver of Windows for USB sends a change of RTS only together with DTR.
        self.line(CLRDTR)?;
        sleep(Duration::from_millis(100));
        // What the chip printed before. SAFETY: the port is open.
        check(unsafe { PurgeComm(self.handle(), PURGE_RXCLEAR) })?;
        self.line(CLRRTS)?;
        self.line(CLRDTR)
    }

    /// Resets a board that has run since.
    pub fn restart(&self) -> io::Result<()> {
        self.reset()
    }

    /// Both lines are off since the port was opened.
    pub fn release(&self) -> io::Result<()> {
        Ok(())
    }

    /// Returns 0 if there is no new data.
    pub fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        let count = self.0.read(bytes)?;
        if count == 0 {
            // Fails when the port is gone. SAFETY: the port is open, and both results may be
            // left out.
            check(unsafe { ClearCommError(self.handle(), null_mut(), null_mut()) })?;
        }
        Ok(count)
    }

    /// Returns 0 if there is no room yet.
    pub fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes)
    }

    fn line(&self, change: ESCAPE_COMM_FUNCTION) -> io::Result<()> {
        // SAFETY: the port is open.
        check(unsafe { EscapeCommFunction(self.handle(), change) })
    }

    fn handle(&self) -> HANDLE {
        self.0.as_raw_handle()
    }
}

fn is(e: &io::Error, code: u32) -> bool {
    e.raw_os_error() == Some(code as i32)
}

fn check(result: BOOL) -> io::Result<()> {
    match result {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}
