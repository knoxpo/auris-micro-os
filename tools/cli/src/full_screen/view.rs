//! What the full screen shows, and what each key does. It knows no terminal and no board.

use std::{collections::VecDeque, mem, ops::Range, time::Duration};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::log::{Line, Log, MEMORY, Style, width};

/// How long a message stays.
const MESSAGE: Duration = Duration::from_secs(5);
/// The two lines at the bottom.
const BELOW: usize = 2;
/// The lines above and below the help.
const BORDER: usize = 2;

const RED: u8 = 1;
const GREEN: u8 = 2;
const YELLOW: u8 = 3;

/// Short enough for the smallest window.
const KEYS: &[(&str, &str)] = &[
    ("Up Down  k j", "one line back or on"),
    ("PgUp PgDn  b", "one page back or on"),
    ("Home  g", "the oldest line"),
    ("End  G  f", "follow the newest line"),
    ("Space  p", "pause, but collect"),
    ("/", "search"),
    ("n  N", "next, previous match"),
    ("Esc", "end the search"),
    ("r", "restart the board"),
    ("s", "save all to a new file"),
    ("?  h", "these keys"),
    #[cfg(unix)]
    ("Ctrl-Z", "shell. `fg` returns"),
    ("q  Ctrl-C", "quit"),
];

/// Text with one style after another.
pub type Row = Vec<(Style, String)>;

/// What a key asks for that the view cannot do itself.
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    None,
    Quit,
    Restart,
    Save,
    Stop,
    /// Something else has written on the screen.
    DrawAgain,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Connection {
    Connected,
    /// The port is there but cannot be used, for this reason.
    Lost(String),
    /// There is no such port now.
    Waiting,
}

/// A line, and a row in it, because a long line takes several.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Position {
    line: u64,
    row: usize,
}

struct Search {
    text: String,
    /// The numbers of all finished lines with the text.
    found: VecDeque<u64>,
    /// The first line that was not searched yet.
    next: u64,
    /// The line that was jumped to.
    current: Option<u64>,
}

pub struct View {
    pub log: Log,
    pub connection: Connection,
    /// Since the start.
    pub now: Duration,
    /// The file that gets every line.
    pub recording: Option<String>,
    port: String,
    rows: usize,
    columns: usize,
    /// The first row to show, or nothing to follow the newest line.
    top: Option<Position>,
    /// While paused, the number after the last line to show.
    paused: Option<u64>,
    search: Option<Search>,
    /// The search as it is typed.
    input: Option<String>,
    /// The first key in the list of keys, while that is open.
    help: Option<usize>,
    message: Option<(String, Duration)>,
}

impl View {
    pub fn new(port: String) -> Self {
        Self {
            log: Log::new(MEMORY),
            connection: Connection::Connected,
            now: Duration::ZERO,
            recording: None,
            port,
            rows: 24,
            columns: 80,
            top: None,
            paused: None,
            search: None,
            input: None,
            help: None,
            message: None,
        }
    }

    pub fn resize(&mut self, rows: usize, columns: usize) {
        (self.rows, self.columns) = (rows, columns.max(1));
    }

    pub fn say(&mut self, message: impl Into<String>) {
        self.message = Some((message.into(), self.now + MESSAGE));
    }

    /// Reads new lines for the search. Call it after everything that adds lines.
    pub fn update(&mut self) {
        if let Some(search) = &mut self.search {
            let first = self.log.first();
            for number in search.next.max(first)..self.log.finished() {
                let line = self.log.line(number).expect("it is there");
                if !find(&line.text, &search.text).is_empty() {
                    search.found.push_back(number);
                }
            }
            search.next = self.log.finished();
            let old = search.found.partition_point(|number| *number < first);
            search.found.drain(..old);
        }
    }

    pub fn key(&mut self, key: KeyEvent) -> Action {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char('c') => return Action::Quit,
                KeyCode::Char('z') if cfg!(unix) => return Action::Stop,
                KeyCode::Char('l') => return Action::DrawAgain,
                KeyCode::Char('u') if self.input.is_some() => self.input = Some(String::new()),
                _ => {}
            }
            return Action::None;
        }
        self.message = None;
        if let Some(input) = &mut self.input {
            match key.code {
                KeyCode::Char(c) if !c.is_control() && width(c) > 0 => input.push(c),
                KeyCode::Backspace if input.is_empty() => self.input = None,
                KeyCode::Backspace => _ = input.pop(),
                KeyCode::Esc => self.input = None,
                KeyCode::Enter => {
                    let text = mem::take(input);
                    self.input = None;
                    self.start_search(text);
                }
                _ => {}
            }
            return Action::None;
        }
        if let Some(first) = self.help {
            self.help = match key.code {
                KeyCode::Char('q') => return Action::Quit,
                KeyCode::Up | KeyCode::Char('k') => Some(first.saturating_sub(1)),
                KeyCode::Down | KeyCode::Char('j') => Some(self.last_help().min(first + 1)),
                _ => None,
            };
            return Action::None;
        }
        let page = self.height().saturating_sub(1).max(1);
        match key.code {
            KeyCode::Char('q') => return Action::Quit,
            KeyCode::Char('r') => return Action::Restart,
            KeyCode::Char('s') => return Action::Save,
            KeyCode::Up | KeyCode::Char('k') => self.back(1),
            KeyCode::Down | KeyCode::Char('j') => self.on(1),
            KeyCode::PageUp | KeyCode::Char('b') => self.back(page),
            KeyCode::PageDown => self.on(page),
            KeyCode::Home | KeyCode::Char('g') => self.back(usize::MAX),
            KeyCode::End | KeyCode::Char('G' | 'f') => (self.top, self.paused) = (None, None),
            KeyCode::Char(' ' | 'p') => {
                self.paused = match self.paused {
                    None => Some(self.log.end()),
                    Some(_) => None,
                }
            }
            KeyCode::Char('/') => self.input = Some(String::new()),
            KeyCode::Char('n') => self.next_match(true),
            KeyCode::Char('N') => self.next_match(false),
            KeyCode::Esc => self.search = None,
            KeyCode::Char('?' | 'h') => self.help = Some(0),
            _ => {}
        }
        Action::None
    }

    /// The rows for the output.
    fn height(&self) -> usize {
        self.rows.saturating_sub(BELOW)
    }

    /// The number after the last line to show. A pause ends when all its lines are gone.
    fn end(&self) -> u64 {
        let end = self.log.end();
        self.paused
            .map_or(end, |paused| paused.max(self.log.first() + 1).min(end))
    }

    fn rows_of(&self, line: u64) -> usize {
        self.log
            .line(line)
            .map_or(1, |line| line.rows(self.columns).len())
    }

    fn up(&self, mut from: Position, mut rows: usize) -> Position {
        while rows > from.row {
            if from.line <= self.log.first() {
                return Position { row: 0, ..from };
            }
            rows -= from.row + 1;
            from.line -= 1;
            from.row = self.rows_of(from.line) - 1;
        }
        from.row -= rows;
        from
    }

    fn down(&self, mut from: Position, mut rows: usize) -> Position {
        while from.line < self.end() {
            let left = self.rows_of(from.line) - 1 - from.row;
            if rows <= left {
                break;
            }
            rows -= left + 1;
            from = Position {
                line: from.line + 1,
                row: 0,
            };
        }
        from.row += rows;
        from
    }

    /// The first row when the last line is at the bottom.
    fn last_page(&self) -> Position {
        let oldest = Position {
            line: self.log.first(),
            row: 0,
        };
        let Some(line) = self.end().checked_sub(1).filter(|l| *l >= oldest.line) else {
            return oldest;
        };
        let row = self.rows_of(line) - 1;
        self.up(Position { line, row }, self.height().saturating_sub(1))
    }

    /// The first row to show. Older lines may be gone, and the window may have another size.
    fn first_row(&self) -> Position {
        let last = self.last_page();
        let Some(mut top) = self.top else {
            return last;
        };
        if top.line < self.log.first() {
            top = Position {
                line: self.log.first(),
                row: 0,
            };
        }
        top.row = top.row.min(self.rows_of(top.line) - 1);
        top.min(last)
    }

    fn back(&mut self, rows: usize) {
        let top = self.up(self.first_row(), rows);
        if top < self.last_page() {
            self.top = Some(top);
        }
    }

    fn on(&mut self, rows: usize) {
        let top = self.down(self.first_row(), rows);
        self.top = Some(top).filter(|top| *top < self.last_page());
    }

    /// The part of each line that is on the screen.
    fn visible(&self) -> Vec<(u64, Range<usize>)> {
        let top = self.first_row();
        let mut visible = Vec::new();
        for number in top.line..self.end() {
            let Some(line) = self.log.line(number) else {
                break;
            };
            let skipped = if number == top.line { top.row } else { 0 };
            for row in line.rows(self.columns).into_iter().skip(skipped) {
                if visible.len() == self.height() {
                    return visible;
                }
                visible.push((number, row));
            }
        }
        visible
    }

    fn start_search(&mut self, text: String) {
        if text.is_empty() {
            return;
        }
        self.search = Some(Search {
            text,
            found: VecDeque::new(),
            next: 0,
            current: None,
        });
        self.update();
        // The newest one that is on the screen or above it, or else the next one.
        let below = self.visible().last().map_or(0, |(line, _)| line + 1);
        let end = self.end();
        if let Some(search) = &mut self.search {
            let before = search.found.partition_point(|line| *line < below);
            let line = search.found.get(before.saturating_sub(1)).copied();
            search.current = line.filter(|line| *line < end);
        }
        self.show_match();
    }

    /// Goes on at the other end after the last one.
    fn next_match(&mut self, forward: bool) {
        let end = self.end();
        let Some(search) = &mut self.search else {
            self.say("Press / to search first");
            return;
        };
        let count = search.found.partition_point(|line| *line < end);
        let from = search.current.unwrap_or(0);
        let index = if forward {
            search.found.partition_point(|line| *line <= from)
        } else {
            search.found.partition_point(|line| *line < from) + count.saturating_sub(1)
        };
        let around = if forward {
            index >= count
        } else {
            index + 1 == count
        };
        search.current = search.found.get(index % count.max(1)).copied();
        search.current = search.current.filter(|_| count > 0);
        if around && count > 0 {
            self.say(if forward {
                "That was the last one. This is the first"
            } else {
                "That was the first one. This is the last"
            });
        }
        self.show_match();
    }

    /// Puts the line of the search into the middle.
    fn show_match(&mut self) {
        let Some(search) = &self.search else { return };
        let Some(line) = search.current else {
            let message = format!("Nothing here contains {:?}", search.text);
            return self.say(message);
        };
        let text = self.log.line(line).expect("it is there");
        let start = find(&text.text, &search.text)
            .first()
            .map_or(0, |found| found.start);
        let rows = text.rows(self.columns);
        let row = rows.partition_point(|row| row.end <= start);
        let row = row.min(rows.len() - 1);
        self.top = Some(self.up(Position { line, row }, self.height() / 2));
    }

    /// The whole screen, one row after another.
    pub fn draw(&self) -> Vec<Row> {
        let mut rows: Vec<Row> = self
            .visible()
            .into_iter()
            .map(|(number, part)| self.draw_part(number, part))
            .collect();
        if rows.is_empty() && self.log.received == 0 {
            let text = "Nothing has arrived from the board yet.";
            rows.push(dim(text));
        }
        rows.resize(self.height(), Row::new());
        if let Some(first) = self.help {
            self.draw_help(&mut rows, first.min(self.last_help()));
        }
        rows.push(self.draw_status());
        rows.push(self.draw_last());
        // The status is more important than the output.
        let extra = rows.len().saturating_sub(self.rows);
        rows.drain(..extra);
        rows.into_iter().map(|row| cut(row, self.columns)).collect()
    }

    fn draw_part(&self, number: u64, part: Range<usize>) -> Row {
        let line = self.log.line(number).expect("it is there");
        let search = self.search.as_ref();
        let found = search.map_or(Vec::new(), |search| find(&line.text, &search.text));
        let current = search.is_some_and(|search| search.current == Some(number));
        let mut row = Row::new();
        for (i, c) in line.text[part.clone()].char_indices() {
            let i = part.start + i;
            let mut style = style_of(line, i);
            if found.iter().any(|found| found.contains(&i)) {
                style = Style {
                    colour: current.then_some(YELLOW),
                    bold: current,
                    reverse: true,
                    dim: false,
                };
            }
            match row.last_mut() {
                Some((last, text)) if *last == style => text.push(c),
                _ => row.push((style, c.into())),
            }
        }
        row
    }

    /// The first key when the last one is at the bottom of the help.
    fn last_help(&self) -> usize {
        KEYS.len()
            .saturating_sub(self.height().saturating_sub(BORDER))
    }

    fn draw_help(&self, rows: &mut [Row], first: usize) {
        let names = KEYS.iter().map(|(name, _)| name.len()).max().unwrap_or(0);
        let about = KEYS.iter().map(|(_, about)| about.len()).max().unwrap_or(0);
        let inside = names + about + 4;
        let line = "─".repeat(inside);
        let mut help = vec![format!("╭{line}╮")];
        for (name, about) in KEYS[first..].iter().take(rows.len().saturating_sub(BORDER)) {
            let text = format!(" {name:<names$}  {about}");
            help.push(format!("│{text:<inside$}│"));
        }
        help.push(format!("╰{line}╯"));
        let left = self.columns.saturating_sub(inside + 2) / 2;
        let above = rows.len().saturating_sub(help.len()) / 2;
        for (row, text) in rows.iter_mut().skip(above).zip(help) {
            *row = vec![(Style::default(), format!("{:left$}{text}", ""))];
        }
    }

    /// The most important first. What does not fit is left out.
    fn draw_status(&self) -> Row {
        let (state, colour) = match self.connection {
            Connection::Connected => ("connected", GREEN),
            Connection::Lost(_) => ("connection lost", RED),
            Connection::Waiting => ("waiting for the board", YELLOW),
        };
        let mode = match (self.paused, self.top) {
            (Some(end), _) => format!("paused, {} new", self.log.end().saturating_sub(end)),
            (None, Some(_)) => "scrolled back".into(),
            (None, None) => "following".into(),
        };
        let seconds = self.now.as_secs();
        let mut parts = vec![
            mode,
            format!(
                "{}:{:02}:{:02}",
                seconds / 3600,
                seconds / 60 % 60,
                seconds % 60
            ),
            lines(self.log.received),
        ];
        if let Some(file) = &self.recording {
            parts.push(format!("saves to {file}"));
        }
        let bar = Style {
            reverse: true,
            ..Style::default()
        };
        let state_style = Style {
            colour: Some(colour),
            bold: true,
            ..bar
        };
        let mut text = String::new();
        let mut left = self.columns.saturating_sub(state.len() + 2);
        let mut add = |part: &str| {
            let part = format!("│ {part} ");
            let columns: usize = part.chars().map(width).sum();
            let fits = columns <= left;
            if fits {
                left -= columns;
                text += &part;
            }
            fits
        };
        for part in &parts {
            add(part);
        }
        if !add(&self.port) {
            // The name alone, without its folder.
            add(self.port.rsplit('/').next().unwrap_or_default());
        }
        text += &" ".repeat(left);
        vec![(state_style, format!(" {state} ")), (bar, text)]
    }

    /// The search as it is typed, a message, or the most important keys.
    fn draw_last(&self) -> Row {
        if let Some(input) = &self.input {
            let cursor = Style {
                reverse: true,
                ..Style::default()
            };
            // The end is where somebody types.
            let mut text = input.as_str();
            while text.chars().map(width).sum::<usize>() + 3 > self.columns
                && let Some(c) = text.chars().next()
            {
                text = &text[c.len_utf8()..];
            }
            let text = format!("/{text}");
            return vec![(Style::default(), text), (cursor, " ".into())];
        }
        if self.help.is_some() {
            return dim(match self.last_help() {
                0 => "Any key closes this",
                _ => "Up Down more keys   Others close this",
            });
        }
        let message = self.message.as_ref().filter(|(_, end)| self.now < *end);
        if let Some((message, _)) = message {
            let bold = Style {
                bold: true,
                ..Style::default()
            };
            return vec![(bold, message.clone())];
        }
        if let Connection::Lost(reason) = &self.connection {
            return vec![(Style::default(), format!("{reason}. Trying again"))];
        }
        if let Some(search) = &self.search {
            let place = search.current.map_or(0, |current| {
                search.found.partition_point(|line| *line <= current)
            });
            return dim(&format!(
                "{place} of {} with {:?}   n next   N previous   Esc end",
                lines(search.found.len() as u64),
                search.text
            ));
        }
        let mut text = String::new();
        for key in [
            "q quit",
            "? keys",
            "Space pause",
            "/ search",
            "r restart",
            "s save",
        ] {
            if text.len() + key.len() > self.columns {
                break;
            }
            text += key;
            text += "   ";
        }
        dim(text.trim_end())
    }
}

fn style_of(line: &Line, byte: usize) -> Style {
    if line.is_note {
        return Style {
            colour: Some(YELLOW),
            ..Style::default()
        };
    }
    line.style_at(byte)
}

pub fn lines(count: u64) -> String {
    match count {
        1 => "1 line".into(),
        _ => format!("{count} lines"),
    }
}

fn dim(text: &str) -> Row {
    let style = Style {
        dim: true,
        ..Style::default()
    };
    vec![(style, text.into())]
}

/// Drops what does not fit into a row.
fn cut(row: Row, columns: usize) -> Row {
    let mut left = columns;
    let mut out = Row::new();
    for (style, text) in row {
        let mut end = text.len();
        for (i, c) in text.char_indices() {
            match left.checked_sub(width(c)) {
                Some(rest) => left = rest,
                None => {
                    (end, left) = (i, 0);
                    break;
                }
            }
        }
        out.push((style, text[..end].to_owned()));
    }
    out
}

/// Every place with this text. Capital letters only matter if the text has one.
fn find(line: &str, text: &str) -> Vec<Range<usize>> {
    let exact = text.chars().any(char::is_uppercase);
    let same = |a: char, b: char| a == b || !exact && a.to_lowercase().eq(b.to_lowercase());
    let mut found = Vec::new();
    let mut from = 0;
    for (start, _) in line.char_indices() {
        if start < from {
            continue;
        }
        let mut rest = line[start..].chars();
        if text
            .chars()
            .all(|c| rest.next().is_some_and(|other| same(other, c)))
        {
            from = line.len() - rest.as_str().len();
            found.push(start..from);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(rows: usize, columns: usize, output: &str) -> View {
        let mut view = View::new("/dev/board".into());
        view.resize(rows, columns);
        add(&mut view, output);
        view
    }

    fn add(view: &mut View, output: &str) {
        view.log.add(output.as_bytes());
        view.update();
    }

    fn numbered(lines: Range<usize>) -> String {
        lines.map(|i| format!("line {i}\n")).collect()
    }

    fn press(view: &mut View, keys: &str) -> Action {
        let mut action = Action::None;
        for c in keys.chars() {
            let code = match c {
                '\r' => KeyCode::Enter,
                '\x1b' => KeyCode::Esc,
                '\x7f' => KeyCode::Backspace,
                '↑' => KeyCode::Up,
                '↓' => KeyCode::Down,
                '⇞' => KeyCode::PageUp,
                '⇟' => KeyCode::PageDown,
                c => KeyCode::Char(c),
            };
            action = view.key(code.into());
        }
        action
    }

    fn shown(view: &View) -> Vec<String> {
        let rows = view.draw().into_iter();
        rows.map(|row| row.into_iter().map(|(_, text)| text).collect())
            .collect()
    }

    /// The rows of the output, without the two below.
    fn output(view: &View) -> Vec<String> {
        let mut rows = shown(view);
        rows.truncate(rows.len() - BELOW);
        rows
    }

    #[track_caller]
    fn assert_status(view: &View, text: &str) {
        let rows = shown(view);
        assert!(rows[rows.len() - 2].contains(text), "{rows:?}");
    }

    #[test]
    fn it_follows_until_it_is_scrolled() {
        let mut view = view(5, 60, &numbered(0..10));
        assert_eq!(output(&view), ["line 7", "line 8", "line 9"]);
        assert_status(&view, "following");
        press(&mut view, "↑↑");
        assert_eq!(output(&view), ["line 5", "line 6", "line 7"]);
        add(&mut view, &numbered(10..20));
        assert_eq!(output(&view), ["line 5", "line 6", "line 7"]);
        assert_status(&view, "scrolled back");
        press(&mut view, "⇞");
        assert_eq!(output(&view)[0], "line 3");
        press(&mut view, "g↑⇞");
        assert_eq!(output(&view)[0], "line 0");
        press(&mut view, "⇟↓");
        assert_eq!(output(&view)[0], "line 3");
        // At the end it follows again.
        press(&mut view, "⇟⇟⇟⇟⇟⇟⇟⇟⇟");
        assert_status(&view, "following");
        add(&mut view, "new");
        assert_eq!(output(&view), ["line 18", "line 19", "new"]);
        press(&mut view, "gG");
        assert_eq!(output(&view), ["line 18", "line 19", "new"]);
        // Everything fits, so there is nothing to scroll.
        let mut short = self::view(9, 60, "a\nb");
        press(&mut short, "↑⇞g");
        assert_status(&short, "following");
        assert_eq!(output(&short)[..3], ["a", "b", ""]);
    }

    #[test]
    fn a_pause_collects_the_output() {
        let mut view = view(5, 60, &numbered(0..10));
        press(&mut view, " ");
        add(&mut view, &numbered(10..14));
        assert_eq!(output(&view), ["line 7", "line 8", "line 9"]);
        assert_status(&view, "paused, 4 new");
        press(&mut view, "↑");
        assert_eq!(output(&view)[2], "line 8");
        press(&mut view, "↓↓↓");
        assert_eq!(output(&view)[2], "line 9");
        press(&mut view, " ");
        assert_eq!(output(&view)[2], "line 13");
        press(&mut view, " ");
        add(&mut view, "last");
        press(&mut view, "f");
        assert_eq!(output(&view)[2], "last");
        assert_status(&view, "following");
    }

    #[test]
    fn dropped_lines_leave_the_screen() {
        for keys in ["g", " ", " g", "/line 1\r"] {
            let mut view = view(6, 60, "");
            view.log = Log::new(5000);
            add(&mut view, &numbered(0..20));
            press(&mut view, keys);
            add(&mut view, &numbered(20..5000));
            let oldest = format!("line {}", view.log.first());
            assert_eq!(output(&view)[0], oldest, "{keys:?}");
            press(&mut view, "↓nN↑");
            view.draw();
        }
    }

    #[test]
    fn a_long_line_scrolls_row_by_row() {
        let mut view = view(4, 5, "one\nabcdefghijkl\n");
        assert_eq!(output(&view), ["fghij", "kl"]);
        press(&mut view, "↑");
        assert_eq!(output(&view), ["abcde", "fghij"]);
        press(&mut view, "↑");
        assert_eq!(output(&view), ["one", "abcde"]);
        press(&mut view, "↓");
        // Another width while it is scrolled.
        view.resize(4, 20);
        assert_eq!(output(&view), ["one", "abcdefghijkl"]);
    }

    #[test]
    fn search_goes_both_ways_and_around() {
        let text = "Error a\nx\nx\nx\nerror b\nx\nx\nx\nERROR c\nx\nx\nx\n";
        let mut view = view(5, 70, text);
        press(&mut view, "/erroR\x7fr\r");
        let middle = |view: &View| output(view)[1].clone();
        assert_eq!(middle(&view), "ERROR c");
        let last = |view: &View| shown(view)[4].clone();
        assert!(last(&view).starts_with("3 of 3 lines with \"error\""));
        press(&mut view, "N");
        assert_eq!(middle(&view), "error b");
        press(&mut view, "N");
        assert_eq!(output(&view)[0], "Error a");
        press(&mut view, "N");
        assert_eq!(middle(&view), "ERROR c");
        assert!(last(&view).contains("This is the last"));
        press(&mut view, "n");
        assert_eq!(output(&view)[0], "Error a");
        assert!(last(&view).contains("This is the first"));
        press(&mut view, "nn");
        assert_eq!(middle(&view), "ERROR c");
        // New lines are found too, but not while paused.
        press(&mut view, " ");
        add(&mut view, "an error\n");
        press(&mut view, "n");
        assert_eq!(output(&view)[0], "Error a");
        press(&mut view, " N");
        assert_eq!(output(&view)[2], "an error");
        press(&mut view, "\x1b");
        assert!(last(&view).starts_with("q quit"));

        press(&mut view, "/ERR\r");
        assert_eq!(middle(&view), "ERROR c", "capital letters count");
        press(&mut view, "/nothing\r");
        assert!(last(&view).contains("Nothing here contains \"nothing\""));
        press(&mut view, "nN");
        assert_eq!(press(&mut view, "/q\x1b"), Action::None);
        assert_eq!(press(&mut view, "q"), Action::Quit);
    }

    #[test]
    fn matches_are_marked_where_they_are() {
        assert_eq!(find("aaaaa", "aa"), [0..2, 2..4]);
        assert_eq!(find("\u{e4}\u{c4}x", "\u{e4}"), [0..2, 2..4]);
        // The small letter takes three bytes, and the capital one two.
        assert_eq!(find("\u{130}xx", "x"), [2..3, 3..4]);
        assert!(find("ab", "abc").is_empty());

        // The match crosses the end of a row.
        let mut view = view(6, 5, "abcdefgh\n");
        press(&mut view, "/def\r");
        let rows = view.draw();
        let marked = |row: &Row| {
            let marked = row.iter().filter(|(style, _)| style.reverse);
            marked.map(|(_, text)| text.clone()).collect::<String>()
        };
        assert_eq!(
            (marked(&rows[0]), marked(&rows[1])),
            ("de".into(), "f".into())
        );
    }

    #[test]
    fn keys_ask_for_what_the_view_cannot_do() {
        let mut view = view(24, 80, "a\n");
        assert_eq!(press(&mut view, "r"), Action::Restart);
        assert_eq!(press(&mut view, "s"), Action::Save);
        let control = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
        press(&mut view, "/");
        assert_eq!(view.key(control('c')), Action::Quit);
        let stops = view.key(control('z')) == Action::Stop;
        assert_eq!(stops, cfg!(unix), "only a Unix shell can continue it");
        press(&mut view, "\x1b?");
        let text = shown(&view).join("\n");
        for (name, about) in KEYS {
            assert!(text.contains(name) && text.contains(about), "{text}");
        }
        assert_eq!(press(&mut view, "r"), Action::None, "it closes the help");
        assert_eq!(press(&mut view, "r"), Action::Restart);
    }

    #[test]
    fn the_smallest_window_shows_every_key() {
        let mut view = view(8, 40, "a\n");
        press(&mut view, "?");
        assert_eq!(shown(&view)[7], "Up Down more keys   Others close this");
        let mut text = String::new();
        for _ in KEYS {
            text += &shown(&view).join("\n");
            press(&mut view, "↓");
        }
        for (name, about) in KEYS {
            let row = format!("│ {name:<12}  {about:<22} │");
            assert!(text.contains(&row), "{row} is not in\n{text}");
        }
        let last = shown(&view);
        press(&mut view, "↓↓↑");
        assert_ne!(shown(&view), last, "it goes back at once");
        press(&mut view, " ");
        assert_status(&view, "following");
        assert_eq!(output(&view)[0], "a");
    }

    #[test]
    fn the_status_says_what_goes_on() {
        let mut view = view(6, 100, "a\nb");
        view.now = Duration::from_secs(100 * 3600 + 62);
        assert_eq!(
            shown(&view)[4].trim_end(),
            " connected │ following │ 100:01:02 │ 1 line │ /dev/board"
        );
        view.recording = Some("a.log".into());
        assert_status(&view, "saves to a.log │ /dev/board");
        view.resize(6, 70);
        assert_status(&view, "saves to a.log │ board");
        view.resize(6, 100);
        view.connection = Connection::Waiting;
        assert_status(&view, "waiting for the board");
        view.connection = Connection::Lost("it is in use".into());
        assert_status(&view, "connection lost");
        assert_eq!(shown(&view)[5], "it is in use. Trying again");
        view.say("Saved");
        assert_eq!(shown(&view)[5], "Saved");
        view.now += MESSAGE;
        assert_eq!(shown(&view)[5], "it is in use. Trying again");
    }

    #[test]
    fn it_fits_every_window() {
        let mut view = view(24, 80, &"日本 text \u{1b}[31mred\n".repeat(50));
        press(&mut view, "/red\r");
        for help in [None, Some(0), Some(KEYS.len())] {
            view.help = help;
            for rows in 0..30 {
                for columns in 0..70 {
                    view.resize(rows, columns);
                    let shown = shown(&view);
                    assert_eq!(shown.len(), rows);
                    for row in shown {
                        let used: usize = row.chars().map(width).sum();
                        assert!(used <= columns.max(1), "{rows}x{columns}: {row:?}");
                    }
                }
            }
        }
    }
}
