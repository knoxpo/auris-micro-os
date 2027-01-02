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
        let file = Self::open_any(name, open)?;
        file.root().schema()?;
        Ok(file)
    }

    /// A file whose format is not only ours, such as Cargo.toml.
    pub fn open_any(
        name: &str,
        open: impl Fn(&str) -> Result<String, String>,
    ) -> Result<Self, Problem> {
        let text = open(name).map_err(|e| Problem {
            file: name.into(),
            line: None,
            code: None,
            text: format!("cannot read this file: {e}"),
        })?;
        Self::parse_any(name, text)
    }

    /// Also checks the version of the format.
    pub fn parse(name: &str, text: String) -> Result<Self, Problem> {
        let file = Self::parse_any(name, text)?;
        file.root().schema()?;
        Ok(file)
    }

    /// As [`open_any`](Self::open_any), with the text.
    pub fn parse_any(name: &str, text: String) -> Result<Self, Problem> {
        let document = Document::parse(text.clone()).map_err(|e| Problem {
            file: name.into(),
            line: e.span().map(|span| line(&text, &span)),
            code: None,
            text: format!(
                "this is not valid TOML: {}",
                e.message().replace('\n', ", ")
            ),
        })?;
        Ok(Self {
            name: name.into(),
            document,
        })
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

    /// Checks the version of the format.
    pub fn schema(&self) -> Result<(), Problem> {
        let place = self.place();
        let text = match self.get("schema").map(|(_, item)| item.as_integer()) {
            Some(Some(SCHEMA)) => return Ok(()),
            None => {
                format!("schema{place} is missing. Add `schema = {SCHEMA}` as the first line")
            }
            Some(Some(other)) => {
                let fix = match self.name.as_str() {
                    "" => "Use the `auris` command of the release that the project uses",
                    _ => "Use a version of the package that was made for this one",
                };
                format!(
                    "this file has schema = {other}{place}, but this version of Auris knows only {SCHEMA}. {fix}"
                )
            }
            Some(None) => {
                format!("schema{place} has to be a number. Write `schema = {SCHEMA}`")
            }
        };
        Err(self.problem("schema", None, text))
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

    /// A list with at least one text.
    pub fn texts(&self, key: &str) -> Result<Vec<&'a str>, Problem> {
        let found = self
            .get(key)
            .and_then(|(_, item)| item.as_array()?.iter().map(Value::as_str).collect());
        found
            .filter(|list: &Vec<_>| !list.is_empty())
            .ok_or_else(|| self.wrong(key, "a list of texts, such as [\"a\", \"b\"]"))
    }

    /// A list with at least one number, and each only once.
    pub fn numbers(&self, key: &str, range: RangeInclusive<u32>) -> Result<Vec<u32>, Problem> {
        let one = |value: &Value| {
            let number = u32::try_from(value.as_integer()?).ok()?;
            range.contains(&number).then_some(number)
        };
        let found = self
            .get(key)
            .and_then(|(_, item)| item.as_array()?.iter().map(one).collect());
        let twice = |list: &Vec<u32>| (1..list.len()).any(|i| list[..i].contains(&list[i]));
        found
            .filter(|list: &Vec<_>| !list.is_empty() && !twice(list))
            .ok_or_else(|| {
                let (first, last) = range.clone().into_inner();
                self.wrong(
                    key,
                    &format!("a list of different numbers from {first} to {last}"),
                )
            })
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
