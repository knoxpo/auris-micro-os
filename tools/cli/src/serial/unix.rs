//! The serial port on macOS and Linux.

use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{FileTypeExt, OpenOptionsExt},
    },
    path::Path,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread::sleep,
    time::Duration,
};

use crate::{output::Failure, port};

const BAUD: libc::speed_t = libc::B115200;

static STOP: OnceLock<&AtomicBool> = OnceLock::new();

/// Sets this when somebody presses Ctrl-C, in place of ending the program.
pub fn on_ctrl_c(flag: &'static AtomicBool) {
    STOP.get_or_init(|| flag);
    let handler = stop as extern "C" fn(libc::c_int);
    // SAFETY: the handler only stores a flag, which is allowed at any moment.
    unsafe { libc::signal(libc::SIGINT, handler as libc::sighandler_t) };
}

extern "C" fn stop(_: libc::c_int) {
    if let Some(flag) = STOP.get() {
        flag.store(true, Ordering::Relaxed);
    }
}

/// Whether this error means that the port cannot reset a board.
pub fn has_no_lines(e: &io::Error) -> bool {
    e.raw_os_error() == Some(libc::ENOTTY)
}

pub struct Port(File);

impl Drop for Port {
    /// Linux keeps the lock until everybody has closed the port, also those who had it open before.
    fn drop(&mut self) {
        // SAFETY: the file is open. If the port is gone, there is nothing to unlock.
        unsafe { libc::ioctl(self.0.as_raw_fd(), libc::TIOCNXCL as _) };
    }
}

impl Port {
    pub fn open(port: &Path) -> Result<Self, Failure> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK)
            .open(port)
            .map_err(|e| match e.raw_os_error() {
                Some(libc::EBUSY) => port::in_use(port, "another program"),
                Some(libc::EACCES) if cfg!(target_os = "linux") => port::not_allowed(port),
                _ => Failure::device(format!("cannot open {}: {e}", port.display())),
            })?;
        let is_device = file
            .metadata()
            .is_ok_and(|m| m.file_type().is_char_device());
        let serial = Self(file);
        if !is_device {
            return Err(port::not_serial(port));
        }
        serial.set_up().map_err(|_| port::not_serial(port))?;
        Ok(serial)
    }

    /// 115200 baud, 8 bits, and nothing that changes the data.
    fn set_up(&self) -> io::Result<()> {
        let fd = self.0.as_raw_fd();
        // SAFETY: a termios is plain numbers, and the calls get an open file and a termios
        // that lives as long as they run.
        unsafe {
            let mut settings: libc::termios = std::mem::zeroed();
            check(libc::tcgetattr(fd, &mut settings))?;
            settings.c_iflag = 0;
            settings.c_oflag = 0;
            settings.c_lflag = 0;
            // Without HUPCL, so that closing the port does not move the reset lines.
            settings.c_cflag = libc::CS8 | libc::CREAD | libc::CLOCAL;
            // No data is an error then, and 0 bytes mean that the port is gone.
            settings.c_cc[libc::VMIN] = 1;
            settings.c_cc[libc::VTIME] = 0;
            check(libc::cfsetspeed(&mut settings, BAUD))?;
            check(libc::tcsetattr(fd, libc::TCSANOW, &settings))?;
            // Other programs that open the port now get an error.
            check(libc::ioctl(fd, libc::TIOCEXCL as _))
        }
    }

    /// Opening the port turned both lines on, which the board ignores. RTS on with DTR off
    /// holds the chip in reset. DTR on with RTS off selects download mode at the next reset.
    pub fn reset(&self) -> io::Result<()> {
        self.turn_off(libc::TIOCM_DTR)?;
        sleep(Duration::from_millis(100));
        // What the chip printed before. SAFETY: the file is open.
        check(unsafe { libc::tcflush(self.0.as_raw_fd(), libc::TCIFLUSH) })?;
        self.turn_off(libc::TIOCM_RTS)
    }

    /// Resets a board that has run since `reset` or `release`, so with both lines off.
    pub fn restart(&self) -> io::Result<()> {
        let line = libc::TIOCM_RTS;
        // SAFETY: the file is open, and the call only reads `line`.
        check(unsafe { libc::ioctl(self.0.as_raw_fd(), libc::TIOCMBIS, &line) })?;
        self.reset()
    }

    /// Turns both lines off without a reset, which needs RTS first.
    pub fn release(&self) -> io::Result<()> {
        for line in [libc::TIOCM_RTS, libc::TIOCM_DTR] {
            match self.turn_off(line) {
                // A port without such lines, such as the one of an emulator.
                Err(e) if has_no_lines(&e) => {}
                result => result?,
            }
        }
        Ok(())
    }

    fn turn_off(&self, line: libc::c_int) -> io::Result<()> {
        // SAFETY: the file is open, and the call only reads `line`.
        check(unsafe { libc::ioctl(self.0.as_raw_fd(), libc::TIOCMBIC, &line) })
    }

    /// Returns 0 if there is no new data.
    pub fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        match self.0.read(bytes) {
            Ok(0) => Err(io::ErrorKind::NotConnected.into()),
            Err(e)
                if [io::ErrorKind::WouldBlock, io::ErrorKind::Interrupted].contains(&e.kind()) =>
            {
                Ok(0)
            }
            result => result,
        }
    }

    /// Returns 0 if there is no room yet.
    pub fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        match self.0.write(bytes) {
            Err(e)
                if [io::ErrorKind::WouldBlock, io::ErrorKind::Interrupted].contains(&e.kind()) =>
            {
                Ok(0)
            }
            result => result,
        }
    }
}

fn check(result: libc::c_int) -> io::Result<()> {
    match result {
        -1 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}
