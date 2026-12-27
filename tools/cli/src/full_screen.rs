//! The full screen of `auris monitor --screen`. It draws every row itself, from text that `log`
//! has made harmless, and gives the terminal back however the command ends.

mod log;
mod save;
#[cfg(unix)]
#[path = "full_screen/unix.rs"]
mod signals;
#[cfg(windows)]
#[path = "full_screen/windows.rs"]
mod signals;
mod view;

pub use log::Log;
pub use save::{Recorder, check};

use std::{
    io::{self, Write},
    panic,
    path::Path,
    sync::{
        Once,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use console::Term;
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyEventKind},
    queue,
    terminal::{
        Clear, ClearType, DisableLineWrap, EnableLineWrap, EnterAlternateScreen,
        LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
    },
};

use crate::{
    monitor::{End, STOP, Until, lost},
    output::Failure,
    port, prompt,
    serial::{self, Serial},
    ui,
};
use log::Style;
use view::{Action, Connection, Row, View};

/// The smallest window that it starts in.
const ROWS: u16 = 8;
const COLUMNS: u16 = 40;

/// How long to wait for a key. The system keeps more output than arrives in that time.
const PAUSE: Duration = Duration::from_millis(15);
/// How often to look for a board that is gone.
const RETRY: Duration = Duration::from_millis(500);

/// Whether a person sees the output in a window that is big enough.
pub fn fits() -> bool {
    let size = Term::stdout().size_checked();
    prompt::allowed() && size.is_some_and(|(rows, columns)| rows >= ROWS && columns >= COLUMNS)
}

/// Shows the output until a limit, a key, or a signal. The board has started already.
pub fn run(
    port: &Path,
    serial: Serial,
    until: &mut Until,
    end: Option<Instant>,
    recorder: Option<Recorder>,
) -> Result<End, Failure> {
    signals::catch();
    let result = show(port, serial, until, end, recorder);
    signals::release();
    result
}

fn show(
    port: &Path,
    serial: Serial,
    until: &mut Until,
    mut end: Option<Instant>,
    mut recorder: Option<Recorder>,
) -> Result<End, Failure> {
    let start = Instant::now();
    let mut view = View::new(port.display().to_string());
    view.recording = recorder.as_ref().map(|r| r.path.display().to_string());
    let mut board = Board::new(port, serial);
    let mut cannot_save = None;
    let mut screen = Screen::open()?;
    let interrupted = loop {
        if STOP.load(Ordering::Relaxed) || signals::ended() {
            break true;
        }
        if end.is_some_and(|end| Instant::now() >= end) {
            break false;
        }
        if signals::stopped() {
            screen.stop()?;
        } else if signals::continued() {
            screen.open_again()?;
        }
        view.now = start.elapsed();
        let found = until.found;
        board.read(&mut view, until);
        if until.found && !found {
            end = until.end(end);
        }
        view.update();
        if let Some(Err(problem)) = recorder.as_mut().map(|r| r.write(&view.log)) {
            (recorder, view.recording) = (None, None);
            view.log.note(problem.message());
            cannot_save = Some(problem);
        }
        #[cfg(debug_assertions)]
        if view.log.received > 0 && std::env::var_os("AURIS_TEST_PANIC").is_some() {
            panic!("a test asked for this");
        }
        screen.draw(&mut view)?;
        match key(&mut view)? {
            Action::None => {}
            Action::Quit => break true,
            Action::Restart => board.restart(&mut view),
            Action::Save => save_all(&mut view),
            Action::Stop => screen.stop()?,
            Action::DrawAgain => screen.open_again()?,
        }
    };
    drop(screen);
    if let Some(recorder) = recorder {
        recorder.finish(&view.log)?;
    }
    match (cannot_save, board.problem) {
        (Some(problem), _) => Err(problem),
        (None, Some(problem)) if !until.found => Err(problem),
        _ => Ok(End {
            interrupted,
            silent: !board.heard,
            text: format!(
                "Ended after {} with {} lines",
                ui::duration(start.elapsed()),
                view.log.received
            ),
        }),
    }
}

/// Waits a moment for keys, and stops at the first one that asks for something.
fn key(view: &mut View) -> Result<Action, Failure> {
    let failed = |e| Failure::failed(format!("cannot read the keyboard: {e}"));
    let mut wait = PAUSE;
    while event::poll(wait).or_else(ignore_signal).map_err(failed)? {
        wait = Duration::ZERO;
        if let Event::Key(key) = event::read().map_err(failed)?
            && key.kind != KeyEventKind::Release
        {
            let action = view.key(key);
            if action != Action::None {
                return Ok(action);
            }
        }
    }
    Ok(Action::None)
}

fn ignore_signal(e: io::Error) -> io::Result<bool> {
    match e.kind() {
        io::ErrorKind::Interrupted => Ok(false),
        _ => Err(e),
    }
}

fn save_all(view: &mut View) {
    let count = view.log.end() - view.log.first();
    view.say(match save::all(&view.log, Path::new(".")) {
        Ok(name) => format!("Saved {count} lines to {name}"),
        Err(e) => format!("Cannot save the output in this folder: {e}"),
    });
}

/// The port, which may go and come back.
struct Board<'a> {
    port: &'a Path,
    serial: Option<Serial>,
    next_try: Instant,
    /// Whether anything ever arrived.
    heard: bool,
    /// Set while the connection is lost.
    problem: Option<Failure>,
}

impl<'a> Board<'a> {
    fn new(port: &'a Path, serial: Serial) -> Self {
        Self {
            port,
            serial: Some(serial),
            next_try: Instant::now(),
            heard: false,
            problem: None,
        }
    }

    /// Takes all that has arrived.
    fn read(&mut self, view: &mut View, until: &mut Until) {
        let mut bytes = [0; 4096];
        // Not for ever, if the board prints faster than this.
        for _ in 0..16 {
            let Some(serial) = &mut self.serial else {
                return self.try_again(view);
            };
            match serial.read(&mut bytes) {
                Ok(0) => return,
                Ok(count) => {
                    self.heard = true;
                    until.look(&bytes[..count]);
                    view.log.add(&bytes[..count]);
                }
                Err(e) => self.lose(view, &e),
            }
        }
    }

    fn lose(&mut self, view: &mut View, e: &io::Error) {
        // An adapter that comes back gets its old name only if nobody holds that.
        self.serial = None;
        let problem = lost(self.port, e);
        view.log.note("lost the connection");
        view.connection = Connection::Lost(problem.message().to_owned());
        self.problem = Some(problem);
        self.next_try = Instant::now() + RETRY;
    }

    fn try_again(&mut self, view: &mut View) {
        if Instant::now() < self.next_try {
            return;
        }
        self.next_try = Instant::now() + RETRY;
        if !port::exists(self.port) {
            view.connection = Connection::Waiting;
            return;
        }
        let opened = Serial::open(self.port).and_then(|serial| {
            serial.release().map_err(|e| lost(self.port, &e))?;
            Ok(serial)
        });
        match opened {
            Ok(serial) => {
                (self.serial, self.problem) = (Some(serial), None);
                view.connection = Connection::Connected;
                view.log.note("connected again");
            }
            Err(problem) => view.connection = Connection::Lost(problem.message().to_owned()),
        }
    }

    fn restart(&mut self, view: &mut View) {
        let Some(serial) = &self.serial else {
            view.say("The board is not connected");
            return;
        };
        match serial.restart() {
            Ok(()) => view.log.note("restarted the board"),
            Err(e) if serial::has_no_lines(&e) => {
                view.say("This port has no reset line, so it cannot restart a board");
            }
            Err(e) => self.lose(view, &e),
        }
    }
}

/// Whether the terminal has to be given back.
static OPEN: AtomicBool = AtomicBool::new(false);

/// The terminal, as long as this lives.
struct Screen {
    /// What is there now. Only other rows are sent.
    rows: Vec<String>,
    size: (u16, u16),
    colours: bool,
}

impl Screen {
    fn open() -> Result<Self, Failure> {
        static HOOK: Once = Once::new();
        HOOK.call_once(|| {
            let report = panic::take_hook();
            panic::set_hook(Box::new(move |info| {
                give_back();
                report(info);
            }));
        });
        let mut screen = Self {
            rows: Vec::new(),
            size: (0, 0),
            colours: console::colors_enabled(),
        };
        screen.take()?;
        Ok(screen)
    }

    fn take(&mut self) -> Result<(), Failure> {
        OPEN.store(true, Ordering::Relaxed);
        self.rows.clear();
        enable_raw_mode()
            .and_then(|()| {
                let mut out = io::stdout();
                queue!(out, EnterAlternateScreen, DisableLineWrap, Hide)?;
                out.flush()
            })
            .map_err(|e| failed(&e))
    }

    fn open_again(&mut self) -> Result<(), Failure> {
        give_back();
        self.take()
    }

    /// Goes back to the shell until that continues it.
    fn stop(&mut self) -> Result<(), Failure> {
        give_back();
        signals::stop();
        signals::continued();
        self.take()
    }

    fn draw(&mut self, view: &mut View) -> Result<(), Failure> {
        let size = Term::stdout().size();
        let mut out = Vec::new();
        if size != self.size || self.rows.is_empty() {
            self.size = size;
            self.rows.clear();
            queue!(out, Clear(ClearType::All)).map_err(|e| failed(&e))?;
        }
        view.resize(size.0.into(), size.1.into());
        let rows: Vec<_> = view
            .draw()
            .iter()
            .map(|row| coded(row, self.colours))
            .collect();
        for (i, row) in rows.iter().enumerate() {
            if self.rows.get(i) != Some(row) {
                queue!(out, MoveTo(0, i as u16), Clear(ClearType::CurrentLine))
                    .map_err(|e| failed(&e))?;
                out.extend(row.as_bytes());
            }
        }
        self.rows = rows;
        if out.is_empty() {
            return Ok(());
        }
        let mut terminal = io::stdout();
        let written = terminal.write_all(&out).and_then(|()| terminal.flush());
        written.map_err(|e| failed(&e))
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        give_back();
    }
}

/// Also runs in a panic, so it reports nothing. Once is enough.
fn give_back() {
    if !OPEN.swap(false, Ordering::Relaxed) {
        return;
    }
    let mut out = io::stdout();
    let _ = queue!(out, Show, EnableLineWrap, LeaveAlternateScreen);
    let _ = out.flush();
    let _ = disable_raw_mode();
}

fn failed(e: &io::Error) -> Failure {
    Failure::failed(format!("cannot use the terminal: {e}"))
}

/// A row with the codes for its styles, which are the only ones that reach the terminal. Without
/// colours, only reversed text is left, because the search needs it.
fn coded(row: &Row, colours: bool) -> String {
    let mut out = String::new();
    for (style, text) in row {
        let codes = codes(*style, colours);
        if codes.is_empty() {
            out += text;
        } else {
            out += &format!("\x1b[{codes}m{text}\x1b[0m");
        }
    }
    out
}

fn codes(style: Style, colours: bool) -> String {
    let mut codes = Vec::new();
    if style.reverse {
        codes.push(7);
    }
    if colours {
        codes.extend(style.bold.then_some(1));
        codes.extend(style.dim.then_some(2));
        codes.extend(
            style
                .colour
                .map(|c| if c < 8 { 30 + c } else { 90 + c - 8 }),
        );
    }
    let codes: Vec<_> = codes.iter().map(u8::to_string).collect();
    codes.join(";")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_own_codes_are_written() {
        let red = Style {
            colour: Some(9),
            bold: true,
            reverse: true,
            ..Style::default()
        };
        let row = vec![(Style::default(), "a".into()), (red, "b".into())];
        assert_eq!(coded(&row, true), "a\x1b[7;1;91mb\x1b[0m");
        assert_eq!(coded(&row, false), "a\x1b[7mb\x1b[0m");
    }
}
