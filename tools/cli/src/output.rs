//! Failures with their exit code, and JSON.

use std::process::ExitCode;

/// Something in this computer went wrong, such as a full disk.
const FAILED: u8 = 1;
const WRONG_USAGE: u8 = 2;

#[derive(Debug)]
pub struct Failure {
    code: u8,
    message: String,
    /// The list to pick from, as text and as a JSON value.
    profiles: Option<(String, String)>,
}

impl Failure {
    pub fn usage(message: impl Into<String>) -> Self {
        Self {
            code: WRONG_USAGE,
            message: message.into(),
            profiles: None,
        }
    }

    pub fn failed(message: impl Into<String>) -> Self {
        Self {
            code: FAILED,
            ..Self::usage(message)
        }
    }

    pub fn with_profiles(self, text: String, json: String) -> Self {
        Self {
            profiles: Some((text, json)),
            ..self
        }
    }

    /// JSON goes to the normal output, text to the error output.
    pub fn report(self, json: bool) -> ExitCode {
        if json {
            let mut fields = vec![
                ("ok", "false".into()),
                ("exit_code", self.code.to_string()),
                ("error", string(&self.message)),
            ];
            if let Some((_, list)) = self.profiles {
                fields.push(("profiles", list));
            }
            println!("{}", object(&fields));
        } else {
            if let Some((list, _)) = self.profiles {
                eprintln!("{list}");
            }
            eprintln!("error: {}", self.message);
        }
        ExitCode::from(self.code)
    }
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
