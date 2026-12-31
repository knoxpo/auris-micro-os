//! `auris monitor`: restarts the board and shows what it prints. The order of the steps is
//! the one of scripts/serial_log.py, because macOS and the board depend on it.

use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    thread::sleep,
    time::{Duration, Instant},
};

use crate::{
    clock,
    commands::Options,
    full_screen::{self, Log, Recorder},
    log::{Decoder, Part, Places},
    output::{self, Failure, object, string},
    port,
    serial::{self, Serial},
};

/// How often to look for new data. The system keeps far more than arrives in that time.
const PAUSE: Duration = Duration::from_millis(10);
/// The rest of the line after the text that ends it.
const AFTER_TEXT: Duration = Duration::from_millis(300);

/// Set by Ctrl-C.
pub static STOP: AtomicBool = AtomicBool::new(false);

/// Memory for lines that go to a file. They leave it at once.
const FOR_FILE: usize = 1 << 20;

/// How to show the output, and when to stop. Without a limit, only Ctrl-C does.
#[derive(Debug)]
pub struct Settings {
    time: Option<Duration>,
    text: Option<String>,
    full_screen: bool,
    save: Option<PathBuf>,
    log_texts: Places,
}

impl Settings {
    /// Looks for the texts of log messages here first.
    pub fn with_log_texts(mut self, folder: PathBuf) -> Self {
        self.log_texts = self.log_texts.first(folder);
        self
    }
}

pub fn settings(options: &Options) -> Result<Settings, Failure> {
    let time = options.value("--seconds").map(|value| {
        let seconds = value.parse().ok().filter(|s| *s > 0.0);
        seconds
            .and_then(|s| Duration::try_from_secs_f64(s).ok())
            // More than anyone waits, and a limit that the clock can hold.
            .filter(|time| *time < Duration::from_secs(1 << 32))
            .ok_or_else(|| Failure::usage(format!("--seconds {value} is not a number above 0")))
    });
    let time = time.transpose()?;
    let save = options.value("--save").map(PathBuf::from);
    if let Some(file) = &save {
        full_screen::check(file)?;
    }
    Ok(Settings {
        time,
        text: options.value("--until").map(str::to_owned),
        full_screen: options.has("--screen"),
        save,
        log_texts: Places::new(options.value("--log-texts"))?,
    })
}

/// Returns what to print at the end.
pub fn run(options: &Options, json: bool) -> Result<String, Failure> {
    let settings = settings(options)?;
    let port = match options.value("--port") {
        None => port::ask(),
        port => port::choose(port),
    }?;
    show(&port, !options.has("--no-reset"), &settings, json)
}

/// What the end of the output depends on.
pub struct End {
    /// A person ended it.
    pub interrupted: bool,
    /// Nothing ever arrived.
    pub silent: bool,
    /// What to print.
    pub text: String,
}

/// Shows the output until a limit or Ctrl-C.
pub fn show(port: &Path, reset: bool, settings: &Settings, json: bool) -> Result<String, Failure> {
    let full_screen = settings.full_screen && full_screen::fits();
    if settings.full_screen && !full_screen && !json {
        output::print_error(
            "This is plain output, because --screen needs a person at a terminal with 40 columns and 8 rows",
        );
    }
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
    let recorder = settings.save.as_deref().map(Recorder::new).transpose()?;
    let mut until = Until::new(settings.text.as_deref());
    let decoder = Decoder::new(settings.log_texts.clone());
    let end = settings.time.map(|time| Instant::now() + time);
    let End {
        interrupted,
        silent,
        text: shown,
    } = if full_screen {
        full_screen::run(port, serial, decoder, &mut until, end, recorder)?
    } else {
        show_plain(port, serial, decoder, &mut until, end, recorder, json)?
    };

    if reset && silent && !interrupted {
        // The chip itself prints a few lines at every start.
        return Err(Failure::device(format!(
            "the board on {} printed nothing after a restart. Check its power and the cable",
            port.display()
        )));
    }
    match &settings.text {
        Some(text) if !until.found => Err(Failure::failed(format!(
            "the output did not contain {text:?} before {}",
            match interrupted {
                false => "the end",
                true if STOP.load(Ordering::Relaxed) => "Ctrl-C",
                true => "you quit",
            }
        ))),
        _ if json => Ok(object(&[
            ("ok", "true".into()),
            ("port", string(&port.display().to_string())),
        ])),
        _ => Ok(shown),
    }
}

/// Prints everything as it comes.
fn show_plain(
    port: &Path,
    mut serial: Serial,
    mut decoder: Decoder,
    until: &mut Until,
    mut end: Option<Instant>,
    mut recorder: Option<Recorder>,
    json: bool,
) -> Result<End, Failure> {
    let mut screen = Screen::new(json);
    let mut log = Log::new(FOR_FILE);
    let mut silent = true;
    let mut bytes = [0; 4096];
    let mut show = |parts: Vec<Part>, until: &mut Until| -> Result<bool, Failure> {
        for part in parts {
            // If nobody reads it any more, as in `auris monitor | head`.
            let is_shown = screen.show(&part).is_ok();
            let bytes = part.into_bytes();
            until.look(&bytes);
            if let Some(recorder) = &mut recorder {
                log.add(&bytes);
                recorder.write(&log)?;
            }
            if !is_shown {
                return Ok(false);
            }
        }
        Ok(true)
    };
    let mut problem = None;
    while !STOP.load(Ordering::Relaxed) && end.is_none_or(|end| Instant::now() < end) {
        let count = match serial.read(&mut bytes) {
            Ok(count) => count,
            Err(e) => {
                problem = Some(lost(port, &e));
                break;
            }
        };
        silent &= count == 0;
        let found = until.found;
        if !show(decoder.take(&bytes[..count], Instant::now()), until)? {
            break;
        }
        if let Some(number) = decoder.wants_time.take()
            && let Err(e) = clock::send(&mut serial, number)
        {
            problem = Some(lost(port, &e));
            break;
        }
        if until.found && !found {
            end = until.end(end);
        }
        if count == 0 {
            sleep(PAUSE);
        }
    }
    // What has arrived is worth keeping, also if the connection is lost.
    show(decoder.finish(), until)?;
    let _ = screen.finish();
    if let Some(recorder) = recorder {
        recorder.finish(&log)?;
    }
    if let Some(problem) = problem {
        return Err(problem);
    }
    Ok(End {
        interrupted: STOP.load(Ordering::Relaxed),
        silent,
        text: String::new(),
    })
}

pub fn lost(port: &Path, e: &io::Error) -> Failure {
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
pub fn discard_until_quiet(serial: &mut Serial) -> io::Result<()> {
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

/// Looks for the text that ends the output.
pub struct Until<'a> {
    text: Option<&'a [u8]>,
    pub found: bool,
    /// The end of what has arrived, to find a text that arrives in two pieces.
    tail: Vec<u8>,
}

impl<'a> Until<'a> {
    fn new(text: Option<&'a str>) -> Self {
        Self {
            text: text.map(str::as_bytes),
            found: false,
            tail: Vec::new(),
        }
    }

    pub fn look(&mut self, bytes: &[u8]) {
        if let Some(text) = self.text.filter(|_| !self.found) {
            self.tail.extend(bytes.iter().filter(|b| **b != b'\r'));
            self.found = self.tail.windows(text.len()).any(|part| part == text);
            let old = self.tail.len().saturating_sub(text.len() - 1);
            self.tail.drain(..old);
        }
    }

    /// When to stop after the text was found.
    pub fn end(&self, end: Option<Instant>) -> Option<Instant> {
        let soon = Instant::now() + AFTER_TEXT;
        Some(end.map_or(soon, |end| end.min(soon)))
    }
}

/// Prints the output of the board.
struct Screen {
    json: bool,
    /// For JSON, the line so far.
    line: Vec<u8>,
}

impl Screen {
    fn new(json: bool) -> Self {
        Self {
            json,
            line: Vec::new(),
        }
    }

    fn show(&mut self, part: &Part) -> io::Result<()> {
        let bytes = match part {
            Part::Bytes(bytes) => bytes,
            Part::Line { text, json } if self.json => {
                let line = object(&[("line", string(text)), ("log", json.clone())]);
                return writeln!(io::stdout(), "{line}");
            }
            Part::Line { text, .. } => &[text.as_bytes(), b"\n"].concat(),
        };
        let bytes: Vec<u8> = bytes.iter().copied().filter(|b| *b != b'\r').collect();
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
