//! `auris monitor`: restarts the board and shows what it prints. The order of the steps is
//! the one of scripts/serial_log.py, because macOS and the board depend on it.

use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{FileTypeExt, OpenOptionsExt},
    },
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    thread::sleep,
    time::{Duration, Instant},
};

use crate::{
    options::Options,
    output::{Failure, object, string},
    port,
};

const BAUD: libc::speed_t = libc::B115200;
/// How often to look for new data. The system keeps far more than arrives in that time.
const PAUSE: Duration = Duration::from_millis(10);
/// The rest of the line after the text that ends it.
const AFTER_TEXT: Duration = Duration::from_millis(300);

/// Set by Ctrl-C.
static STOP: AtomicBool = AtomicBool::new(false);

/// When to stop. Without any, only Ctrl-C does.
#[derive(Debug)]
pub struct Limits {
    time: Option<Duration>,
    text: Option<String>,
}

pub fn limits(options: &Options) -> Result<Limits, Failure> {
    let time = options.value("--seconds").map(|value| {
        let seconds = value.parse().ok().filter(|s| *s > 0.0);
        seconds
            .and_then(|s| Duration::try_from_secs_f64(s).ok())
            // More than anyone waits, and a limit that the clock can hold.
            .filter(|time| *time < Duration::from_secs(1 << 32))
            .ok_or_else(|| Failure::usage(format!("--seconds {value} is not a number above 0")))
    });
    Ok(Limits {
        time: time.transpose()?,
        text: options.value("--until").map(str::to_owned),
    })
}

/// Returns what to print at the end.
pub fn run(args: &[String], json: bool) -> Result<String, Failure> {
    let options = Options::parse(
        "monitor",
        args,
        &["--port", "--seconds", "--until"],
        &["--no-reset"],
    )?;
    let limits = limits(&options)?;
    let port = port::choose(options.value("--port"))?;
    show(&port, !options.has("--no-reset"), &limits, json)
}

/// Shows the output until a limit or Ctrl-C.
pub fn show(port: &Path, reset: bool, limits: &Limits, json: bool) -> Result<String, Failure> {
    port::check_free(port)?;
    let handler = stop as extern "C" fn(libc::c_int);
    // SAFETY: the handler only stores a flag, which is allowed at any moment.
    unsafe { libc::signal(libc::SIGINT, handler as libc::sighandler_t) };
    let failed = |e: io::Error| lost(port, &e);

    let mut serial = Serial::open(port)?;
    serial.discard_until_quiet().map_err(failed)?;
    if reset {
        serial.reset().map_err(failed)?;
    } else {
        serial.release().map_err(failed)?;
    }
    let mut screen = Screen::new(json, limits.text.as_deref());
    let mut end = limits.time.map(|time| Instant::now() + time);
    let mut silent = true;
    let mut bytes = [0; 4096];
    while !STOP.load(Ordering::Relaxed) && end.is_none_or(|end| Instant::now() < end) {
        let count = serial.read(&mut bytes).map_err(failed)?;
        if count == 0 {
            sleep(PAUSE);
            continue;
        }
        silent = false;
        let found = screen.found;
        if screen.show(&bytes[..count]).is_err() {
            // Nobody reads it any more, as in `auris monitor | head`.
            break;
        }
        if screen.found && !found {
            let soon = Instant::now() + AFTER_TEXT;
            end = Some(end.map_or(soon, |end| end.min(soon)));
        }
    }
    let _ = screen.finish();

    let interrupted = STOP.load(Ordering::Relaxed);
    if reset && silent && !interrupted {
        // The chip itself prints a few lines at every start.
        return Err(Failure::device(format!(
            "the board on {} printed nothing after a restart. Check its power and the cable",
            port.display()
        )));
    }
    match &limits.text {
        Some(text) if !screen.found => Err(Failure::failed(format!(
            "the output did not contain {text:?} before {}",
            if interrupted { "Ctrl-C" } else { "the end" }
        ))),
        _ if json => Ok(object(&[
            ("ok", "true".into()),
            ("port", string(&port.display().to_string())),
        ])),
        _ => Ok(String::new()),
    }
}

extern "C" fn stop(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}

fn lost(port: &Path, e: &io::Error) -> Failure {
    if e.raw_os_error() == Some(libc::ENOTTY) {
        return Failure::device(format!(
            "{} has no reset line, so it cannot restart a board. Add --no-reset",
            port.display()
        ));
    }
    Failure::device(format!(
        "lost the connection to {}: {e}. Check the cable",
        port.display()
    ))
}

struct Serial(File);

impl Serial {
    fn open(port: &Path) -> Result<Self, Failure> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK)
            .open(port)
            .map_err(|e| match e.raw_os_error() {
                Some(libc::EBUSY) => port::in_use(port, "another program"),
                _ => Failure::device(format!("cannot open {}: {e}", port.display())),
            })?;
        let is_device = file
            .metadata()
            .is_ok_and(|m| m.file_type().is_char_device());
        let serial = Self(file);
        if !is_device {
            return Err(not_serial(port));
        }
        serial.set_up().map_err(|_| not_serial(port))?;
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
            check(libc::ioctl(fd, libc::TIOCEXCL as libc::c_ulong))
        }
    }

    /// Opening the port turned both lines on, which the board ignores. RTS on with DTR off
    /// holds the chip in reset. DTR on with RTS off selects download mode at the next reset.
    fn reset(&self) -> io::Result<()> {
        self.turn_off(libc::TIOCM_DTR)?;
        sleep(Duration::from_millis(100));
        // What the chip printed before. SAFETY: the file is open.
        check(unsafe { libc::tcflush(self.0.as_raw_fd(), libc::TCIFLUSH) })?;
        self.turn_off(libc::TIOCM_RTS)
    }

    /// Turns both lines off without a reset, which needs RTS first.
    fn release(&self) -> io::Result<()> {
        for line in [libc::TIOCM_RTS, libc::TIOCM_DTR] {
            match self.turn_off(line) {
                // A port without such lines, such as the one of an emulator.
                Err(e) if e.raw_os_error() == Some(libc::ENOTTY) => {}
                result => result?,
            }
        }
        Ok(())
    }

    /// Soon after another program has used the port, macOS delivers the same few bytes many
    /// times over, which looks like a board that keeps resetting. New data from the chip ends
    /// that, so the chip must run meanwhile. One that never stops printing is cut off.
    fn discard_until_quiet(&mut self) -> io::Result<()> {
        let end = Instant::now() + Duration::from_secs(3);
        let mut last = Instant::now();
        let mut bytes = [0; 4096];
        while last.elapsed() < Duration::from_millis(300) && Instant::now() < end {
            match self.read(&mut bytes)? {
                0 => sleep(PAUSE),
                _ => last = Instant::now(),
            }
        }
        Ok(())
    }

    fn turn_off(&self, line: libc::c_int) -> io::Result<()> {
        // SAFETY: the file is open, and the call only reads `line`.
        check(unsafe { libc::ioctl(self.0.as_raw_fd(), libc::TIOCMBIC, &line) })
    }

    /// Returns 0 if there is no new data.
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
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
}

fn check(result: libc::c_int) -> io::Result<()> {
    match result {
        -1 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

fn not_serial(port: &Path) -> Failure {
    Failure::device(format!("{} is not a serial port", port.display()))
}

/// Prints the output of the board, and looks for the text that ends it.
struct Screen<'a> {
    json: bool,
    until: Option<&'a [u8]>,
    found: bool,
    /// The end of what was shown, to find a text that arrives in two pieces.
    tail: Vec<u8>,
    /// For JSON, the line so far.
    line: Vec<u8>,
}

impl<'a> Screen<'a> {
    fn new(json: bool, until: Option<&'a str>) -> Self {
        Self {
            json,
            until: until.map(str::as_bytes),
            found: false,
            tail: Vec::new(),
            line: Vec::new(),
        }
    }

    fn show(&mut self, bytes: &[u8]) -> io::Result<()> {
        let bytes: Vec<u8> = bytes.iter().copied().filter(|b| *b != b'\r').collect();
        if let Some(until) = self.until.filter(|_| !self.found) {
            self.tail.extend(&bytes);
            self.found = self.tail.windows(until.len()).any(|part| part == until);
            let old = self.tail.len().saturating_sub(until.len() - 1);
            self.tail.drain(..old);
        }
        if !self.json {
            // As it comes, because a character can arrive in two pieces.
            let mut out = io::stdout().lock();
            return out.write_all(&bytes).and_then(|()| out.flush());
        }
        for byte in bytes {
            if byte == b'\n' {
                self.print_line()?;
            } else {
                self.line.push(byte);
            }
        }
        Ok(())
    }

    fn print_line(&mut self) -> io::Result<()> {
        let line = object(&[("line", string(&String::from_utf8_lossy(&self.line)))]);
        self.line.clear();
        writeln!(io::stdout(), "{line}")
    }

    /// Shows a last line without an end.
    fn finish(&mut self) -> io::Result<()> {
        if self.line.is_empty() {
            return Ok(());
        }
        self.print_line()
    }
}
