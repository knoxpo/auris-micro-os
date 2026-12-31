//! Reads JSON, only as far as the answer of `cargo metadata` needs it. A package for it would be compiled
//! for the macros of every project.

use std::{iter::Peekable, str::Chars};

/// Deeper than anything from Cargo, and far from the end of the stack.
const DEEPEST: u32 = 100;

#[derive(Debug, PartialEq)]
pub enum Json {
    Null,
    /// A number, `true` or `false`, which nothing here needs.
    Other,
    Text(String),
    List(Vec<Json>),
    Table(Vec<(String, Json)>),
}

impl Json {
    pub fn read(text: &str) -> Option<Self> {
        let mut rest = text.chars().peekable();
        let value = value(&mut rest, 0)?;
        skip(&mut rest);
        rest.next().is_none().then_some(value)
    }

    pub fn get(&self, key: &str) -> Option<&Self> {
        let Self::Table(all) = self else { return None };
        all.iter().find(|(name, _)| name == key).map(|(_, v)| v)
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn list(&self, key: &str) -> Option<&[Self]> {
        match self.get(key)? {
            Self::List(list) => Some(list),
            _ => None,
        }
    }
}

type Rest<'a> = Peekable<Chars<'a>>;

fn skip(rest: &mut Rest) {
    while rest
        .next_if(|c| matches!(c, ' ' | '\n' | '\r' | '\t'))
        .is_some()
    {}
}

/// Takes this character, and the space before it.
fn take(rest: &mut Rest, wanted: char) -> Option<()> {
    skip(rest);
    rest.next_if_eq(&wanted).map(|_| ())
}

fn value(rest: &mut Rest, depth: u32) -> Option<Json> {
    if depth > DEEPEST {
        return None;
    }
    skip(rest);
    Some(match rest.peek()? {
        '"' => Json::Text(text(rest)?),
        '[' => Json::List(all(rest, '[', ']', |rest| value(rest, depth + 1))?),
        '{' => Json::Table(all(rest, '{', '}', |rest| {
            skip(rest);
            let key = text(rest)?;
            take(rest, ':')?;
            Some((key, value(rest, depth + 1)?))
        })?),
        _ => {
            let mut word = String::new();
            let part = |c: &char| c.is_ascii_alphanumeric() || matches!(c, '-' | '+' | '.');
            while let Some(c) = rest.next_if(part) {
                word.push(c);
            }
            match word.as_str() {
                "null" => Json::Null,
                "true" | "false" => Json::Other,
                _ => word.parse::<f64>().ok().map(|_| Json::Other)?,
            }
        }
    })
}

fn all<T>(
    rest: &mut Rest,
    start: char,
    end: char,
    mut one: impl FnMut(&mut Rest) -> Option<T>,
) -> Option<Vec<T>> {
    take(rest, start)?;
    let mut found = Vec::new();
    if take(rest, end).is_some() {
        return Some(found);
    }
    loop {
        found.push(one(rest)?);
        if take(rest, end).is_some() {
            return Some(found);
        }
        take(rest, ',')?;
    }
}

fn text(rest: &mut Rest) -> Option<String> {
    rest.next_if_eq(&'"')?;
    let mut text = String::new();
    loop {
        match rest.next()? {
            '"' => return Some(text),
            '\\' => text.push(match rest.next()? {
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                'b' => '\u{8}',
                'f' => '\u{c}',
                'u' => {
                    let first = unit(rest)?;
                    // Two of them make one character outside the first 65536.
                    if (0xd800..0xdc00).contains(&first) {
                        rest.next_if_eq(&'\\')?;
                        rest.next_if_eq(&'u')?;
                        let second = unit(rest)?;
                        char::decode_utf16([first, second]).next()?.ok()?
                    } else {
                        char::from_u32(first.into())?
                    }
                }
                other @ ('"' | '\\' | '/') => other,
                _ => return None,
            }),
            c => text.push(c),
        }
    }
}

fn unit(rest: &mut Rest) -> Option<u16> {
    let mut number = 0;
    for _ in 0..4 {
        number = number << 4 | rest.next()?.to_digit(16)? as u16;
    }
    Some(number)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_what_cargo_writes() {
        let text = r#" {"a": [1, -2.5e+3, true, null, []], "b" : {"c": "C:\\x \"\u00e4\ud83d\ude00/\/"}, "d": {}} "#;
        let json = Json::read(text).unwrap();
        assert_eq!(json.list("a").unwrap().len(), 5);
        assert_eq!(json.list("a").unwrap()[3], Json::Null);
        let c = json.get("b").unwrap().text("c");
        assert_eq!(c, Some("C:\\x \"\u{e4}\u{1f600}//"));
        assert_eq!(json.get("d"), Some(&Json::Table(Vec::new())));
        assert_eq!(json.get("e"), None);
        assert_eq!(json.text("a"), None);
    }

    #[test]
    fn broken_text_is_refused_and_not_guessed() {
        for text in [
            "",
            "{",
            "[1,]",
            "{\"a\"}",
            "{\"a\":}",
            "\"",
            "\"\\x\"",
            "\"\\u12\"",
            "\"\\ud83d\"",
            "nul",
            "1 2",
            "[1 2]",
            "{a: 1}",
            "{\"a\": 1,}",
        ] {
            assert_eq!(Json::read(text), None, "{text}");
        }
        let deep = |n| "[".repeat(n) + &"]".repeat(n);
        assert!(Json::read(&deep(50)).is_some());
        assert_eq!(Json::read(&deep(100_000)), None);
    }
}
