//! `auris shell`: commands for the program that runs on the board, typed by a person or given by a script.
//! The device runs them. This side has the history, Tab and colours, and shows what the program prints
//! above the line that is typed. Nothing from the device reaches the terminal as it is.

mod folder;
mod line;
mod link;

use std::{
    collections::VecDeque,
    io::{self, Write},
    path::{Path, PathBuf},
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
use folder::{CD, Folder, PWD, Wanted};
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
/// A script gets an end, whatever the device sends. `--timeout` changes this.
const LONGEST: u64 = 60;
/// For each minute that it may take. A cable at the usual speed brings two thirds of it.
const MOST_OUTPUT: usize = 1 << 20;

const CYAN: u8 = 6;
const RED: u8 = 1;
const YELLOW: u8 = 3;

const NOT_KNOWN: &str = "nobody knows if this command ran, because its answer did not come. The device may have restarted, or the cable has a problem. Look before you run it again";
/// Behind what happened to the cable.
const HINT: &str = "Nobody knows if this command ran. Look before you run it again";
const ASLEEP: &str = "Or the device is asleep. In deep sleep and off it hears nothing: wake it with its button or its reset pin, and ask again within its time awake";
const NOT_TAKEN: &str = "the device did not take the signature of this command. It may have restarted, or something between it and this computer changes what is sent. Nobody knows if the command ran. Look before you run it again";
const RUNNING: &str = "the command has started, and nobody waits for its end now. It may still run";
const FORGOTTEN: &str = "the command has started, and nobody knows if it ended, because the device does not know it any more. It has probably restarted. Look before you run it again";
const UNKNOWN_COMMAND: &str = "the device has no such command. `help` lists them";
const WRONG_ARGUMENTS: &str = "the command does not take these arguments. `help` shows them";

/// Returns what to print.
pub fn run(options: &Options, json: bool) -> Result<String, Failure> {
    let line = options.word.as_deref().map(str::trim);
    let timeout = timeout(options)?;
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
        _ => {}
    }
    let app = App::chosen(options)?;
    // What the device gets.
    let line = line.map(|line| app.line(line));
    if let Some(line) = &line {
        link::check(line).map_err(Failure::usage)?;
    }
    let port = match options.value("--port") {
        None => port::ask(),
        port => port::choose(port),
    }?;
    port::check_free(&port)?;
    serial::on_ctrl_c(&STOP);
    let mut link = Link::open_port(&port, options.value("--key").map(Into::into))?;
    let result = match line {
        Some(line) => run_one(&mut link, &line, timeout, json).and_then(|done| {
            done.map_err(|end| match end {
                End::UnknownCommand => Failure::usage(app.unknown()),
                End::WrongArguments => Failure::usage(app.wrong(&line)),
                _ => silent(&port, link.heard),
            })
        }),
        None => {
            // Caught before anything changes the terminal, and until it is given back.
            signals::catch();
            let result = Session::start(&mut link, &port, app).and_then(|session| match session {
                Some(session) => session.run(),
                None => Ok(()),
            });
            full_screen::give_back();
            signals::release();
            result.map(|()| String::new())
        }
    };
    link.leave();
    result
}

/// The app that `--app` names, or all of them.
struct App(Option<String>);

impl App {
    fn chosen(options: &Options) -> Result<Self, Failure> {
        let app = options.value("--app");
        if let Some(app) = app
            && !app.bytes().all(|byte| byte.is_ascii_graphic())
        {
            let text = format!("--app {app} is not the name of an app, because that has no space");
            return Err(Failure::usage(text));
        }
        Ok(Self(app.map(Into::into)))
    }

    /// What the device gets if somebody types this. With an app, `help` is about that app, and
    /// everything else is a command of it.
    fn line(&self, typed: &str) -> String {
        match &self.0 {
            None => typed.into(),
            Some(app) if typed == HELP => format!("{HELP} {app}"),
            Some(app) => format!("{app} {typed}"),
        }
    }

    /// Why the device does not know this line.
    fn unknown(&self) -> String {
        match &self.0 {
            None => UNKNOWN_COMMAND.into(),
            Some(app) => format!(
                "the device has no app `{app}`, or that app has no such command. `auris shell help` lists all. With --app, there are only the commands of the app and `help`"
            ),
        }
    }

    /// Why the command does not take what is in this line, which the device got.
    fn wrong(&self, line: &str) -> String {
        match &self.0 {
            Some(app) if line == self.line(HELP) => {
                format!("the device has no app `{app}`. `auris shell help` lists all commands")
            }
            _ => WRONG_ARGUMENTS.into(),
        }
    }
}

/// `auris inspect tasks`: the threads of the program, with the processor time of each if it counts that.
pub fn tasks(options: &Options, json: bool) -> Result<String, Failure> {
    let answer = ask_once(options, "threads", json)?;
    // The heading of that column, which only a program with the feature prints.
    if !answer.contains("PROCESSOR TIME") {
        print_error(
            "this program does not count processor time. For that, add \"task-times\" to the features of `auris` in Cargo.toml, and write it to the board again",
        );
    }
    Ok(answer)
}

/// `auris inspect power`
pub fn power(options: &Options, json: bool) -> Result<String, Failure> {
    ask_once(options, "power", json)
}

/// One command of the shell for `auris inspect`, with other words if there is no answer.
fn ask_once(options: &Options, line: &str, json: bool) -> Result<String, Failure> {
    let port = match options.value("--port") {
        None => port::ask(),
        port => port::choose(port),
    }?;
    port::check_free(&port)?;
    serial::on_ctrl_c(&STOP);
    let mut link = Link::open_port(&port, options.value("--key").map(Into::into))?;
    let result = run_one(&mut link, line, LONGEST, json).and_then(|done| done.map_err(|end| match end {
        End::UnknownCommand => Failure::failed(
            "the program on the board is older than this command. Build it again with a newer Auris",
        ),
        _ => silent(&port, link.heard).with_hint(ASLEEP),
    }));
    link.leave();
    result
}

/// For another command of `auris`: runs one line in the shell of a release, and returns its output, or nothing if the
/// device does not know the command. `line` is asked for once somebody has signed in.
pub fn run_signed(
    port: &Path,
    key: Option<PathBuf>,
    line: impl FnOnce() -> String,
) -> Result<Option<String>, Failure> {
    let mut link = Link::open_port(port, key)?;
    let result = sign_in(&mut link, port)
        .and_then(|()| run_one(&mut link, &line(), LONGEST, false))
        .and_then(|done| match done {
            Ok(output) => Ok(Some(output)),
            Err(End::UnknownCommand) => Ok(None),
            Err(_) => Err(silent(port, link.heard)),
        });
    link.leave();
    result
}

fn sign_in(link: &mut Link, port: &Path) -> Result<(), Failure> {
    link.open()?;
    loop {
        if STOP.load(Ordering::Relaxed) {
            return Err(Failure::interrupted(
                "stopped by Ctrl-C, and no command ran",
            ));
        }
        for event in link.poll()? {
            match event {
                Event::Opened(_) => return Ok(()),
                Event::End(End::Locked(why)) => return Err(Failure::failed(why)),
                Event::End(_) => return Err(silent(port, link.heard)),
                _ => {}
            }
        }
        sleep(PAUSE);
    }
}

const HELP: &str = "help";

fn timeout(options: &Options) -> Result<u64, Failure> {
    let Some(value) = options.value("--timeout") else {
        return Ok(LONGEST);
    };
    if options.word.is_none() {
        return Err(Failure::usage(
            "--timeout needs a command. While somebody types, there is no limit, and Ctrl-C stops waiting",
        ));
    }
    let seconds = value.parse().ok();
    // A day is more than anyone waits.
    let seconds = seconds.filter(|seconds| (1..=86_400).contains(seconds));
    seconds.ok_or_else(|| {
        Failure::usage(format!(
            "--timeout {value} is not a whole number from 1 to 86400"
        ))
    })
}

/// Why no shell answers.
fn silent(port: &Path, heard: bool) -> Failure {
    let port = port.display();
    Failure::device(if heard {
        format!(
            "the program on {port} has no shell, or never gets to answer, or still runs an earlier command. It needs the feature `shell` of the `auris` package, and a thread for the shell. A release has none if auris.toml says `release = \"off\"` under `[services.shell]`"
        )
    } else {
        format!(
            "nothing answers on {port}, and nothing is printed there. Check the power and the cable. The program also needs the feature `shell` of the `auris` package"
        )
    })
}

/// For a script: runs one command. What the program prints meanwhile is left out. The inner error is a command
/// that did not run, because nothing answers or because the device does not know it or its arguments.
fn run_one(
    link: &mut Link,
    line: &str,
    timeout: u64,
    json: bool,
) -> Result<Result<String, End>, Failure> {
    link.run(line)?;
    let limit = Instant::now() + Duration::from_secs(timeout);
    // In MiB.
    let most = timeout.div_ceil(60) as usize;
    let mut log = Log::new(usize::MAX);
    let mut missing = 0;
    let mut received = 0;
    let mut lost = None;
    let end = 'end: loop {
        if STOP.load(Ordering::Relaxed) {
            match link.give_up() {
                End::Silent => {
                    return Err(Failure::interrupted(
                        "stopped by Ctrl-C, and no command ran",
                    ));
                }
                end => break end,
            }
        }
        let too_much = match () {
            () if received + missing > most * MOST_OUTPUT => {
                Some(format!("it printed more than {most} MiB"))
            }
            () if Instant::now() > limit => Some(format!(
                "it did not end in {timeout} seconds, which --timeout changes"
            )),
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
                End::Silent => return Err(e),
                end => {
                    lost = Some(e.with_hint(HINT));
                    break end;
                }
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
        end @ (End::Silent | End::UnknownCommand | End::WrongArguments) => return Ok(Err(end)),
        End::Locked(why) => return Err(Failure::failed(why)),
        End::Failed(problem) => Failure::failed(problem),
        End::NotTaken => Failure::device(NOT_TAKEN),
        End::Unknown => lost.unwrap_or_else(|| Failure::device(NOT_KNOWN)),
        End::Running => lost.unwrap_or_else(|| Failure::device(RUNNING)),
        End::Forgotten => Failure::device(FORGOTTEN),
    };
    if !json && !output.is_empty() {
        print(&output);
    }
    Err(failure
        .with_field("output", string(&output))
        .with_field("missing_bytes", missing.to_string()))
}

fn lost_output(count: usize) -> String {
    format!("{count} bytes of the output got lost here")
}

/// A person at a terminal.
struct Session<'a> {
    link: &'a mut Link,
    port: &'a Path,
    app: App,
    device: Device,
    commands: Vec<Command>,
    /// How many commands the device has named, also those of other apps.
    named: u8,
    /// The names of the apps among them.
    apps: Vec<String>,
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
    /// The last command, as the device got it.
    command: String,
    /// Nobody waits for an earlier command any more, and it had not ended.
    may_run: bool,
    folder: Folder,
    /// The command that runs is a question of this side, so its output is not shown.
    question: Option<Question>,
}

/// What this side asks the device by itself.
struct Question {
    what: What,
    answer: Vec<u8>,
    is_whole: bool,
}

enum What {
    /// Whether this is a folder, for `cd`.
    Folder(String),
    /// What is in a folder, for Tab.
    Names(Wanted),
}

/// Text from the device, which goes to the terminal line by line.
struct Printed {
    log: Log,
    next: u64,
    dim: bool,
    /// What each line starts with that has to be seen. Without it, all are.
    only: Option<String>,
    /// So many lines are seen whatever they start with.
    trouble: usize,
}

/// A line of the system that starts like this is about a panic or a restart. It is seen with every app,
/// and so are the next ones, because nobody would understand the silence without them.
const TROUBLE: [&str; 7] = [
    "panic",
    "stopped because of",
    "exception",
    "ets ",
    "rst:",
    "Auris bootloader",
    "last crash",
];
const TROUBLE_LINES: usize = 25;
/// The chip starts anew. One of them can be lost behind a line that the restart broke off.
const STARTS: [&str; 3] = ["ets ", "rst:", "Auris bootloader"];

impl Printed {
    fn new(dim: bool) -> Self {
        Self {
            log: Log::new(MEMORY),
            next: 0,
            dim,
            only: None,
            trouble: 0,
        }
    }

    /// Adds this, and hands over each line that is finished. Returns whether one of them says that the chip starts.
    fn add(&mut self, bytes: &[u8], above: &mut Vec<Row>) -> bool {
        self.log.add(bytes);
        let mut starts = false;
        for number in self.next..self.log.finished() {
            let Some(line) = self.log.line(number) else {
                continue;
            };
            if TROUBLE.iter().any(|start| line.text.starts_with(start)) {
                self.trouble = TROUBLE_LINES;
            }
            starts |= STARTS.iter().any(|start| line.text.starts_with(start));
            if self.is_seen(line) {
                above.push(self.row(line));
            }
            self.trouble = self.trouble.saturating_sub(1);
        }
        self.next = self.log.finished();
        starts
    }

    /// The line that has no end yet.
    fn open(&self) -> Option<Row> {
        let line = self.log.line(self.log.finished());
        line.filter(|line| self.is_seen(line))
            .map(|line| self.row(line))
    }

    fn is_seen(&self, line: &Text) -> bool {
        let only = self.only.as_ref();
        only.is_none_or(|start| self.trouble > 0 || line.text.starts_with(start))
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
    fn start(link: &'a mut Link, port: &'a Path, app: App) -> Result<Option<Self>, Failure> {
        let mut program = Printed::new(true);
        program.only = app.0.as_ref().map(|app| format!("{app}: "));
        let mut session = Self {
            link,
            port,
            app,
            device: Device {
                name: String::new(),
                commands: 0,
                version: String::new(),
            },
            commands: Vec::new(),
            named: 0,
            apps: Vec::new(),
            listing: None,
            is_new: false,
            line: Line::default(),
            program,
            output: Printed::new(false),
            above: Vec::new(),
            waiting: VecDeque::new(),
            asked: Instant::now(),
            command: String::new(),
            may_run: false,
            folder: Folder::default(),
            question: None,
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
                    Event::Program(bytes) => _ = session.program.add(&bytes, &mut session.above),
                    Event::End(End::Locked(why)) => return Err(Failure::failed(why)),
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
        if let Some(problem) = session.no_app() {
            return Err(Failure::usage(problem));
        }
        let Device { name, version, .. } = &session.device;
        let app = match &session.app.0 {
            Some(app) => format!(". Only the app {app}"),
            None => String::new(),
        };
        session.above.push(vec![
            coloured(CYAN, name.clone()),
            (
                Style::default(),
                format!(" {version}{app}. Tab shows the commands, Ctrl-D ends"),
            ),
        ]);
        Ok(Some(session))
    }

    /// Asks for the commands, one after the other.
    fn list(&mut self) -> Result<(), Failure> {
        self.commands.clear();
        self.apps.clear();
        self.named = 0;
        self.is_new = false;
        if self.app.0.is_some() {
            self.commands.push(Command {
                app: String::new(),
                name: HELP.into(),
                arguments: String::new(),
                help: "Lists the commands of this app".into(),
            });
        }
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
        if !command.app.is_empty() && !self.apps.contains(&command.app) {
            self.apps.push(command.app.clone());
        }
        match &self.app.0 {
            None => self.commands.push(command),
            // Nobody types the name of the app there.
            Some(app) if *app == command.app => self.commands.push(Command {
                app: String::new(),
                ..command
            }),
            Some(_) => {}
        }
        self.named += 1;
        if self.named < self.device.commands {
            return self.link.list(self.named);
        }
        self.listing = None;
        // Only once all are known, because the program can have its own.
        self.commands.extend(folder::own(&self.commands));
        Ok(())
    }

    /// What to say if the device has named all its commands, and none is of the chosen app.
    fn no_app(&self) -> Option<String> {
        let app = self.app.0.as_ref()?;
        if self.named < self.device.commands || self.apps.contains(app) {
            return None;
        }
        Some(match &self.apps[..] {
            [] => format!("the program has no app `{app}`, and no other app"),
            apps => format!("the program has no app `{app}`. It has {}", apps.join(", ")),
        })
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
        if self.is_new && !self.link.is_busy() && self.link.has_session() {
            self.asked = Instant::now();
            self.list()?;
        }
        Ok(())
    }

    fn prompt(&self) -> String {
        let app = self.app.0.iter().map(String::as_str);
        let folder = (!self.folder.is_root()).then(|| self.folder.path());
        let parts: Vec<_> = [self.device.name.as_str()]
            .into_iter()
            .chain(app)
            .chain(folder)
            .collect();
        format!("{}> ", parts.join(" "))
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
                let was_sent = self.link.give_up() != End::Silent;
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
            Event::Program(bytes) => {
                // Threads get their numbers anew then, for example.
                if self.program.add(&bytes, &mut self.above) {
                    self.folder = Folder::default();
                }
            }
            Event::Output(bytes) => match &mut self.question {
                Some(question) => question.answer.extend(bytes),
                None => _ = self.output.add(&bytes, &mut self.above),
            },
            Event::Missing(_) if self.question.is_some() => {
                self.question.iter_mut().for_each(|q| q.is_whole = false);
            }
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
                self.folder = Folder::default();
                // Once the command has ended.
                self.is_new = true;
            }
            Event::Opened(_) => {}
            Event::Listed(command) => {
                self.listed(command)?;
                if self.listing.is_none()
                    && let Some(problem) = self.no_app()
                {
                    self.above.push(vec![coloured(YELLOW, problem)]);
                }
            }
            Event::End(end) => {
                self.output.finish(&mut self.above);
                let was_running = std::mem::replace(&mut self.may_run, end == End::Running);
                let question = self.question.take();
                if let Some(question) = question
                    && (end == End::Worked || matches!(question.what, What::Names(_)))
                {
                    self.answered(question, end == End::Worked);
                    return Ok(());
                }
                let problem = match end {
                    End::Worked => return Ok(()),
                    End::Failed(problem) => problem,
                    End::UnknownCommand => self.app.unknown(),
                    End::WrongArguments => self.app.wrong(&self.command),
                    End::Silent if was_running => {
                        self.may_run = true;
                        "the device does not answer, so the command did not run. Perhaps the earlier one still runs".into()
                    }
                    End::Silent => "the device does not answer, so the command did not run".into(),
                    End::Locked(why) => why,
                    End::NotTaken => NOT_TAKEN.into(),
                    End::Unknown => NOT_KNOWN.into(),
                    End::Running => RUNNING.into(),
                    End::Forgotten => FORGOTTEN.into(),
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
                    if let Some(wanted) = self.folder.wanted(&self.commands, &self.line.before()) {
                        let line = format!("ls {}", folder::quoted(&wanted.folder));
                        self.ask(line, What::Names(wanted))?;
                        continue;
                    }
                    for c in commands {
                        let call = format!("{} {}", c.call(), c.arguments);
                        let about = format!("{call:<27}  {}", c.help);
                        self.above.push(plain(about.trim_end()));
                    }
                }
                action => return Ok(action),
            }
        }
        Ok(Action::None)
    }

    fn start_command(&mut self, line: &str) -> Result<(), Failure> {
        let name = line.split(' ').next().unwrap_or_default();
        if name.is_empty() {
            return Ok(());
        }
        if folder::has_own(&self.commands, name) {
            match name {
                CD => match self.folder.target(line) {
                    Ok(path) => {
                        let line = format!("stat {}", folder::quoted(&path));
                        self.ask(line, What::Folder(path))?;
                    }
                    Err(problem) => self.above.push(vec![coloured(RED, problem)]),
                },
                PWD if line == PWD => self.above.push(plain(self.folder.path())),
                _ => self.above.push(vec![coloured(RED, WRONG_ARGUMENTS)]),
            }
            return Ok(());
        }
        let typed = self.app.line(line);
        let whole = self.app.line(&self.folder.whole(&self.commands, line));
        if link::check(&typed).is_ok() && link::check(&whole).is_err() {
            let problem = "with the whole path, this command has more than 120 characters";
            self.above.push(vec![coloured(RED, problem)]);
            return Ok(());
        }
        self.send(whole)
    }

    /// Asks the device something that nobody typed.
    fn ask(&mut self, line: String, what: What) -> Result<(), Failure> {
        self.question = Some(Question {
            what,
            answer: Vec::new(),
            is_whole: true,
        });
        self.send(self.app.line(&line))?;
        if !self.link.is_busy() {
            self.question = None;
        }
        Ok(())
    }

    fn answered(&mut self, question: Question, worked: bool) {
        let text = String::from_utf8_lossy(&question.answer);
        match question.what {
            What::Folder(path) => {
                let problem = match text.trim_end() {
                    _ if !question.is_whole => "a part of the answer got lost. Try it again",
                    "folder" => return self.folder.go(path),
                    _ => "this is no folder",
                };
                self.above.push(vec![coloured(RED, problem)]);
            }
            // Names that did not arrive could make a wrong one look like the only one.
            What::Names(wanted) if worked && question.is_whole => {
                let names = folder::names(&text, &wanted);
                if !self.line.fill(&wanted.start, &names) {
                    self.above.push(plain(names.join("  ")));
                }
            }
            What::Names(_) => {}
        }
    }

    fn send(&mut self, line: String) -> Result<(), Failure> {
        if let Err(problem) = link::check(&line) {
            self.above.push(vec![coloured(RED, problem)]);
            return Ok(());
        }
        self.asked = Instant::now();
        // The cable is gone if this fails, and then the next `poll` says so.
        let sent = self.link.run(&line);
        self.command = line;
        sent
    }

    /// Leaves the line above, as a terminal does after Enter.
    fn echo(&mut self, text: &str) {
        let name = coloured(CYAN, self.prompt());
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
                true if self.link.is_running() => "the command runs. Ctrl-C stops waiting",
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
        let mut name = self.prompt();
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
