//! What a terminal gets beside the plain text: colours, a box, steps and a spinner. A pipe and
//! JSON get the plain text alone.

use std::{
    env,
    io::{self, IsTerminal},
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use cliclack::ProgressBar;
use console::{Term, measure_text_width, style};

use crate::output::print_error;

/// Below this many columns, there is no box.
const NARROW: usize = 60;

static PLAIN: AtomicBool = AtomicBool::new(false);

/// For JSON.
pub fn turn_off() {
    PLAIN.store(true, Ordering::Relaxed);
}

/// Whether this terminal can only add text at the end.
pub fn is_dumb() -> bool {
    env::var("TERM").is_ok_and(|term| term == "dumb")
}

/// Whether progress can be shown on the error output.
pub fn live() -> bool {
    !PLAIN.load(Ordering::Relaxed) && !is_dumb() && io::stderr().is_terminal()
}

/// Whether the normal output is a terminal, and no program reads it.
pub fn is_shown() -> bool {
    !PLAIN.load(Ordering::Relaxed) && !is_dumb() && io::stdout().is_terminal()
}

/// Cuts a line that would not fit behind the frame of a question.
pub fn cut(text: &str) -> String {
    let columns = usize::from(Term::stderr().size().1);
    console::truncate_str(text, columns.saturating_sub(6), "…").into_owned()
}

pub fn step(number: usize, of: usize, text: &str) {
    if live() {
        let step = style(format!("Step {number} of {of}")).for_stderr();
        print_error(&format!("{}  {text}", step.cyan().bold()));
    }
}

/// Says how long something took.
pub fn took(what: &str, time: Duration) {
    if live() {
        let text = format!("{what} in {}", duration(time));
        print_error(&style(text).for_stderr().dim().to_string());
    }
}

pub fn duration(time: Duration) -> String {
    match time.as_secs() {
        0 => format!("{} ms", time.as_millis()),
        seconds @ 1..60 => format!("{seconds}.{} s", time.subsec_millis() / 100),
        seconds => format!("{} min {} s", seconds / 60, seconds % 60),
    }
}

/// Shows what goes on. A terminal gets a spinner, which is gone when this is dropped.
pub struct Busy(Option<ProgressBar>);

impl Busy {
    pub fn new(text: &str) -> Self {
        if !live() {
            return Self(None);
        }
        let spinner = cliclack::spinner();
        spinner.start(cut(text));
        Self(Some(spinner))
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        if let Some(spinner) = &self.0 {
            spinner.clear();
        }
    }
}

/// Shows how much of a number of bytes is done. A terminal gets a bar, which is gone when this is
/// dropped.
pub struct Progress(Option<ProgressBar>);

impl Progress {
    pub fn new(all: u64) -> Self {
        Self(live().then(|| {
            let bar = cliclack::progress_bar(all).with_download_template();
            bar.start("Sending");
            bar
        }))
    }

    pub fn show(&self, done: u64) {
        if let Some(bar) = &self.0 {
            bar.set_position(done);
        }
    }
}

impl Drop for Progress {
    fn drop(&mut self) {
        if let Some(bar) = &self.0 {
            bar.clear();
        }
    }
}

/// The result of a command, for the normal output: in a box if there is room for one.
pub fn result(text: &str) -> String {
    let columns = usize::from(Term::stdout().size().1);
    if is_shown() {
        boxed(text, columns)
    } else {
        text.to_owned()
    }
}

fn boxed(text: &str, columns: usize) -> String {
    let widths = text.lines().map(measure_text_width);
    let width = widths.max().unwrap_or(0);
    if columns < NARROW || width + 4 > columns {
        return text.to_owned();
    }
    let line = "─".repeat(width + 2);
    let edge = |text: String| style(text).green().to_string();
    let mut out = edge(format!("╭{line}╮"));
    for (i, row) in text.lines().enumerate() {
        let space = " ".repeat(width - measure_text_width(row));
        let row = if i == 0 {
            style(row).bold()
        } else {
            style(row)
        };
        let side = edge("│".into());
        out += &format!("\n{side} {row}{space} {side}");
    }
    out + "\n" + &edge(format!("╰{line}╯"))
}

/// A command to type in a shell. Until a release puts `auris` in PATH, people call it by its path.
pub fn command(args: &[&str]) -> String {
    let mut words = vec![quoted(&program())];
    words.extend(args.iter().map(|arg| quoted(arg)));
    words.join(" ")
}

fn program() -> String {
    let called = env::args_os().next().map(PathBuf::from).unwrap_or_default();
    let by_path = called.components().count() > 1;
    match std::path::absolute(&called) {
        Ok(path) if by_path => path.display().to_string(),
        _ => "auris".into(),
    }
}

/// One word for a shell: PowerShell on Windows, and otherwise any other.
pub fn quoted(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_./:=\\".contains(c);
    if !word.is_empty()
        && word
            .chars()
            .all(|c| plain(c) && (c != '\\' || cfg!(windows)))
    {
        return word.to_owned();
    }
    format!(
        "'{}'",
        word.replace('\'', if cfg!(windows) { "''" } else { r"'\''" })
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_reads_a_quoted_word_as_one() {
        let sh = |word: &str| {
            let script = format!("printf %s {}", quoted(word));
            let output = std::process::Command::new("sh")
                .args(["-c", &script])
                .output();
            String::from_utf8(output.unwrap().stdout).unwrap()
        };
        assert_eq!(quoted("/a/b-c_1.0"), "/a/b-c_1.0");
        if cfg!(unix) {
            for word in ["", "/my files/auris", "it's", "a\\b", "$HOME;*", "é"] {
                assert_eq!(sh(word), word);
            }
        }
    }

    #[test]
    fn a_box_needs_room() {
        let text = "Built é\n  profile  micro";
        let lines = console::strip_ansi_codes(&boxed(text, 60)).into_owned();
        assert_eq!(
            lines,
            "╭──────────────────╮\n│ Built é          │\n│   profile  micro │\n╰──────────────────╯"
        );
        assert_eq!(boxed(text, 59), text);
        let long = "x".repeat(77);
        assert_eq!(boxed(&long, 80), long);
    }

    #[test]
    fn times_are_short() {
        for (ms, text) in [
            (840, "840 ms"),
            (1420, "1.4 s"),
            (59_990, "59.9 s"),
            (65_000, "1 min 5 s"),
        ] {
            assert_eq!(duration(Duration::from_millis(ms)), text);
        }
    }
}
