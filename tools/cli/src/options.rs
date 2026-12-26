//! Reads the options of `flash` and `monitor`.

use crate::{new::NextValue, output::Failure};

#[derive(Debug, Default)]
pub struct Options(Vec<(String, String)>);

impl Options {
    /// `values` are the options that need a value, `flags` those without one.
    pub fn parse(
        command: &str,
        args: &[String],
        values: &[&str],
        flags: &[&str],
    ) -> Result<Self, Failure> {
        let mut options = Self::default();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let (name, value) = match arg.split_once('=') {
                Some((name, value)) => (name, Some(value.to_owned())),
                None => (arg.as_str(), None),
            };
            let value = if values.contains(&name) {
                value
                    .or_else(|| args.next_if_value())
                    .filter(|value| !value.is_empty())
                    .ok_or_else(|| Failure::usage(format!("{name} needs a value")))?
            } else if flags.contains(&arg.as_str()) {
                String::new()
            } else {
                return Err(Failure::usage(format!(
                    "`{command}` does not take {arg}. See auris --help"
                )));
            };
            if options.has(name) {
                return Err(Failure::usage(format!("{name} is there twice")));
            }
            options.0.push((name.into(), value));
        }
        Ok(options)
    }

    pub fn has(&self, name: &str) -> bool {
        self.value(name).is_some()
    }

    pub fn value(&self, name: &str) -> Option<&str> {
        let found = self.0.iter().find(|(known, _)| known == name);
        found.map(|(_, value)| value.as_str())
    }
}
