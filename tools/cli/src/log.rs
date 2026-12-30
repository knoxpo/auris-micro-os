//! Finds the log messages between the text that a board sends, and puts them together with their texts from
//! the build. All else stays as it came, also a frame that is damaged or for somebody else.

use std::{
    env, fs, mem,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use auris_link::Receiver;
use auris_log::{
    Read,
    message::{self, MESSAGES, STATE, State},
    read_values,
};
use auris_pack::log::{Text, Texts, file_name};

use crate::{
    clock,
    output::{Failure, object, string},
};

/// Where `auris build` puts the texts, in its own folder.
pub const FOLDER: &str = "log";

/// The most bytes between the two zeros of a frame with messages.
const LONGEST: usize = 124;
/// So long, a message waits for the end of a line of text, and the start of a frame for its end.
const PATIENCE: Duration = Duration::from_millis(200);
/// So many messages wait until the device has said which build it is. It does so every second.
const WAITING: usize = 1000;

/// Something to show.
#[derive(Debug, PartialEq)]
pub enum Part {
    /// As it came.
    Bytes(Vec<u8>),
    /// A line of its own.
    Line {
        text: String,
        /// What else is known about it, as JSON.
        json: String,
    },
}

impl Part {
    /// For whoever takes only text.
    pub fn into_bytes(self) -> Vec<u8> {
        match self {
            Self::Bytes(bytes) => bytes,
            Self::Line { text, .. } => (text + "\n").into_bytes(),
        }
    }
}

/// Where the texts are.
#[derive(Clone, Debug, Default)]
pub struct Places {
    /// What a person has named. Then nothing else is searched.
    named: Option<PathBuf>,
    folders: Vec<PathBuf>,
}

impl Places {
    /// Without a name, it is the project around the current folder.
    pub fn new(named: Option<&str>) -> Result<Self, Failure> {
        if let Some(name) = named {
            let path = PathBuf::from(name);
            if path.is_file() {
                read(&path).map_err(|why| Failure::usage(format!("cannot use {name}: {why}")))?;
            } else if !path.is_dir() {
                return Err(Failure::usage(format!(
                    "there is no {name} for --log-texts"
                )));
            }
            return Ok(Self {
                named: Some(path),
                folders: Vec::new(),
            });
        }
        // Without Cargo, which takes a while. The build ID says whether a file is the right one.
        let set = ["CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR"];
        let set = set.iter().filter_map(env::var_os).map(PathBuf::from);
        let here = env::current_dir().unwrap_or_default();
        let around = here.ancestors().map(|folder| folder.join("target"));
        let folders = set
            .chain(around)
            .map(|target| target.join("auris").join(FOLDER));
        Ok(Self {
            named: None,
            folders: folders.collect(),
        })
    }

    /// Looks here first.
    pub fn first(mut self, folder: PathBuf) -> Self {
        self.folders.insert(0, folder);
        self
    }

    /// The texts of this build. The error says why there are none.
    fn find(&self, build: &[u8; 8]) -> Result<Texts, String> {
        let name = file_name(build);
        if let Some(file) = self.named.as_deref().filter(|path| path.is_file()) {
            return check(read(file)?, file, build);
        }
        for folder in self.named.iter().chain(&self.folders) {
            let file = folder.join(&name);
            if file.is_file() {
                return check(read(&file)?, &file, build);
            }
        }
        Err(match &self.named {
            Some(folder) => format!("there is no {name} in {}", folder.display()),
            None => format!(
                "there is no {name} in target/auris/{FOLDER} here. Go to the project that built it, or name the file with --log-texts"
            ),
        })
    }
}

/// Somebody may have renamed the file. What it says itself counts.
fn check(texts: Texts, file: &Path, build: &[u8; 8]) -> Result<Texts, String> {
    if texts.build == *build {
        return Ok(texts);
    }
    Err(format!("{} belongs to another build", file.display()))
}

fn read(file: &Path) -> Result<Texts, String> {
    let show = file.display();
    let text = fs::read_to_string(file).map_err(|e| format!("cannot read {show}: {e}"))?;
    Texts::from_file(&text).ok_or_else(|| format!("{show} does not hold log texts, or is damaged"))
}

struct Entry {
    number: u16,
    text: u16,
    time: u64,
    values: Vec<u8>,
}

pub struct Decoder {
    places: Places,
    /// What came after a zero, which may be a frame.
    frame: Option<Vec<u8>>,
    /// When the last byte came.
    last: Instant,
    /// When the last text came, and whether some came just now.
    last_text: Instant,
    is_text: bool,
    /// Whether a line of text has begun and not ended.
    is_open: bool,
    /// Lines that wait for its end.
    lines: Vec<Part>,
    out: Vec<Part>,

    /// The build that runs, and its texts if there are any.
    build: Option<([u8; 8], Option<Texts>)>,
    /// The next running number.
    expected: Option<u32>,
    /// The time of the last message.
    time: u64,
    /// Messages of a build that is not known yet.
    unknown: Vec<Entry>,

    /// The device has asked for the time of day, with this number. It is no part of the log, but only this sees the
    /// frames.
    pub wants_time: Option<u16>,
}

impl Decoder {
    pub fn new(places: Places) -> Self {
        Self {
            places,
            frame: None,
            last: Instant::now(),
            last_text: Instant::now(),
            is_text: false,
            is_open: false,
            lines: Vec::new(),
            out: Vec::new(),
            build: None,
            expected: None,
            time: 0,
            unknown: Vec::new(),
            wants_time: None,
        }
    }

    /// Takes what has arrived by now, which may be nothing. Returns what to show.
    pub fn take(&mut self, bytes: &[u8], now: Instant) -> Vec<Part> {
        // Only if nothing is there. A busy computer can be late, although the rest has arrived long ago.
        if bytes.is_empty() {
            let long_ago = |then| now.saturating_duration_since(then) >= PATIENCE;
            if long_ago(self.last) {
                self.give_up_frame();
            }
            if long_ago(self.last_text) {
                self.give_up_line();
            }
            return mem::take(&mut self.out);
        }
        self.last = now;
        self.is_text = false;
        for &byte in bytes {
            self.byte(byte);
        }
        if self.is_text {
            self.last_text = now;
        }
        mem::take(&mut self.out)
    }

    /// The board is gone or was restarted, or nobody looks any more.
    pub fn finish(&mut self) -> Vec<Part> {
        self.show_unknown();
        self.give_up_frame();
        self.give_up_line();
        (self.build, self.expected) = (None, None);
        mem::take(&mut self.out)
    }

    fn give_up_frame(&mut self) {
        if let Some(frame) = self.frame.take() {
            self.bytes(&[0]);
            self.bytes(&frame);
        }
    }

    fn give_up_line(&mut self) {
        if self.is_open && !self.lines.is_empty() {
            self.bytes(b"\n");
        }
    }

    fn byte(&mut self, byte: u8) {
        let Some(frame) = &mut self.frame else {
            match byte {
                0 => self.frame = Some(Vec::new()),
                _ => self.bytes(&[byte]),
            }
            return;
        };
        if byte != 0 {
            frame.push(byte);
            // The version comes second, after a byte that belongs to the coding.
            if frame.len() > LONGEST || frame.len() == 2 && byte != 1 {
                let frame = mem::take(frame);
                self.frame = None;
                self.bytes(&[0]);
                self.bytes(&frame);
            }
            return;
        }
        let frame = mem::take(frame);
        let mut receiver = Receiver::<LONGEST>::new();
        for &byte in &frame {
            receiver.take(byte);
        }
        let is_mine = receiver.take(0).is_some_and(|frame| {
            if clock::is_wanted(&frame) {
                self.wants_time = Some(frame.number);
            }
            clock::is_answer(&frame) || self.message(frame.kind, frame.message)
        });
        if is_mine {
            self.frame = None;
        } else {
            // This zero may start the next one. `self.frame` is empty again already.
            self.bytes(&[0]);
            self.bytes(&frame);
        }
    }

    fn bytes(&mut self, bytes: &[u8]) {
        self.is_text = true;
        for &byte in bytes {
            match self.out.last_mut() {
                Some(Part::Bytes(last)) => last.push(byte),
                _ => self.out.push(Part::Bytes(vec![byte])),
            }
            if byte != b'\r' {
                self.is_open = byte != b'\n';
            }
            if !self.is_open {
                self.out.append(&mut self.lines);
            }
        }
    }

    fn line(&mut self, text: String, json: &[(&str, String)]) {
        let json = object(json);
        let line = Part::Line { text, json };
        match self.is_open {
            true => self.lines.push(line),
            false => self.out.push(line),
        }
    }

    /// Returns false if this is not about the log.
    fn message(&mut self, kind: u8, bytes: &[u8]) -> bool {
        match kind {
            STATE => {
                let Some(state) = State::read(bytes) else {
                    return false;
                };
                self.state(state);
            }
            MESSAGES => {
                let Some(messages) = message::read(bytes) else {
                    return false;
                };
                for m in messages {
                    self.entry(Entry {
                        number: m.number,
                        text: m.text,
                        time: m.time,
                        values: m.values.to_vec(),
                    });
                }
            }
            _ => return false,
        }
        true
    }

    fn state(&mut self, state: State) {
        if state.first {
            // These came from an earlier start, which may have been another build.
            self.show_unknown();
            self.start_again();
            self.expected = Some(0);
        }
        if self
            .build
            .as_ref()
            .is_none_or(|(build, _)| *build != state.build)
        {
            let id = file_name(&state.build).replace(".txt", "");
            let texts = match state.build {
                [0, 0, 0, 0, 0, 0, 0, 0] => Err(
                    "the device cannot read its own build ID, so the texts are not known".into(),
                ),
                build => self.places.find(&build),
            };
            let texts = texts.map_err(|why| {
                let text = format!("--- no texts for the log of build {id}: {why} ---");
                self.line(
                    text,
                    &[("build_id", string(&id)), ("problem", string(&why))],
                );
            });
            self.build = Some((state.build, texts.ok()));
        }
        self.show_unknown();
        // Behind what was expected, it is a start that nobody saw.
        let lost = self.expected.map_or(0, |expected| {
            let ahead = state.next.wrapping_sub(expected);
            if ahead < 1 << 31 { ahead } else { state.next }
        });
        self.lost(lost);
        self.expected = Some(state.next);
    }

    fn start_again(&mut self) {
        (self.build, self.expected, self.time) = (None, None, 0);
    }

    fn entry(&mut self, entry: Entry) {
        let ahead = self
            .expected
            .map(|expected| entry.number.wrapping_sub(expected as u16));
        // Time and numbers only go up. Otherwise, this is a start that nobody saw, maybe of another build.
        if entry.time < self.time || ahead.is_some_and(|ahead| ahead >= 1 << 15) {
            self.show_unknown();
            self.start_again();
        }
        self.time = entry.time;
        if self.build.is_none() {
            self.unknown.push(entry);
            if self.unknown.len() > WAITING {
                self.show_unknown();
            }
            return;
        }
        self.show(&entry);
    }

    /// Those that waited for the build are shown now, whether it is known or not.
    fn show_unknown(&mut self) {
        for entry in mem::take(&mut self.unknown) {
            self.show(&entry);
        }
    }

    fn show(&mut self, entry: &Entry) {
        if let Some(expected) = self.expected {
            let ahead = u32::from(entry.number.wrapping_sub(expected as u16));
            self.lost(ahead);
            self.expected = Some(expected.wrapping_add(ahead).wrapping_add(1));
        } else {
            self.expected = Some(u32::from(entry.number) + 1);
        }
        let time = format!(
            "{:>5}.{:06}",
            entry.time / 1_000_000,
            entry.time % 1_000_000
        );
        let time_json = ("time_us", entry.time.to_string());
        let texts = self.build.as_ref().and_then(|(_, texts)| texts.as_ref());
        let known = texts.and_then(|texts| {
            let text = texts.texts.get(&entry.text)?;
            Some((text.clone(), fill(text, &entry.values)?))
        });
        if let Some((
            Text {
                level, file, line, ..
            },
            text,
        )) = known
        {
            self.line(
                format!("{time}  {level:<5}  {text}  ({file}:{line})"),
                &[
                    time_json,
                    ("level", string(&level)),
                    ("text", string(&text)),
                    ("file", string(&file)),
                    ("line", line.to_string()),
                ],
            );
            return;
        }
        let number = format!("{:#06x}", entry.text);
        let values = read_values(&entry.values)
            .map(|value| value.map_or("damaged".into(), |value| one(value, "")))
            .collect::<Vec<_>>();
        let colon = if values.is_empty() { "" } else { ": " };
        self.line(
            format!("{time}  ?      text {number}{colon}{}", values.join(", ")),
            &[
                time_json,
                ("text_number", string(&number)),
                ("values", string(&values.join(", "))),
            ],
        );
    }

    fn lost(&mut self, count: u32) {
        let text = match count {
            0 => return,
            1 => "--- 1 log message was lost here ---".into(),
            _ => format!("--- {count} log messages were lost here ---"),
        };
        self.line(text, &[("lost", count.to_string())]);
    }
}

/// Puts the values into the text. `None` if they do not belong together.
fn fill(text: &Text, values: &[u8]) -> Option<String> {
    let mut values = read_values(values);
    let mut out = String::new();
    let mut rest = text.text.chars().peekable();
    while let Some(c) = rest.next() {
        if matches!(c, '{' | '}') && rest.next_if_eq(&c).is_none() {
            let format: String = rest.by_ref().take_while(|c| *c != '}').collect();
            out += &one(values.next()?.ok()?, format.trim_start_matches(':'));
        } else {
            out.push(c);
        }
    }
    values.next().is_none().then_some(out)
}

fn one(value: Read, format: &str) -> String {
    let digits = format
        .strip_prefix('.')
        .and_then(|digits| digits.parse().ok());
    let hex = |number: u64| match format {
        "x" => format!("{number:x}"),
        "#x" => format!("{number:#x}"),
        _ => number.to_string(),
    };
    match value {
        Read::Unsigned(number) => hex(number),
        // How many bits it had is not known. So this is not the two's complement, as Rust would show it.
        Read::Signed(number) if number < 0 => format!("-{}", hex(number.unsigned_abs())),
        Read::Signed(number) => hex(number.unsigned_abs()),
        Read::Bool(yes) => yes.to_string(),
        Read::Float(number) => match digits {
            Some(digits) => format!("{number:.digits$}"),
            None => number.to_string(),
        },
        Read::Text { text, cut } => {
            // A message is one line, whatever is in there.
            let safe = text.chars().map(|c| match c.is_control() {
                true => c.escape_default().to_string(),
                false => c.into(),
            });
            safe.chain(cut.then(|| "\u{2026}".into())).collect()
        }
    }
}

#[cfg(test)]
mod tests;
