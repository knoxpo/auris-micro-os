//! What the board printed, as lines of plain text. Only the newest are kept.
//!
//! The board may send anything, also codes that move the cursor, rename the window or type into
//! the shell. Colours are read and kept as numbers. Everything else that is not text is dropped.

use std::{collections::VecDeque, mem, str};

use unicode_width::UnicodeWidthChar;

/// Enough for hours of output, also if every line is short.
pub const MEMORY: usize = 32 << 20;
/// In bytes. A longer line goes on in the next one.
const LONGEST_LINE: usize = 16 << 10;
/// No code for colours is longer.
const LONGEST_CODE: usize = 64;
const TAB: usize = 8;

/// In place of what cannot be shown.
const UNKNOWN: char = '\u{FFFD}';

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    /// One of the 16 colours that every terminal has.
    pub colour: Option<u8>,
    pub bold: bool,
    pub dim: bool,
    /// Only for our own parts of the screen.
    pub reverse: bool,
}

/// How many columns a character takes.
pub fn width(c: char) -> usize {
    c.width().unwrap_or(0)
}

#[derive(Debug, Default)]
pub struct Line {
    pub text: String,
    /// Where another style starts.
    styles: Vec<(usize, Style)>,
    /// It comes from this command, not from the board.
    pub is_note: bool,
}

impl Line {
    fn push(&mut self, c: char, style: Style) {
        let last = self.styles.last().map(|(_, style)| *style);
        if last.unwrap_or_default() != style {
            self.styles.push((self.text.len(), style));
        }
        self.text.push(c);
    }

    pub fn style_at(&self, byte: usize) -> Style {
        let next = self.styles.partition_point(|(start, _)| *start <= byte);
        match next.checked_sub(1) {
            Some(i) => self.styles[i].1,
            None => Style::default(),
        }
    }

    /// The part of each row, if a row has this many columns.
    pub fn rows(&self, columns: usize) -> Vec<std::ops::Range<usize>> {
        let mut rows = Vec::new();
        let (mut start, mut used) = (0, 0);
        for (i, c) in self.text.char_indices() {
            if used + width(c) > columns && i > start {
                rows.push(start..i);
                (start, used) = (i, 0);
            }
            used += width(c);
        }
        rows.push(start..self.text.len());
        rows
    }

    fn memory(&self) -> usize {
        size_of::<Self>()
            + self.text.capacity()
            + self.styles.capacity() * size_of::<(usize, Style)>()
    }
}

/// Every line has a number, which stays the same when older lines are dropped.
pub struct Log {
    lines: VecDeque<Line>,
    /// The number of the oldest line that is still there.
    first: u64,
    /// The last line, as long as it has no end.
    open: Line,
    column: usize,
    memory: usize,
    used: usize,
    reader: Reader,
    /// Lines of the board, without notes.
    pub received: u64,
}

impl Log {
    pub fn new(memory: usize) -> Self {
        Self {
            lines: VecDeque::new(),
            first: 0,
            open: Line::default(),
            column: 0,
            memory,
            used: 0,
            reader: Reader::default(),
            received: 0,
        }
    }

    pub fn add(&mut self, bytes: &[u8]) {
        // Taken out, because it hands every character back to the log.
        let mut reader = mem::take(&mut self.reader);
        reader.read(bytes, |c, style| self.push(c, style));
        self.reader = reader;
    }

    /// Adds a line of our own. The board starts again after it, without its last colour.
    pub fn note(&mut self, text: &str) {
        if !self.open.text.is_empty() {
            self.finish_line();
        }
        self.reader = Reader::default();
        self.keep(Line {
            text: format!("--- {text} ---"),
            is_note: true,
            ..Line::default()
        });
    }

    fn push(&mut self, c: char, style: Style) {
        match c {
            '\n' => return self.finish_line(),
            '\t' => {
                for _ in 0..TAB - self.column % TAB {
                    self.push(' ', style);
                }
                return;
            }
            c if width(c) == 0 && !is_mark(c) => return self.push(UNKNOWN, style),
            _ => {}
        }
        if self.open.text.len() + c.len_utf8() > LONGEST_LINE {
            self.finish_line();
        }
        self.open.push(c, style);
        self.column += width(c);
    }

    fn finish_line(&mut self) {
        self.column = 0;
        self.received += 1;
        let line = mem::take(&mut self.open);
        self.keep(line);
    }

    fn keep(&mut self, mut line: Line) {
        line.text.shrink_to_fit();
        line.styles.shrink_to_fit();
        self.used += line.memory();
        self.lines.push_back(line);
        while self.used > self.memory
            && let Some(old) = self.lines.pop_front()
        {
            self.used -= old.memory();
            self.first += 1;
        }
    }

    pub fn first(&self) -> u64 {
        self.first
    }

    /// The number after the last finished line.
    pub fn finished(&self) -> u64 {
        self.first + self.lines.len() as u64
    }

    /// The number after the last line, also if that has no end yet.
    pub fn end(&self) -> u64 {
        self.finished() + u64::from(!self.open.text.is_empty())
    }

    pub fn line(&self, number: u64) -> Option<&Line> {
        if number == self.finished() && !self.open.text.is_empty() {
            return Some(&self.open);
        }
        let index = number.checked_sub(self.first)?;
        self.lines.get(usize::try_from(index).ok()?)
    }
}

/// Characters without a width that belong to the one before, such as accents. The others would
/// only hide something or change the order of the text.
fn is_mark(c: char) -> bool {
    !matches!(c, '\u{AD}' | '\u{61C}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}'
        | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}' | '\u{E0000}'..='\u{E0FFF}')
}

/// Where the reader is in a code for the terminal.
#[derive(Debug, Default)]
enum State {
    #[default]
    Text,
    /// After Esc.
    Escape,
    /// After Esc [, with what came since.
    Code(String),
    /// A text for the terminal itself, such as the name of the window.
    Hidden,
}

#[derive(Debug, Default)]
struct Reader {
    /// The start of a character. The rest of it has not arrived yet.
    rest: Vec<u8>,
    state: State,
    style: Style,
}

impl Reader {
    /// Hands over text, ends of lines and tabs.
    fn read(&mut self, bytes: &[u8], mut show: impl FnMut(char, Style)) {
        let mut all = mem::take(&mut self.rest);
        all.extend(bytes);
        let mut bytes = all.as_slice();
        loop {
            let (text, wrong) = match str::from_utf8(bytes) {
                Ok(text) => (text, None),
                Err(e) => {
                    let text = str::from_utf8(&bytes[..e.valid_up_to()]).unwrap_or_default();
                    (text, Some(e.error_len()))
                }
            };
            for c in text.chars() {
                self.character(c, &mut show);
            }
            bytes = &bytes[text.len()..];
            match wrong {
                None => return,
                Some(None) => {
                    self.rest = bytes.to_vec();
                    return;
                }
                Some(Some(length)) => {
                    self.character(UNKNOWN, &mut show);
                    bytes = &bytes[length..];
                }
            }
        }
    }

    fn character(&mut self, c: char, show: &mut impl FnMut(char, Style)) {
        // The end of a line ends every code. Otherwise a broken one could hide all that follows.
        if c == '\n' {
            self.state = State::Text;
            return show(c, self.style);
        }
        // No code holds such a character, so it is text again.
        if !c.is_ascii() && !c.is_control() && !matches!(self.state, State::Hidden) {
            self.state = State::Text;
        }
        match (&mut self.state, c) {
            // Esc, and the characters that mean Esc with another one.
            (_, '\x1b') => self.state = State::Escape,
            (_, '\u{9B}') => self.state = State::Code(String::new()),
            (_, '\u{90}' | '\u{98}' | '\u{9D}'..='\u{9F}') => self.state = State::Hidden,
            (State::Text, '\t') => show(c, self.style),
            (State::Text, c) if c.is_control() => {}
            (State::Text, c) => show(c, self.style),
            (State::Escape, '[') => self.state = State::Code(String::new()),
            (State::Escape, ']' | 'P' | 'X' | '^' | '_') => self.state = State::Hidden,
            (State::Escape, ' '..='/') => {}
            (State::Escape, _) => self.state = State::Text,
            (State::Code(code), '@'..='~') => {
                if c == 'm' {
                    self.style = styled(self.style, code);
                }
                self.state = State::Text;
            }
            (State::Code(code), c) => {
                if code.len() < LONGEST_CODE {
                    code.push(c);
                }
            }
            (State::Hidden, '\x07' | '\u{9C}') => self.state = State::Text,
            (State::Hidden, _) => {}
        }
    }
}

/// The style after a code such as `1;31`.
fn styled(mut style: Style, code: &str) -> Style {
    let mut numbers = code.split(';').map(|part| match part {
        "" => Some(0),
        part => part.parse::<u8>().ok(),
    });
    while let Some(number) = numbers.next() {
        match number {
            Some(0) => style = Style::default(),
            Some(1) => style.bold = true,
            Some(2) => style.dim = true,
            Some(22) => (style.bold, style.dim) = (false, false),
            Some(n @ 30..=37) => style.colour = Some(n - 30),
            Some(n @ 90..=97) => style.colour = Some(n - 90 + 8),
            Some(39) => style.colour = None,
            // One of 256 colours, or red, green and blue. Only the first 16 are kept.
            Some(n @ (38 | 48)) => {
                let kind = numbers.next().flatten();
                let colour = match kind {
                    Some(5) => numbers.next().flatten().filter(|colour| *colour < 16),
                    Some(2) => numbers.nth(2).and(None),
                    _ => None,
                };
                if n == 38 {
                    style.colour = colour;
                }
            }
            _ => {}
        }
    }
    style
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log(bytes: &[u8]) -> Log {
        let mut log = Log::new(MEMORY);
        log.add(bytes);
        log
    }

    fn text(log: &Log) -> String {
        let lines = (log.first()..log.end()).map(|n| log.line(n).unwrap().text.as_str());
        lines.collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn only_text_is_left() {
        for (bytes, expected) in [
            (&b"a\r\nb"[..], "a\nb"),
            (b"a\x07\x08\0\x7Fb", "ab"),
            // Moves the cursor, clears, asks the terminal to answer.
            (b"\x1b[2J\x1b[1;1Ha\x1b[6n\x1b[?1049lb\x1bc", "ab"),
            // The name of the window, the clipboard, and one without an end.
            (b"\x1b]0;evil\x07a\x1b]52;c;ZXZpbA==\x1b\\b", "ab"),
            (b"a\x1b]0;evil\nb", "a\nb"),
            (b"\x1bP1$r0m\x1b\\a\x1b(Bb", "ab"),
            // The same codes as one character.
            ("a\u{9B}2Jb\u{9D}0;evil\u{9C}c".as_bytes(), "abc"),
            // A code inside a code.
            (b"\x1b[\x1b[2J\x1b]\x1b[31ma", "a"),
            (b"a\tb\t\tc", "a       b               c"),
            // An accent belongs to its letter. What turns the text around does not stay.
            ("e\u{301}\u{202E}x".as_bytes(), "e\u{301}\u{FFFD}x"),
        ] {
            assert_eq!(text(&log(bytes)), expected, "{bytes:?}");
            // The same one byte at a time.
            let mut slow = Log::new(MEMORY);
            bytes.iter().for_each(|byte| slow.add(&[*byte]));
            assert_eq!(text(&slow), expected, "{bytes:?}");
        }
    }

    #[test]
    fn any_bytes_become_text_without_codes() {
        // The same numbers in every run.
        let mut number = 1u32;
        let mut bytes = Vec::new();
        for _ in 0..200_000 {
            number = number.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let byte = (number >> 24) as u8;
            bytes.push(match byte {
                b'\n' => byte,
                0..40 => 0x1b,
                _ => byte,
            });
        }
        let log = log(&bytes);
        assert!(log.received > 100);
        let text = text(&log);
        assert!(text.chars().all(|c| c == '\n' || !c.is_control()));
    }

    #[test]
    fn broken_characters_are_marked() {
        assert_eq!(text(&log(b"a\xFFb\xC3(\xE2\x82")), "a\u{FFFD}b\u{FFFD}(");
        let mut log = log(b"r\xC3");
        assert_eq!(text(&log), "r");
        log.add(b"\xBCn");
        assert_eq!(text(&log), "r\u{fc}n");
    }

    #[test]
    fn colours_are_kept_as_numbers() {
        let log = log(b"a\x1b[1;31mb\nc\x1b[0md\x1b[38;5;9me\x1b[38;2;1;2;34mf\x1b[96mg\x1b[mh");
        let style = |line, byte| log.line(line).unwrap().style_at(byte);
        let red = Style {
            colour: Some(1),
            bold: true,
            ..Style::default()
        };
        assert_eq!(style(0, 0), Style::default());
        assert_eq!(style(0, 1), red);
        // It goes on in the next line.
        assert_eq!(style(1, 0), red);
        assert_eq!(style(1, 1), Style::default());
        assert_eq!(style(1, 2).colour, Some(9));
        assert_eq!(style(1, 3).colour, None);
        assert_eq!(style(1, 4).colour, Some(14));
        assert_eq!(style(1, 5), Style::default());
    }

    #[test]
    fn old_lines_are_dropped() {
        let mut log = Log::new(100_000);
        for i in 0..50_000 {
            log.add(format!("line {i}\n").as_bytes());
            assert!(log.used <= 100_000);
        }
        assert_eq!((log.received, log.end()), (50_000, 50_000));
        assert!(log.first() > 48_000, "{}", log.first());
        assert_eq!(log.line(log.first() - 1).map(|line| &line.text), None);
        assert_eq!(log.line(49_999).unwrap().text, "line 49999");
        // Empty lines and colours take memory too.
        log.add(&b"\n".repeat(200_000));
        assert!(log.lines.len() < 100_000 / size_of::<Line>() + 1);
        log.add(&b"\x1b[31ma\x1b[32mb".repeat(50_000));
        assert!(log.used <= 100_000 && log.open.text.len() <= LONGEST_LINE);
    }

    #[test]
    fn a_line_without_an_end_is_split() {
        let log = log(&b"x".repeat(LONGEST_LINE * 2 + 5));
        assert_eq!((log.finished(), log.end()), (2, 3));
        assert_eq!(text(&log).len(), LONGEST_LINE * 2 + 5 + 2);
    }

    #[test]
    fn a_note_ends_the_line_and_the_colour() {
        let mut log = log(b"\x1b[31mhalf");
        log.note("lost");
        log.add(b"new\n");
        assert_eq!(text(&log), "half\n--- lost ---\nnew");
        assert_eq!(log.line(2).unwrap().style_at(0), Style::default());
        assert_eq!(log.received, 2);
    }

    #[test]
    fn a_long_line_takes_several_rows() {
        let rows = |text: &str, columns| {
            let log = log(text.as_bytes());
            let empty = Line::default();
            let line = log.line(0).unwrap_or(&empty);
            let rows = line.rows(columns).into_iter();
            rows.map(|row| line.text[row].to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(rows("abcdefg", 3), ["abc", "def", "g"]);
        assert_eq!(rows("abc", 3), ["abc"]);
        // Two columns each.
        assert_eq!(rows("\u{65E5}\u{672C}\u{8A9E}", 5), ["日本", "語"]);
        assert_eq!(rows("日本", 1), ["日", "本"]);
        assert_eq!(rows("", 5), [""]);
    }
}
