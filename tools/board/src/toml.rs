//! TOML with line numbers. Everything that is missing, unknown or of the wrong kind is refused,
//! so that a misspelled setting cannot go unnoticed.

use std::ops::{Range, RangeInclusive};

use toml_edit::{Document, Item, TableLike, Value};

use crate::Problem;

const SCHEMA: i64 = 1;

pub struct File {
    name: String,
    document: Document<String>,
}

impl File {
    pub fn open(
        name: &str,
        open: impl Fn(&str) -> Result<String, String>,
    ) -> Result<Self, Problem> {
        let text = open(name).map_err(|e| Problem {
            file: name.into(),
            line: None,
            code: None,
            text: format!("cannot read this file: {e}"),
        })?;
        Self::parse(name, text)
    }

    /// Also checks the version of the format.
    pub fn parse(name: &str, text: String) -> Result<Self, Problem> {
        let document = Document::parse(text.clone()).map_err(|e| Problem {
            file: name.into(),
            line: e.span().map(|span| line(&text, &span)),
            code: None,
            text: format!(
                "this is not valid TOML: {}",
                e.message().replace('\n', ", ")
            ),
        })?;
        let file = Self {
            name: name.into(),
            document,
        };
        let root = file.root();
        match root.get("schema").map(|(_, item)| item.as_integer()) {
            Some(Some(SCHEMA)) => {}
            None => {
                let text = format!("schema is missing. Add `schema = {SCHEMA}` as the first line");
                return Err(root.problem("schema", None, text));
            }
            Some(other) => {
                let text = match other {
                    Some(other) => format!(
                        "this file has schema = {other}, but this version of Auris knows only {SCHEMA}. Use the `auris` command of the release that the project uses"
                    ),
                    None => format!("schema has to be a number. Write `schema = {SCHEMA}`"),
                };
                return Err(root.problem("schema", None, text));
            }
        }
        Ok(file)
    }

    pub fn root(&self) -> Section<'_> {
        Section {
            file: self,
            name: String::new(),
            table: self.document.as_table(),
            line: None,
        }
    }
}

fn line(text: &str, span: &Range<usize>) -> usize {
    1 + text
        .bytes()
        .take(span.start)
        .filter(|b| *b == b'\n')
        .count()
}

/// One table of a file.
pub struct Section<'a> {
    file: &'a File,
    /// Such as devices.pump. Empty for the file itself.
    pub name: String,
    table: &'a dyn TableLike,
    pub line: Option<usize>,
}

impl<'a> Section<'a> {
    fn get(&self, key: &str) -> Option<(Option<usize>, &'a Item)> {
        let (key, item) = self.table.get_key_value(key)?;
        let span = key.span().or_else(|| item.span());
        Some((span.map(|s| line(self.file.document.raw(), &s)), item))
    }

    pub fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn keys(&self) -> impl Iterator<Item = &'a str> {
        self.table.iter().map(|(key, _)| key)
    }

    /// The line of this setting, or of the table if it is not there.
    pub fn line_of(&self, key: &str) -> Option<usize> {
        self.get(key).and_then(|(line, _)| line).or(self.line)
    }

    pub fn problem(&self, key: &str, code: Option<&'static str>, text: String) -> Problem {
        Problem {
            file: self.file.name.clone(),
            line: self.line_of(key),
            code,
            text,
        }
    }

    fn place(&self) -> String {
        match self.name.as_str() {
            "" => String::new(),
            name => format!(" in [{name}]"),
        }
    }

    /// Refuses settings that nothing would read.
    pub fn only(&self, known: &[&str]) -> Result<(), Problem> {
        match self.keys().find(|key| !known.contains(key)) {
            None => Ok(()),
            Some(key) => {
                let text = format!(
                    "unknown setting {key}{}. The settings there are: {}",
                    self.place(),
                    known.join(", ")
                );
                Err(self.problem(key, None, text))
            }
        }
    }

    fn wrong(&self, key: &str, wanted: &str) -> Problem {
        let what = if self.has(key) {
            "has to be"
        } else {
            "is missing. It has to be"
        };
        self.problem(key, None, format!("{key}{} {what} {wanted}", self.place()))
    }

    pub fn table(&self, key: &str) -> Result<Section<'a>, Problem> {
        let name = match self.name.as_str() {
            "" => key.to_owned(),
            parent => format!("{parent}.{key}"),
        };
        let found = self.get(key);
        match found.and_then(|(line, item)| Some((line, item.as_table_like()?))) {
            Some((line, table)) => Ok(Section {
                file: self.file,
                name,
                table,
                line,
            }),
            None => {
                let text = match found {
                    None => format!("[{name}] is missing"),
                    Some(_) => format!("{name} has to be a table"),
                };
                Err(self.problem(key, None, text))
            }
        }
    }

    /// Every table of a list, written as [[key]] or as a list of { ... }. Empty if it is not there.
    pub fn tables(&self, key: &str) -> Result<Vec<Section<'a>>, Problem> {
        let Some((_, item)) = self.get(key) else {
            return Ok(Vec::new());
        };
        let section = |table: &'a dyn TableLike, span: Option<Range<usize>>| Section {
            file: self.file,
            name: key.to_owned(),
            table,
            line: span.map(|s| line(self.file.document.raw(), &s)),
        };
        let tables = match item {
            Item::ArrayOfTables(list) => Some(list.iter().map(|t| section(t, t.span())).collect()),
            Item::Value(Value::Array(list)) => list
                .iter()
                .map(|value| Some(section(value.as_inline_table()?, value.span())))
                .collect(),
            _ => None,
        };
        tables.ok_or_else(|| self.wrong(key, "a list of tables"))
    }

    pub fn text(&self, key: &str) -> Result<&'a str, Problem> {
        let found = self.get(key).and_then(|(_, item)| item.as_str());
        found.ok_or_else(|| self.wrong(key, "text in quotes"))
    }

    pub fn flag(&self, key: &str) -> Result<bool, Problem> {
        let found = self.get(key).and_then(|(_, item)| item.as_bool());
        found.ok_or_else(|| self.wrong(key, "true or false"))
    }

    pub fn number(&self, key: &str, range: RangeInclusive<u32>) -> Result<u32, Problem> {
        let found = self.integer(key).and_then(|n| u32::try_from(n).ok());
        found.filter(|n| range.contains(n)).ok_or_else(|| {
            let wanted = format!("a number from {} to {}", range.start(), range.end());
            self.wrong(key, &wanted)
        })
    }

    /// `None` if it is not there, or no whole number.
    pub fn integer(&self, key: &str) -> Option<i64> {
        self.get(key).and_then(|(_, item)| item.as_integer())
    }

    /// `None` if it is not there, or no text.
    pub fn word(&self, key: &str) -> Option<&'a str> {
        self.get(key).and_then(|(_, item)| item.as_str())
    }

    /// A list of pin numbers.
    pub fn pins(&self, key: &str) -> Result<Vec<u8>, Problem> {
        let found = self
            .get(key)
            .and_then(|(_, item)| numbers(item.as_value()?));
        found.ok_or_else(|| self.wrong(key, "a list of pin numbers"))
    }

    /// A list of first and last pin numbers.
    pub fn pin_ranges(&self, key: &str) -> Result<Vec<[u8; 2]>, Problem> {
        let pair = |value: &Value| <[u8; 2]>::try_from(numbers(value)?).ok();
        let found = self
            .get(key)
            .and_then(|(_, item)| item.as_array()?.iter().map(pair).collect());
        found.ok_or_else(|| self.wrong(key, "a list like [[0, 31], [32, 39]]"))
    }
}

fn numbers(value: &Value) -> Option<Vec<u8>> {
    let list = value.as_array()?.iter();
    list.map(|n| u8::try_from(n.as_integer()?).ok()).collect()
}
