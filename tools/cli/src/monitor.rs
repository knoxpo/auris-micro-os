//! `auris monitor`: restarts the board and shows what it prints. The order of the steps is
//! the one of scripts/serial_log.py, because macOS and the board depend on it.

use std::{
    io::{self, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    thread::sleep,
    time::{Duration, Instant},
};

use crate::{
    commands::Options,
    output::{Failure, object, string},
    port,
    serial::{self, Serial},
};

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
pub fn run(options: &Options, json: bool) -> Result<String, Failure> {
    let limits = limits(options)?;
    let port = match options.value("--port") {
        None => port::ask(),
        port => port::choose(port),
    }?;
    show(&port, !options.has("--no-reset"), &limits, json)
}

/// Shows the output until a limit or Ctrl-C.
pub fn show(port: &Path, reset: bool, limits: &Limits, json: bool) -> Result<String, Failure> {
    port::check_free(port)?;
    serial::on_ctrl_c(&STOP);
    let failed = |e: io::Error| lost(port, &e);

    let mut serial = Serial::open(port)?;
    discard_until_quiet(&mut serial).map_err(failed)?;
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

fn lost(port: &Path, e: &io::Error) -> Failure {
    if serial::has_no_lines(e) {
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

/// Soon after another program has used the port, macOS delivers the same few bytes many
/// times over, which looks like a board that keeps resetting. New data from the chip ends
/// that, so the chip must run meanwhile. One that never stops printing is cut off.
fn discard_until_quiet(serial: &mut Serial) -> io::Result<()> {
    let end = Instant::now() + Duration::from_secs(3);
    let mut last = Instant::now();
    let mut bytes = [0; 4096];
    while last.elapsed() < Duration::from_millis(300) && Instant::now() < end {
        match serial.read(&mut bytes)? {
            0 => sleep(PAUSE),
            _ => last = Instant::now(),
        }
    }
    Ok(())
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
