//! Failures with their exit code, and JSON.

use std::{
    io::{self, Write},
    process::ExitCode,
};

/// A check or a build failed, or something in this computer went wrong, such as a full disk.
const FAILED: u8 = 1;
const WRONG_USAGE: u8 = 2;
/// The board was not found or does not answer.
const NO_DEVICE: u8 = 3;
/// The program does not fit into the flash or memory it may use.
const OVER_BUDGET: u8 = 4;
/// What a shell reports when Ctrl-C ends a program.
const INTERRUPTED: u8 = 130;
pub const CANCELLED: &str = "Cancelled. Nothing was changed";

#[derive(Clone, Debug)]
pub struct Failure {
    code: u8,
    message: String,
    /// Whether the person has read it already.
    is_said: bool,
    /// Shown before the message, but not in JSON.
    list: Option<String>,
    /// More fields for JSON.
    fields: Vec<(&'static str, String)>,
}

impl Failure {
    pub fn usage(message: impl Into<String>) -> Self {
        Self {
            code: WRONG_USAGE,
            message: message.into(),
            is_said: false,
            list: None,
            fields: Vec::new(),
        }
    }

    pub fn failed(message: impl Into<String>) -> Self {
        Self {
            code: FAILED,
            ..Self::usage(message)
        }
    }

    pub fn device(message: impl Into<String>) -> Self {
        Self {
            code: NO_DEVICE,
            ..Self::usage(message)
        }
    }

    pub fn budget(message: impl Into<String>) -> Self {
        Self {
            code: OVER_BUDGET,
            ..Self::usage(message)
        }
    }

    /// A person ended a question. The question has already said so.
    pub fn cancelled() -> Self {
        Self {
            is_said: true,
            ..Self::interrupted(CANCELLED)
        }
    }

    /// Ctrl-C ended the command before it did anything.
    pub fn interrupted(message: impl Into<String>) -> Self {
        Self {
            code: INTERRUPTED,
            ..Self::usage(message)
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn with_list(self, list: String) -> Self {
        Self {
            list: Some(list),
            ..self
        }
    }

    /// Says what to do next.
    pub fn with_hint(self, hint: &str) -> Self {
        Self {
            message: format!("{}. {hint}", self.message),
            ..self
        }
    }

    pub fn with_field(mut self, name: &'static str, value: String) -> Self {
        self.fields.push((name, value));
        self
    }

    pub fn with_fields(self, fields: Vec<(&'static str, String)>) -> Self {
        Self { fields, ..self }
    }

    /// Whether the board is the problem.
    pub fn is_device(&self) -> bool {
        self.code == NO_DEVICE
    }

    /// JSON goes to the normal output, text to the error output.
    pub fn report(self, json: bool) -> ExitCode {
        if json {
            let mut fields = vec![
                ("ok", "false".into()),
                ("exit_code", self.code.to_string()),
                ("error", string(&self.message)),
            ];
            fields.extend(self.fields);
            print(&object(&fields));
        } else if !self.is_said {
            if let Some(list) = self.list {
                print_error(&list);
            }
            let error = console::style("error:").for_stderr().red().bold();
            print_error(&format!("{error} {}", self.message));
        }
        ExitCode::from(self.code)
    }
}

/// Prints a line. If nobody reads it any more, as in `auris new ... | true`, the command has
/// still done its work, so that is not an error. `println!` would panic.
pub fn print(text: &str) {
    let _ = writeln!(io::stdout(), "{text}");
}

/// For messages and progress.
pub fn print_error(text: &str) {
    let _ = writeln!(io::stderr(), "{text}");
}

/// A JSON object. The values are JSON already.
pub fn object(fields: &[(&str, String)]) -> String {
    let fields: Vec<_> = fields
        .iter()
        .map(|(key, value)| format!("{}:{value}", string(key)))
        .collect();
    format!("{{{}}}", fields.join(","))
}

/// A JSON array. The values are JSON already.
pub fn array(values: impl IntoIterator<Item = String>) -> String {
    let values: Vec<_> = values.into_iter().collect();
    format!("[{}]", values.join(","))
}

/// Text in quotes, for JSON and also for TOML, which has the same escapes.
pub fn string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c.is_control() => out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_escaped() {
        assert_eq!(string("a \"b\" \\ é\n"), r#""a \"b\" \\ é\u000a""#);
    }
}
