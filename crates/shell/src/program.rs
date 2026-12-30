//! The commands that a program brings, by app.
//!
//! `#[auris::command]` and the macros of `auris::shell` write what is hidden here.

use core::{
    any::Any,
    fmt::{self, Write},
};

use crate::{
    commands::{ALL, HELP},
    message::MAX_MESSAGE,
    out::Out,
};

/// The longest name of an app.
pub const MAX_APP: usize = 16;
/// The name, the arguments and the help of a command have at most this many characters together. So a
/// message with all of them fits into one frame.
pub const MAX_COMMAND: usize = MAX_MESSAGE - 3 - MAX_APP;

/// What a command returns. The text of an error goes to whoever has sent the command.
pub type Result = core::result::Result<(), Error>;

/// Why a command did not work. `Err("0 to 100".into())` makes one, and `?` does after `writeln!`.
///
/// `auris shell` shows the first 112 characters, and only ASCII.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error(pub(crate) &'static str);

impl From<&'static str> for Error {
    fn from(text: &'static str) -> Self {
        Self(text)
    }
}

impl From<fmt::Error> for Error {
    fn from(_: fmt::Error) -> Self {
        Self("the command could not write its output")
    }
}

type Run = fn(&dyn Any, Arguments) -> Option<Result>;

/// One command. `#[auris::command]` makes it.
pub struct Command {
    pub(crate) name: &'static str,
    /// As the help shows them.
    pub(crate) arguments: &'static str,
    pub(crate) help: &'static str,
    /// Returns nothing if it does not take these arguments. It knows the type of what it gets first.
    pub(crate) run: Run,
}

impl Command {
    #[doc(hidden)]
    pub const fn new(
        name: &'static str,
        arguments: &'static str,
        help: &'static str,
        run: Run,
    ) -> Self {
        assert!(name.len() + arguments.len() + help.len() <= MAX_COMMAND);
        Self {
            name,
            arguments,
            help,
            run,
        }
    }
}

/// The commands of one app.
pub struct App {
    /// Empty if the whole program is one app.
    pub(crate) name: &'static str,
    pub(crate) commands: &'static [Command],
}

impl App {
    #[doc(hidden)]
    pub const fn new(name: &'static str, commands: &'static [Command]) -> Self {
        let bytes = name.as_bytes();
        let mut good = !bytes.is_empty() && bytes.len() <= MAX_APP;
        let mut at = 0;
        while at < bytes.len() {
            good &= matches!(bytes[at], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_');
            at += 1;
        }
        assert!(
            good,
            "the name of an app has 1 to 16 characters: letters, digits, - and _"
        );
        let mut at = 0;
        while at < commands.len() {
            assert!(
                !same(commands[at].name, HELP),
                "an app cannot have a command `help`, because `help` lists its commands"
            );
            at += 1;
        }
        Self::unnamed(name, commands)
    }

    const fn unnamed(name: &'static str, commands: &'static [Command]) -> Self {
        let mut at = 0;
        while at < commands.len() {
            let mut other = 0;
            while other < at {
                assert!(
                    !same(commands[at].name, commands[other].name),
                    "two commands have the same name"
                );
                other += 1;
            }
            at += 1;
        }
        Self { name, commands }
    }

    /// For a program that is a single app. Its commands stand beside the built-in ones.
    #[doc(hidden)]
    pub const fn whole_program(commands: &'static [Command]) -> Self {
        let mut at = 0;
        while at < commands.len() {
            assert!(
                !is_built_in(commands[at].name),
                "a command has the name of a built-in one. `help` lists those, and a release can have `time` too"
            );
            at += 1;
        }
        Self::unnamed("", commands)
    }

    #[doc(hidden)]
    pub const fn name(&self) -> &'static str {
        self.name
    }
}

/// All commands that a program brings. `shell::commands!` and `shell::apps!` make it.
pub struct Commands {
    pub(crate) apps: &'static [&'static App],
}

impl Commands {
    #[doc(hidden)]
    pub const fn new(apps: &'static [&'static App]) -> Self {
        let mut count = ALL.len();
        let mut at = 0;
        while at < apps.len() {
            let name = apps[at].name;
            assert!(
                !is_built_in(name),
                "an app has the name of a built-in command. `help` lists those, and a release can have `time` too"
            );
            let mut other = 0;
            while other < at {
                assert!(!same(name, apps[other].name), "two apps have the same name");
                other += 1;
            }
            count += apps[at].commands.len();
            at += 1;
        }
        // Their number goes over the cable in one byte.
        assert!(
            count <= 255,
            "a program has at most 255 commands, with the built-in ones"
        );
        Self { apps }
    }

    /// How many there are in all apps.
    pub(crate) fn count(&self) -> usize {
        self.apps.iter().map(|app| app.commands.len()).sum()
    }

    /// The command with this number, and the name of its app.
    pub(crate) fn get(&self, mut number: usize) -> Option<(&'static str, &'static Command)> {
        for app in self.apps {
            if let Some(command) = app.commands.get(number) {
                return Some((app.name, command));
            }
            number -= app.commands.len();
        }
        None
    }

    /// The app that somebody means with this name.
    pub(crate) fn app(&self, name: &[u8]) -> Option<&'static App> {
        let app = self.apps.iter().find(|app| app.name.as_bytes() == name)?;
        Some(app)
    }

    /// The command whose name starts with this word. If that is an app, it takes the next word too.
    pub(crate) fn find(&self, first: &[u8], rest: &mut &[u8]) -> Option<&'static Command> {
        let (app, name) = match self.app(first).filter(|app| !app.name.is_empty()) {
            Some(app) => (app, word(rest)?),
            None => (self.app(b"")?, first),
        };
        app.commands.iter().find(|c| c.name.as_bytes() == name)
    }
}

const fn is_built_in(name: &str) -> bool {
    let mut at = 0;
    while at < ALL.len() {
        if same(ALL[at].name, name) {
            return true;
        }
        at += 1;
    }
    false
}

/// `==` is not possible yet while the compiler works something out.
const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut at = 0;
    while at < a.len() {
        if a[at] != b[at] {
            return false;
        }
        at += 1;
    }
    true
}

/// Takes the next word out of the line. Between quotes, a space belongs to the word, and so do the quotes.
pub fn word<'l>(rest: &mut &'l [u8]) -> Option<&'l [u8]> {
    let start = rest.iter().position(|&byte| byte != b' ')?;
    let line = &rest[start..];
    let mut quoted = false;
    let end = line.iter().position(|&byte| {
        quoted ^= byte == b'"';
        byte == b' ' && !quoted
    });
    let (word, more) = line.split_at(end.unwrap_or(line.len()));
    *rest = more;
    Some(word)
}

/// What stands behind the name of a command. The code of `#[auris::command]` takes it apart, before the
/// command runs.
#[doc(hidden)]
pub struct Arguments<'l, 'o, 's> {
    rest: &'l [u8],
    out: &'o mut Out<'s>,
}

impl<'l, 'o, 's> Arguments<'l, 'o, 's> {
    pub(crate) fn new(rest: &'l [u8], out: &'o mut Out<'s>) -> Self {
        Self { rest, out }
    }

    /// Nothing if there is none, or not one of this type.
    pub fn take<T: Argument<'l>>(&mut self) -> Option<T> {
        T::read(word(&mut self.rest)?)
    }

    /// Nothing if there is one more. Otherwise the command runs now, and prints there.
    pub fn end(mut self) -> Option<&'o mut Out<'s>> {
        if word(&mut self.rest).is_some() {
            return None;
        }
        self.out.start();
        Some(self.out)
    }
}

/// What a command can take.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "a command cannot take `{Self}`",
    label = "not possible here",
    note = "it can take whole numbers such as `u8` and `i32`, `bool` and `&str`"
)]
pub trait Argument<'l>: Sized {
    fn read(word: &'l [u8]) -> Option<Self>;
}

/// Digits and nothing else, also no plus sign.
fn digits(word: &[u8]) -> Option<u64> {
    if word.is_empty() {
        return None;
    }
    word.iter().try_fold(0u64, |number, &byte| {
        let digit = byte.wrapping_sub(b'0');
        (digit < 10).then_some(())?;
        number.checked_mul(10)?.checked_add(digit.into())
    })
}

fn signed(word: &[u8]) -> Option<i64> {
    match word.strip_prefix(b"-") {
        Some(word) => 0i64.checked_sub_unsigned(digits(word)?),
        None => digits(word)?.try_into().ok(),
    }
}

macro_rules! numbers {
    ($read:ident: $($number:ty)*) => {$(
        impl Argument<'_> for $number {
            fn read(word: &[u8]) -> Option<Self> {
                $read(word)?.try_into().ok()
            }
        }
    )*};
}
numbers!(digits: u8 u16 u32 u64 usize);
numbers!(signed: i8 i16 i32 i64 isize);

impl Argument<'_> for bool {
    fn read(word: &[u8]) -> Option<Self> {
        match word {
            b"true" => Some(true),
            b"false" => Some(false),
            _ => None,
        }
    }
}

impl<'l> Argument<'l> for &'l str {
    fn read(word: &'l [u8]) -> Option<Self> {
        let inside = match word {
            [b'"', inside @ .., b'"'] => inside,
            _ => word,
        };
        str::from_utf8(inside)
            .ok()
            .filter(|_| !inside.contains(&b'"'))
    }
}

/// Text with the name of an app in front of each line, such as `lights: `. So `auris shell --app` can tell
/// whose it is.
#[doc(hidden)]
pub struct Named<'a>(pub &'a str, pub fmt::Arguments<'a>);

impl fmt::Display for Named<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        struct Lines<'a, 'b, 'c> {
            to: &'a mut fmt::Formatter<'b>,
            name: &'c str,
        }
        impl Write for Lines<'_, '_, '_> {
            fn write_str(&mut self, text: &str) -> fmt::Result {
                for (number, line) in text.split('\n').enumerate() {
                    if number > 0 {
                        write!(self.to, "\n{}: ", self.name)?;
                    }
                    self.to.write_str(line)?;
                }
                Ok(())
            }
        }
        write!(f, "{}: ", self.0)?;
        Lines {
            to: f,
            name: self.0,
        }
        .write_fmt(self.1)
    }
}
