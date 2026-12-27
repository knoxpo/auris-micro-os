//! The only place that asks questions. A question needs a person at a terminal, and everything
//! that is asked can also be given as an option.

use std::{
    env,
    io::{self, IsTerminal},
    sync::atomic::{AtomicBool, Ordering},
};

use cliclack::{Theme, ThemeState};
use console::{Term, measure_text_width};

use crate::{
    output::{CANCELLED, Failure},
    ui,
};

static OFF: AtomicBool = AtomicBool::new(false);

/// For --no-input and --json.
pub fn turn_off() {
    OFF.store(true, Ordering::Relaxed);
}

/// Whether a question can be asked.
pub fn allowed() -> bool {
    let set = |name: &str| {
        env::var_os(name).is_some_and(|value| !["", "0", "false"].iter().any(|no| value == *no))
    };
    !OFF.load(Ordering::Relaxed)
        && !set("AURIS_NO_INPUT")
        && !set("CI")
        && !ui::is_dumb()
        && io::stdin().is_terminal()
        // Whoever sends the normal output elsewhere would not see what is asked about.
        && io::stdout().is_terminal()
        && io::stderr().is_terminal()
}

/// How many answers a window with this many rows can show.
///
/// A list is drawn again by moving up over the old one, which stops at the top of the window. A
/// longer list would be printed once more at every key.
fn visible(rows: u16) -> usize {
    usize::from(rows).saturating_sub(6).clamp(1, 12)
}

/// Says in the question itself that nothing has changed.
struct Style;
struct Original;
impl Theme for Original {}
impl Theme for Style {
    fn format_footer_with_message(&self, state: &ThemeState, message: &str) -> String {
        let footer = Original.format_footer_with_message(state, message);
        footer.replace("Operation cancelled.", CANCELLED)
    }
}

/// Ctrl-C and Esc end the command.
fn answer<T>(answer: io::Result<T>) -> Result<T, Failure> {
    answer.map_err(|e| match e.kind() {
        io::ErrorKind::Interrupted => Failure::cancelled(),
        _ => Failure::failed(format!("cannot ask a question: {e}")),
    })
}

/// One answer from a list of values, each with a name and what it means. A list that does not
/// fit scrolls, and typing filters it.
pub fn select<T: Clone + Eq>(
    question: &str,
    items: &[(T, String, String)],
    first: Option<T>,
) -> Result<T, Failure> {
    cliclack::set_theme(Style);
    let widths = items.iter().map(|(_, name, _)| measure_text_width(name));
    let width = widths.max().unwrap_or(0);
    let items: Vec<_> = items
        .iter()
        .map(|(value, name, about)| {
            let line = ui::cut(format!("{name:<width$}  {about}").trim_end());
            (value.clone(), line, "")
        })
        .collect();
    let rows = visible(Term::stderr().size().0);
    let long = items.len() > rows;
    let hint = if long { " (type to filter)" } else { "" };
    let mut list = cliclack::select(ui::cut(&format!("{question}{hint}"))).items(&items);
    if let Some(first) = first {
        list = list.initial_value(first);
    }
    if long {
        list = list.max_rows(rows).filter_mode();
    }
    answer(list.interact())
}

/// A line of text that `check` accepts.
pub fn text(
    question: &str,
    example: &str,
    check: impl Fn(&str) -> Result<(), Failure> + 'static,
) -> Result<String, Failure> {
    cliclack::set_theme(Style);
    let check = move |text: &String| check(text).map_err(|failure| failure.message().to_owned());
    let mut input = cliclack::input(ui::cut(question)).placeholder(example);
    input = input.validate(check);
    answer(input.interact())
}

#[cfg(test)]
mod tests {
    use super::visible;

    #[test]
    fn a_list_never_outgrows_the_window() {
        for (rows, items) in [(3, 1), (8, 2), (10, 4), (24, 12), (200, 12)] {
            assert_eq!(visible(rows), items);
        }
    }
}
