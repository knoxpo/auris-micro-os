//! The line that somebody types, with history and Tab. It knows no terminal.

use std::mem;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::link::Command;
use crate::full_screen::width;

/// What a key asks for that the line cannot do itself.
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    None,
    Run(String),
    /// Ctrl-C, with what was there.
    Drop(String),
    /// Shows these commands. The line may have become longer.
    Show(Vec<Command>),
    Clear,
    Stop,
    End,
}

#[derive(Default)]
pub struct Line {
    text: Vec<char>,
    /// Where the next character goes.
    cursor: usize,
    history: Vec<String>,
    /// The place in the history. At its end is the line that was typed.
    at: usize,
    typed: String,
}

impl Line {
    pub fn text(&self) -> String {
        self.text.iter().collect()
    }

    fn set(&mut self, text: &str) {
        self.text = text.chars().collect();
        self.cursor = self.text.len();
    }

    pub fn key(&mut self, key: KeyEvent, commands: &[Command]) -> Action {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            return self.control(key.code, commands);
        }
        match key.code {
            KeyCode::Enter => return self.enter(),
            KeyCode::Tab => return self.complete(commands),
            KeyCode::Char(c) if !c.is_control() && width(c) > 0 => {
                self.text.insert(self.cursor, c);
                self.cursor += 1;
            }
            KeyCode::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                self.text.remove(self.cursor);
            }
            KeyCode::Delete if self.cursor < self.text.len() => _ = self.text.remove(self.cursor),
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = self.text.len().min(self.cursor + 1),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.text.len(),
            KeyCode::Up => self.look_back(self.at.checked_sub(1)),
            KeyCode::Down => self.look_back(Some(self.at + 1)),
            _ => {}
        }
        Action::None
    }

    fn control(&mut self, code: KeyCode, commands: &[Command]) -> Action {
        match code {
            KeyCode::Char('c') => {
                let text = self.text();
                self.leave();
                return Action::Drop(text);
            }
            KeyCode::Char('d') if self.text.is_empty() => return Action::End,
            KeyCode::Char('d') if self.cursor < self.text.len() => {
                self.text.remove(self.cursor);
            }
            // Lines that are pasted can end like this.
            KeyCode::Char('j') => return self.enter(),
            KeyCode::Char('i') => return self.complete(commands),
            // Some terminals send this for Backspace.
            KeyCode::Char('h') => return self.key(KeyCode::Backspace.into(), commands),
            KeyCode::Char('l') => return Action::Clear,
            KeyCode::Char('z') if cfg!(unix) => return Action::Stop,
            KeyCode::Char('a') => self.cursor = 0,
            KeyCode::Char('e') => self.cursor = self.text.len(),
            KeyCode::Char('k') => self.text.truncate(self.cursor),
            KeyCode::Char('u') => {
                self.text.drain(..self.cursor);
                self.cursor = 0;
            }
            KeyCode::Char('w') => {
                let before = &self.text[..self.cursor];
                let word = before.iter().rposition(|c| *c != ' ').unwrap_or(0);
                let start = before[..word].iter().rposition(|c| *c == ' ');
                let start = start.map_or(0, |space| space + 1);
                self.text.drain(start..self.cursor);
                self.cursor = start;
            }
            _ => {}
        }
        Action::None
    }

    fn leave(&mut self) {
        self.set("");
        self.typed.clear();
        self.at = self.history.len();
    }

    fn enter(&mut self) -> Action {
        let text = self.text();
        if !text.trim().is_empty() && self.history.last() != Some(&text) {
            self.history.push(text.clone());
        }
        self.leave();
        Action::Run(text)
    }

    fn look_back(&mut self, to: Option<usize>) {
        let Some(to) = to.filter(|to| *to <= self.history.len()) else {
            return;
        };
        if self.at == self.history.len() {
            self.typed = self.text();
        }
        self.at = to;
        let text = match self.history.get(to) {
            Some(text) => text.clone(),
            None => mem::take(&mut self.typed),
        };
        self.set(&text);
    }

    /// Tab: completes the name of a command, with that of its app, or shows what fits.
    fn complete(&mut self, commands: &[Command]) -> Action {
        let before = self.before();
        let start = before.trim_start();
        // Behind the name, what the command takes.
        let is_there = |c: &&Command| {
            let rest = start.strip_prefix(&c.call());
            rest.is_some_and(|rest| rest.starts_with(' '))
        };
        let there: Vec<_> = commands.iter().filter(is_there).cloned().collect();
        if !there.is_empty() {
            return Action::Show(there);
        }
        let calls = commands.iter().map(|c| (c, c.call()));
        let (fits, calls): (Vec<_>, Vec<_>) =
            calls.filter(|(_, call)| call.starts_with(start)).unzip();
        match self.fill(start, &calls) {
            true => Action::None,
            false => Action::Show(fits.into_iter().cloned().collect()),
        }
    }

    /// What is in front of the cursor.
    pub fn before(&self) -> String {
        self.text[..self.cursor].iter().collect()
    }

    /// Goes on with what all of these start with. Each starts with what was typed. A single one is whole, and a
    /// space comes behind it, or nothing behind a folder. Returns false if there is something to choose.
    pub fn fill(&mut self, typed: &str, fits: &[String]) -> bool {
        let Some(first) = fits.first() else {
            return true;
        };
        let same = |fit: &String| {
            let pairs = first.chars().zip(fit.chars());
            pairs.take_while(|(a, b)| a == b).count()
        };
        let common = fits.iter().map(same).min().unwrap_or(0);
        let typed = typed.chars().count();
        let mut rest: Vec<char> = first.chars().take(common).skip(typed).collect();
        if fits.len() == 1 && !first.ends_with('/') && self.text.get(self.cursor) != Some(&' ') {
            rest.push(' ');
        }
        let count = rest.len();
        self.text.splice(self.cursor..self.cursor, rest);
        self.cursor += count;
        count > 0
    }

    /// The part around the cursor that has room in this many columns, and the column of the cursor in it.
    pub fn part(&self, columns: usize) -> (String, usize) {
        let columns = columns.max(1);
        let mut start = self.cursor;
        let mut used = 0;
        // The cursor needs a column of its own.
        while start > 0 && used + width(self.text[start - 1]) < columns {
            start -= 1;
            used += width(self.text[start]);
        }
        let (mut text, mut filled) = (String::new(), 0);
        for &c in &self.text[start..] {
            if filled + width(c) > columns {
                break;
            }
            filled += width(c);
            text.push(c);
        }
        (text, used)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commands() -> Vec<Command> {
        ["help", "restart", "threads", "thermal"]
            .map(|name| ("", name))
            .into_iter()
            .chain([
                ("lights", "level"),
                ("lights", "leave"),
                ("heater", "level"),
            ])
            .map(|(app, name)| Command {
                app: app.into(),
                name: name.into(),
                arguments: String::new(),
                help: String::new(),
            })
            .collect()
    }

    /// Types this. `<` and `>` move the cursor, and `^` stands for Ctrl.
    fn type_in(line: &mut Line, keys: &str) -> Action {
        let mut last = Action::None;
        let mut keys = keys.chars();
        while let Some(c) = keys.next() {
            let code = match c {
                '^' => {
                    let c = KeyCode::Char(keys.next().unwrap());
                    last = line.key(KeyEvent::new(c, KeyModifiers::CONTROL), &commands());
                    continue;
                }
                '<' => KeyCode::Left,
                '>' => KeyCode::Right,
                '{' => KeyCode::Home,
                '}' => KeyCode::End,
                '+' => KeyCode::Up,
                '-' => KeyCode::Down,
                '#' => KeyCode::Backspace,
                '*' => KeyCode::Delete,
                '\t' => KeyCode::Tab,
                '\r' => KeyCode::Enter,
                c => KeyCode::Char(c),
            };
            last = line.key(code.into(), &commands());
        }
        last
    }

    #[test]
    fn a_line_is_edited() {
        for (keys, text) in [
            ("abc", "abc"),
            ("abc<<X", "aXbc"),
            ("abc<#", "ac"),
            ("abc<^h", "ac"),
            ("^ha", "a"),
            ("abc{*", "bc"),
            ("abc{x}y", "xabcy"),
            ("<<#*a>>", "a"),
            ("one two^wx", "one x"),
            ("one two  ^w", "one "),
            ("one^w^w", ""),
            ("one two<<<^u", "two"),
            ("one two<<<^k", "one "),
            ("bc^aa^ed", "abcd"),
            ("ab<^d", "a"),
            ("日本<#", "本"),
        ] {
            let mut line = Line::default();
            assert_eq!(type_in(&mut line, keys), Action::None, "{keys}");
            assert_eq!(line.text(), text, "{keys}");
        }
    }

    #[test]
    fn the_history_goes_back_and_on() {
        let mut line = Line::default();
        for text in ["one", "two", "two", " "] {
            let run = type_in(&mut line, &format!("{text}\r"));
            assert_eq!(run, Action::Run(text.into()));
        }
        for (key, text) in [
            ("dr+", "two"),
            ("+", "one"),
            ("+", "one"),
            ("x-", "two"),
            ("-", "dr"),
            ("-", "dr"),
        ] {
            type_in(&mut line, key);
            assert_eq!(line.text(), text);
        }
        assert_eq!(type_in(&mut line, "^c"), Action::Drop("dr".into()));
        assert_eq!(type_in(&mut line, "^d"), Action::End);
    }

    #[test]
    fn tab_completes_or_shows() {
        let names = |action| match action {
            Action::Show(all) => all.iter().map(Command::call).collect(),
            other => panic!("{other:?}"),
        };
        let mut line = Line::default();
        let all: Vec<String> = names(type_in(&mut line, "\t"));
        assert_eq!(all.len(), 7);
        assert_eq!(all[..2], ["help", "restart"]);
        assert_eq!(all[6], "heater level");
        assert_eq!(type_in(&mut line, "t\t"), Action::None);
        assert_eq!(line.text(), "th");
        // Both go on with an e or an r.
        let both: Vec<String> = names(type_in(&mut line, "\t"));
        assert_eq!(both, ["threads", "thermal"]);
        assert_eq!(type_in(&mut line, "r\t"), Action::None);
        assert_eq!(line.text(), "threads ");
        let one: Vec<String> = names(type_in(&mut line, "\t"));
        assert_eq!(one, ["threads"]);
        assert_eq!(type_in(&mut line, "^ux\t"), Action::None);
        assert_eq!(line.text(), "x");
        // First the app, then its command.
        for (keys, text) in [
            ("^ul\t", "lights le"),
            ("v\t", "lights level "),
            ("^uhea\t", "heater level "),
        ] {
            assert_eq!(type_in(&mut line, keys), Action::None);
            assert_eq!(line.text(), text);
        }
        let one: Vec<String> = names(type_in(&mut line, "4\t"));
        assert_eq!(one, ["heater level"]);
        let two: Vec<String> = names(type_in(&mut line, "^ulights le\t"));
        assert_eq!(two, ["lights level", "lights leave"]);
    }

    #[test]
    fn a_narrow_window_shows_the_part_at_the_cursor() {
        let mut line = Line::default();
        type_in(&mut line, "0123456789");
        assert_eq!(line.part(20), ("0123456789".into(), 10));
        assert_eq!(line.part(5), ("6789".into(), 4));
        type_in(&mut line, "{");
        assert_eq!(line.part(5), ("01234".into(), 0));
        type_in(&mut line, ">>>>>>");
        assert_eq!(line.part(5), ("23456".into(), 4));
    }
}
