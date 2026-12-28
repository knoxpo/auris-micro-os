//! `auris shell`: commands for the program that runs on the board, typed by a person or given by a script.
//! The device runs them. This side has the history, Tab and colours, and shows what the program prints
//! above the line that is typed. Nothing from the device reaches the terminal as it is.

mod line;
mod link;

use std::{
    collections::VecDeque,
    io::{self, Write},
    path::Path,
    sync::atomic::Ordering,
    thread::sleep,
    time::{Duration, Instant},
};

use console::Term;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::{
    commands::Options,
    full_screen::{self, Keys, Line as Text, Log, Row, Style, signals, width},
    monitor::STOP,
    output::{Failure, object, print, print_error, string},
    port, prompt, serial,
};
use line::{Action, Line};
use link::{Command, Device, End, Event, Link};

/// How often to look for an answer.
const PAUSE: Duration = Duration::from_millis(2);
/// How long to wait for a key.
const KEY: Duration = Duration::from_millis(15);
/// For lines that go to the terminal at once.
const MEMORY: usize = 1 << 20;
/// After this long without an answer, a person sees what the command waits for.
const SLOW: Duration = Duration::from_millis(1000);
/// The device names its commands one by one. A person does not wait longer than this for all of them.
const LIST: Duration = Duration::from_secs(5);
/// A script gets an end, whatever the device sends.
const LONGEST: Duration = Duration::from_secs(60);
const MOST_OUTPUT: usize = 1 << 20;

const CYAN: u8 = 6;
const RED: u8 = 1;
const YELLOW: u8 = 3;

const NOT_KNOWN: &str = "nobody knows if this command ran, because its answer did not come. The device may have restarted, or the cable has a problem. Look before you run it again";
/// Behind what happened to the cable.
const HINT: &str = "Nobody knows if this command ran. Look before you run it again";
const ASLEEP: &str = "Or the device is asleep. In deep sleep and off it hears nothing: wake it with its button or its reset pin, and ask again within its time awake";
const UNKNOWN_COMMAND: &str = "the device has no such command. `help` lists them";
const WRONG_ARGUMENTS: &str = "the command does not take these arguments. `help` shows them";

/// Returns what to print.
pub fn run(options: &Options, json: bool) -> Result<String, Failure> {
    let line = options.word.as_deref().map(str::trim);
    match line {
        None if json => {
            return Err(Failure::usage(
                "--json needs a command, such as `auris shell \"threads\" --json`",
            ));
        }
        None if !prompt::allowed() => {
            return Err(Failure::usage(
                "nobody can type here, so give the command, such as `auris shell \"threads\"`",
            ));
        }
        Some("") => return Err(Failure::usage("the command is empty")),
        Some(line) => link::check(line).map_err(Failure::usage)?,
        None => {}
    }
    let port = match options.value("--port") {
        None => port::ask(),
        port => port::choose(port),
    }?;
    port::check_free(&port)?;
    serial::on_ctrl_c(&STOP);
    let mut link = Link::open_port(&port)?;
    match line {
        Some(line) => run_one(&mut link, line, json)?.map_err(|end| match end {
            End::UnknownCommand => Failure::usage(UNKNOWN_COMMAND),
            _ => silent(&port, link.heard),
        }),
        None => {
            // Caught before anything changes the terminal, and until it is given back.
            signals::catch();
            let result = Session::start(&mut link, &port).and_then(|session| match session {
                Some(session) => session.run(),
                None => Ok(()),
            });
            full_screen::give_back();
            signals::release();
            result.map(|()| String::new())
        }
    }
}

/// `auris inspect power`: one command, with other words if there is no answer.
pub fn power(options: &Options, json: bool) -> Result<String, Failure> {
    let port = match options.value("--port") {
        None => port::ask(),
        port => port::choose(port),
    }?;
    port::check_free(&port)?;
    serial::on_ctrl_c(&STOP);
    let mut link = Link::open_port(&port)?;
    run_one(&mut link, "power", json)?.map_err(|end| match end {
        End::UnknownCommand => Failure::failed(
            "the program on the board is older than this command. Build it again with a newer Auris",
        ),
        _ => silent(&port, link.heard).with_hint(ASLEEP),
    })
}

/// Why no shell answers.
fn silent(port: &Path, heard: bool) -> Failure {
    let port = port.display();
    Failure::device(if heard {
        format!(
            "the program on {port} has no shell, or never gets to answer. It needs the feature `shell` of the `auris` package, and a thread for the shell"
        )
    } else {
        format!(
            "nothing answers on {port}, and nothing is printed there. Check the power and the cable. The program also needs the feature `shell` of the `auris` package"
        )
    })
}

/// For a script: runs one command. What the program prints meanwhile is left out. The inner error is a command
/// that did not run, because nothing answers or because the device does not know it.
fn run_one(link: &mut Link, line: &str, json: bool) -> Result<Result<String, End>, Failure> {
    link.run(line)?;
    let limit = Instant::now() + longest();
    let mut log = Log::new(usize::MAX);
    let mut missing = 0;
    let mut received = 0;
    let mut lost = None;
    let end = 'end: loop {
        if STOP.load(Ordering::Relaxed) {
            if link.give_up() == End::Silent {
                return Err(Failure::interrupted(
                    "stopped by Ctrl-C, and no command ran",
                ));
            }
            break End::Unknown;
        }
        let too_much = match () {
            () if received + missing > MOST_OUTPUT => Some("it printed more than 1 MiB"),
            () if Instant::now() > limit => Some("it did not end in 60 seconds"),
            () => None,
        };
        if let Some(why) = too_much {
            link.give_up();
            lost = Some(Failure::device(format!(
                "`auris shell` stopped waiting for the command, because {why}. It may still run"
            )));
            break End::Unknown;
        }
        let events = match link.poll() {
            Ok(events) => events,
            Err(e) => match link.give_up() {
                End::Unknown => {
                    lost = Some(e.with_hint(HINT));
                    break End::Unknown;
                }
                _ => return Err(e),
            },
        };
        if events.is_empty() {
            sleep(PAUSE);
        }
        for event in events {
            match event {
                Event::Output(bytes) => {
                    received += bytes.len();
                    log.add(&bytes);
                }
                Event::Missing(count) => {
                    missing += count;
                    log.note(&lost_output(count));
                }
                Event::End(end) => break 'end end,
                Event::Program(_) | Event::Opened(_) | Event::Listed(_) => {}
            }
        }
    };
    let lines = (log.first()..log.end()).filter_map(|number| log.line(number));
    let text = |text: &Text| text.text.clone();
    let (notes, lines): (Vec<_>, Vec<_>) = lines.partition(|line| line.is_note);
    let output = lines.into_iter().map(text).collect::<Vec<_>>().join("\n");
    if !json {
        for note in notes {
            print_error(&note.text);
        }
    }
    let failure = match end {
        End::Worked if json => {
            return Ok(Ok(object(&[
                ("ok", "true".into()),
                ("output", string(&output)),
                ("missing_bytes", missing.to_string()),
            ])));
        }
        End::Worked => return Ok(Ok(output)),
        end @ (End::Silent | End::UnknownCommand) => return Ok(Err(end)),
        End::WrongArguments => return Err(Failure::usage(WRONG_ARGUMENTS)),
        End::Failed(problem) => Failure::failed(problem),
        End::Unknown => lost.unwrap_or_else(|| Failure::device(NOT_KNOWN)),
    };
    if !json && !output.is_empty() {
        print(&output);
    }
    Err(failure
        .with_field("output", string(&output))
        .with_field("missing_bytes", missing.to_string()))
}

fn longest() -> Duration {
    #[cfg(debug_assertions)]
    if let Some(seconds) = std::env::var("AURIS_TEST_SECONDS")
        .ok()
        .and_then(|s| s.parse().ok())
    {
        return Duration::from_secs(seconds);
    }
    LONGEST
}

fn lost_output(count: usize) -> String {
    format!("{count} bytes of the output got lost here")
}

/// A person at a terminal.
struct Session<'a> {
    link: &'a mut Link,
    port: &'a Path,
    device: Device,
    commands: Vec<Command>,
    /// Since when the device names its commands.
    listing: Option<Instant>,
    /// Another program or version runs, and perhaps it has other commands.
    is_new: bool,
    line: Line,
    /// What the program prints, and what the commands print. Apart, because one can break into a line of
    /// the other.
    program: Printed,
    output: Printed,
    /// Rows that go above the line next.
    above: Vec<Row>,
    /// Keys that were pressed while a command ran.
    waiting: VecDeque<KeyEvent>,
    asked: Instant,
}

/// Text from the device, which goes to the terminal line by line.
struct Printed {
    log: Log,
    next: u64,
    dim: bool,
}

impl Printed {
    fn new(dim: bool) -> Self {
        Self {
            log: Log::new(MEMORY),
            next: 0,
            dim,
        }
    }

    /// Adds this, and hands over each line that is finished.
    fn add(&mut self, bytes: &[u8], above: &mut Vec<Row>) {
        self.log.add(bytes);
        for number in self.next..self.log.finished() {
            if let Some(line) = self.log.line(number) {
                above.push(self.row(line));
            }
        }
        self.next = self.log.finished();
    }

    /// The line that has no end yet.
    fn open(&self) -> Option<Row> {
        let line = self.log.line(self.log.finished());
        line.map(|line| self.row(line))
    }

    fn finish(&mut self, above: &mut Vec<Row>) {
        if self.open().is_some() {
            self.add(b"\n", above);
        }
    }

    fn row(&self, line: &Text) -> Row {
        let mut row = Row::new();
        for (at, c) in line.text.char_indices() {
            let mut style = line.style_at(at);
            style.dim |= self.dim;
            match row.last_mut() {
                Some((last, text)) if *last == style => text.push(c),
                _ => row.push((style, c.into())),
            }
        }
        row
    }
}

fn plain(text: impl Into<String>) -> Row {
    vec![(Style::default(), text.into())]
}

fn coloured(colour: u8, text: impl Into<String>) -> (Style, String) {
    let style = Style {
        colour: Some(colour),
        ..Style::default()
    };
    (style, text.into())
}

impl<'a> Session<'a> {
    /// Asks who is there, and which commands there are. Nothing if a signal ended it.
    fn start(link: &'a mut Link, port: &'a Path) -> Result<Option<Self>, Failure> {
        let mut session = Self {
            link,
            port,
            device: Device {
                name: String::new(),
                commands: 0,
                version: String::new(),
            },
            commands: Vec::new(),
            listing: None,
            is_new: false,
            line: Line::default(),
            program: Printed::new(true),
            output: Printed::new(false),
            above: Vec::new(),
            waiting: VecDeque::new(),
            asked: Instant::now(),
        };
        let mut is_told = false;
        session.link.open()?;
        while session.link.is_busy() {
            if STOP.load(Ordering::Relaxed) {
                return Err(Failure::interrupted(
                    "stopped by Ctrl-C, and no command ran",
                ));
            }
            if signals::ended() {
                return Ok(None);
            }
            if !is_told && session.asked.elapsed() > SLOW {
                is_told = true;
                print("Asking the device");
            }
            if signals::stopped() {
                signals::stop();
            }
            let events = session.link.poll()?;
            if events.is_empty() {
                sleep(PAUSE);
            }
            for event in events {
                match event {
                    Event::Program(bytes) => session.program.add(&bytes, &mut session.above),
                    Event::End(_) => return Err(silent(session.port, session.link.heard)),
                    Event::Opened(device) => {
                        session.device = device;
                        session.list()?;
                    }
                    Event::Listed(command) => session.listed(command)?,
                    Event::Output(_) | Event::Missing(_) => {}
                }
            }
            session.end_long_list();
        }
        let Device { name, version, .. } = &session.device;
        session.above.push(vec![
            coloured(CYAN, name.clone()),
            (
                Style::default(),
                format!(" {version}. Tab shows the commands, Ctrl-D ends"),
            ),
        ]);
        Ok(Some(session))
    }

    /// Asks for the commands, one after the other.
    fn list(&mut self) -> Result<(), Failure> {
        self.commands.clear();
        self.is_new = false;
        if self.device.commands == 0 {
            return Ok(());
        }
        self.listing = Some(Instant::now());
        self.link.list(0)
    }

    /// Takes a command, and asks for the next one. If one does not come, nobody waits for those behind it.
    fn listed(&mut self, command: Option<Command>) -> Result<(), Failure> {
        let Some(command) = command else {
            self.end_list();
            return Ok(());
        };
        self.commands.push(command);
        let next = self.commands.len() as u8;
        if next < self.device.commands {
            return self.link.list(next);
        }
        self.listing = None;
        Ok(())
    }

    fn end_long_list(&mut self) {
        if self.listing.is_some_and(|start| start.elapsed() > LIST) {
            self.link.give_up();
            self.end_list();
        }
    }

    /// The list stays as it is. Only Tab knows less then.
    fn end_list(&mut self) {
        self.listing = None;
        let note =
            "--- the device did not name all its commands, so Tab does not know them all ---";
        self.above.push(vec![coloured(YELLOW, note)]);
    }

    /// Takes all that the device sent.
    fn poll(&mut self) -> Result<(), Failure> {
        for event in self.link.poll()? {
            self.take(event)?;
        }
        self.end_long_list();
        if self.is_new && !self.link.is_busy() {
            self.asked = Instant::now();
            self.list()?;
        }
        Ok(())
    }

    fn run(mut self) -> Result<(), Failure> {
        full_screen::give_back_in_a_panic();
        let mut keys = Keys::new();
        let mut screen = Screen::default();
        if !full_screen::take_keys()? {
            return Ok(());
        }
        loop {
            if STOP.load(Ordering::Relaxed) || signals::ended() {
                break;
            }
            if signals::stopped() {
                if !screen.stop()? {
                    break;
                }
                continue;
            }
            if signals::continued() {
                // Something else has set the terminal since.
                full_screen::give_back();
                if !full_screen::take_keys()? {
                    break;
                }
                screen.forget();
            }
            if let Err(e) = self.poll() {
                let was_sent = self.link.give_up() == End::Unknown;
                self.output.finish(&mut self.above);
                screen.draw(&mut self)?;
                screen.leave()?;
                full_screen::give_back();
                return Err(if was_sent { e.with_hint(HINT) } else { e });
            }
            #[cfg(debug_assertions)]
            if std::env::var_os("AURIS_TEST_PANIC").is_some() {
                panic!("a test asked for this");
            }
            screen.draw(&mut self)?;
            match self.keys(&mut keys)? {
                Action::End => break,
                Action::Stop if !screen.stop()? => break,
                Action::Clear => screen.clear()?,
                _ => {}
            }
        }
        screen.draw(&mut self)?;
        screen.leave()
    }

    /// Takes what the device sent.
    fn take(&mut self, event: Event) -> Result<(), Failure> {
        match event {
            Event::Program(bytes) => self.program.add(&bytes, &mut self.above),
            Event::Output(bytes) => self.output.add(&bytes, &mut self.above),
            Event::Missing(count) => {
                self.output.finish(&mut self.above);
                let note = format!("--- {} ---", lost_output(count));
                self.above.push(vec![coloured(YELLOW, note)]);
            }
            Event::Opened(device) if device != self.device => {
                let Device { name, version, .. } = &device;
                let note = format!("--- {name} {version} runs now ---");
                self.above.push(vec![coloured(YELLOW, note)]);
                self.device = device;
                // Once the command has ended.
                self.is_new = true;
            }
            Event::Opened(_) => {}
            Event::Listed(command) => self.listed(command)?,
            Event::End(end) => {
                self.output.finish(&mut self.above);
                let problem = match end {
                    End::Worked => return Ok(()),
                    End::Failed(problem) => problem,
                    End::UnknownCommand => UNKNOWN_COMMAND.into(),
                    End::WrongArguments => WRONG_ARGUMENTS.into(),
                    End::Silent => "the device does not answer, so the command did not run".into(),
                    End::Unknown => NOT_KNOWN.into(),
                };
                self.above.push(vec![coloured(RED, problem)]);
            }
        }
        Ok(())
    }

    /// Waits a moment for keys, and stops at the first one that asks for something. Those that come while
    /// a command runs wait for its end.
    fn keys(&mut self, keys: &mut Keys) -> Result<Action, Failure> {
        let failed = |e| Failure::failed(format!("cannot read the keyboard: {e}"));
        let mut wait = KEY;
        while let Some(key) = keys.next(wait).map_err(failed)? {
            wait = Duration::ZERO;
            let is_ctrl_c =
                key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL);
            if self.link.is_busy() && is_ctrl_c {
                self.waiting.clear();
                let end = self.link.give_up();
                match self.listing {
                    Some(_) => self.end_list(),
                    None => self.take(Event::End(end))?,
                }
            } else {
                self.waiting.push_back(key);
            }
        }
        while !self.link.is_busy() {
            let Some(key) = self.waiting.pop_front() else {
                break;
            };
            match self.line.key(key, &self.commands) {
                Action::None => {}
                Action::Run(text) => {
                    self.echo(&text);
                    self.start_command(text.trim())?;
                }
                Action::Drop(text) => self.echo(&(text + "^C")),
                Action::Show(commands) => {
                    for c in commands {
                        let about = format!("{:<8} {:<18}  {}", c.name, c.arguments, c.help);
                        self.above.push(plain(about.trim_end()));
                    }
                }
                action => return Ok(action),
            }
        }
        Ok(Action::None)
    }

    fn start_command(&mut self, line: &str) -> Result<(), Failure> {
        if line.is_empty() {
            return Ok(());
        }
        if let Err(problem) = link::check(line) {
            self.above.push(vec![coloured(RED, problem)]);
            return Ok(());
        }
        self.asked = Instant::now();
        // The cable is gone if this fails, and then the next `poll` says so.
        self.link.run(line)
    }

    /// Leaves the line above, as a terminal does after Enter.
    fn echo(&mut self, text: &str) {
        let name = coloured(CYAN, format!("{}> ", self.device.name));
        self.above.push(vec![name, (Style::default(), text.into())]);
    }

    /// The rows at the bottom, which are drawn again and again, and the column of the cursor.
    fn bottom(&self, columns: usize) -> (Vec<Row>, usize) {
        let room = columns.saturating_sub(1).max(1);
        let mut rows = Vec::new();
        if let Some(open) = self.program.open() {
            rows.push(cut(open, room));
        }
        if self.link.is_busy() {
            let text = match self.asked.elapsed() > SLOW {
                true => "waiting for the device. Ctrl-C stops waiting",
                false => "",
            };
            let dim = Style {
                dim: true,
                ..Style::default()
            };
            rows.push(cut(vec![(dim, text.into())], room));
            return (rows, 0);
        }
        let mut name = format!("{}> ", self.device.name);
        if name.len() * 2 > room {
            name = "> ".into();
        }
        // The name is ASCII. The link has checked that.
        let start = name.len();
        let (text, cursor) = self.line.part(room.saturating_sub(start));
        rows.push(vec![coloured(CYAN, name), (Style::default(), text)]);
        (rows, start + cursor)
    }
}

/// The end of a row that is too long, because the newest text is there.
fn cut(row: Row, columns: usize) -> Row {
    let all: usize = row
        .iter()
        .flat_map(|(_, text)| text.chars())
        .map(width)
        .sum();
    let mut before = all.saturating_sub(columns);
    let mut out = Row::new();
    for (style, text) in row {
        let mut rest = text.chars();
        while before > 0
            && let Some(c) = rest.next()
        {
            before = before.saturating_sub(width(c));
        }
        out.push((style, rest.collect()));
    }
    out
}

/// The last rows of the terminal. What is above them scrolls away as in any terminal.
#[derive(Default)]
struct Screen {
    /// What is at the bottom now, and the column of the cursor, which is in the last row.
    rows: Vec<String>,
    cursor: usize,
}

impl Screen {
    fn draw(&mut self, session: &mut Session) -> Result<(), Failure> {
        let columns = usize::from(Term::stdout().size().1);
        let colours = console::colors_enabled();
        let (rows, cursor) = session.bottom(columns);
        let coded = |row: &Row| full_screen::coded(row, colours);
        let rows: Vec<_> = rows.iter().map(coded).collect();
        if session.above.is_empty() && (&rows, cursor) == (&self.rows, self.cursor) {
            return Ok(());
        }
        let mut out = self.gone();
        for row in session.above.drain(..) {
            out += &format!("{}\r\n", coded(&row));
        }
        out += &rows.join("\r\n");
        out.push('\r');
        if cursor > 0 {
            out += &format!("\x1b[{cursor}C");
        }
        (self.rows, self.cursor) = (rows, cursor);
        write(&out)
    }

    /// The codes that remove the rows at the bottom.
    fn gone(&self) -> String {
        match self.rows.len() {
            0 | 1 => "\r\x1b[J".into(),
            rows => format!("\r\x1b[{}A\x1b[J", rows - 1),
        }
    }

    /// Something else has written here, so nothing of it is ours any more.
    fn forget(&mut self) {
        *self = Self::default();
    }

    fn leave(&mut self) -> Result<(), Failure> {
        self.forget();
        write("\r\n")
    }

    fn clear(&mut self) -> Result<(), Failure> {
        self.forget();
        write("\x1b[H\x1b[2J")
    }

    /// Goes back to the shell until that continues it. Returns false if the command has to end then.
    fn stop(&mut self) -> Result<bool, Failure> {
        self.leave()?;
        full_screen::give_back();
        signals::stop();
        full_screen::take_keys()
    }
}

fn write(text: &str) -> Result<(), Failure> {
    let mut out = io::stdout();
    let written = out.write_all(text.as_bytes()).and_then(|()| out.flush());
    written.map_err(|e| full_screen::failed(&e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_row_keeps_its_end() {
        let row = || vec![coloured(RED, "abc"), (Style::default(), "def".into())];
        let text = |row: Row| row.into_iter().map(|(_, text)| text).collect::<String>();
        assert_eq!(text(cut(row(), 6)), "abcdef");
        assert_eq!(text(cut(row(), 4)), "cdef");
        assert_eq!(text(cut(row(), 2)), "ef");
        // Half of a wide character does not fit.
        assert_eq!(text(cut(plain("日本"), 3)), "本");
    }
}
