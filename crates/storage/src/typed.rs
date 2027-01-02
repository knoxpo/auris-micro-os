//! Settings with a name and a type: whole numbers, yes or no, and short texts.
//!
//! They belong to one owner, [`OWNER`]. In flash, each has a mark for its type in front. A value that another
//! version of the program stored with another type does not count. But the name itself is not stored, only a number made from
//! it. So if an earlier version had a setting of the same type whose name has the same number, its value would count for
//! the new one. For two names, the chance is 1 in 65,535, and [`check`] sees only those of one version.

use core::fmt::{self, Write};

use auris_boot::Flash;

use crate::{Error, Key, Kind, MAX_KEYS, MAX_VALUE, Owner, SYSTEM_OWNERS, Storage};

/// The owner of these settings. A program that also has a [`Key`] of its own gives it another number.
pub const OWNER: Owner = Owner::new(SYSTEM_OWNERS - 1, 1);

/// What a setting can be.
pub trait Value: Copy + PartialEq + Sync + 'static {
    /// Says in flash which type this is. Never changes, because devices keep it.
    #[doc(hidden)]
    const MARK: u8;
    /// The most bytes in flash, without the mark.
    #[doc(hidden)]
    const LONGEST: usize;
    /// Puts it at the start of `to`, and returns its length.
    #[doc(hidden)]
    fn write(&self, to: &mut [u8]) -> usize;
    #[doc(hidden)]
    fn read(bytes: &[u8]) -> Option<Self>;
    /// Reads what somebody has typed.
    #[doc(hidden)]
    fn parse(text: &str) -> Option<Self>;
    #[doc(hidden)]
    fn show(&self, out: &mut dyn Write) -> fmt::Result;
    /// Says what [`parse`](Self::parse) takes.
    #[doc(hidden)]
    fn show_kind(out: &mut dyn Write) -> fmt::Result;
}

macro_rules! numbers {
    ($($number:ident $mark:literal),*) => {$(
        impl Value for $number {
            const MARK: u8 = $mark;
            const LONGEST: usize = size_of::<Self>();
            fn write(&self, to: &mut [u8]) -> usize {
                to[..Self::LONGEST].copy_from_slice(&self.to_le_bytes());
                Self::LONGEST
            }
            fn read(bytes: &[u8]) -> Option<Self> {
                bytes.try_into().ok().map(Self::from_le_bytes)
            }
            fn parse(text: &str) -> Option<Self> {
                // The commands of a program take no plus sign either.
                if text.starts_with('+') {
                    return None;
                }
                text.parse().ok()
            }
            fn show(&self, out: &mut dyn Write) -> fmt::Result {
                write!(out, "{self}")
            }
            fn show_kind(out: &mut dyn Write) -> fmt::Result {
                write!(out, "{} to {}", Self::MIN, Self::MAX)
            }
        }
    )*};
}
numbers!(u8 1, u16 2, u32 3, i8 4, i16 5, i32 6);

impl Value for bool {
    const MARK: u8 = 7;
    const LONGEST: usize = 1;
    fn write(&self, to: &mut [u8]) -> usize {
        to[0] = (*self).into();
        1
    }
    fn read(bytes: &[u8]) -> Option<Self> {
        match bytes {
            [0] => Some(false),
            [1] => Some(true),
            _ => None,
        }
    }
    fn parse(text: &str) -> Option<Self> {
        text.parse().ok()
    }
    fn show(&self, out: &mut dyn Write) -> fmt::Result {
        write!(out, "{self}")
    }
    fn show_kind(out: &mut dyn Write) -> fmt::Result {
        out.write_str("true or false")
    }
}

/// A text of at most `N` bytes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Text<const N: usize> {
    /// Those behind `length` are 0.
    bytes: [u8; N],
    length: usize,
}

impl<const N: usize> Text<N> {
    /// # Panics
    /// If the text has more than `N` bytes. In a constant, that stops the build.
    pub const fn new(text: &str) -> Self {
        match Self::fit(text) {
            Some(text) => text,
            None => panic!("the text is longer than its type allows"),
        }
    }

    /// Nothing if the text has more than `N` bytes.
    pub const fn fit(text: &str) -> Option<Self> {
        let (from, mut bytes, mut at) = (text.as_bytes(), [0; N], 0);
        if from.len() > N {
            return None;
        }
        while at < from.len() {
            bytes[at] = from[at];
            at += 1;
        }
        Some(Self { bytes, length: at })
    }

    /// The text itself.
    pub fn as_str(&self) -> &str {
        // It was made from a text.
        str::from_utf8(&self.bytes[..self.length]).unwrap_or_default()
    }
}

impl<const N: usize> fmt::Debug for Text<N> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.as_str().fmt(f)
    }
}

impl<const N: usize> Value for Text<N> {
    const MARK: u8 = 8;
    const LONGEST: usize = N;
    fn write(&self, to: &mut [u8]) -> usize {
        to[..self.length].copy_from_slice(&self.bytes[..self.length]);
        self.length
    }
    fn read(bytes: &[u8]) -> Option<Self> {
        Self::fit(str::from_utf8(bytes).ok()?)
    }
    fn parse(text: &str) -> Option<Self> {
        Self::fit(text)
    }
    fn show(&self, out: &mut dyn Write) -> fmt::Result {
        write!(out, "\"{}\"", self.as_str())
    }
    fn show_kind(out: &mut dyn Write) -> fmt::Result {
        write!(out, "a text of up to {N} bytes")
    }
}

/// One setting, with the value that it has until somebody stores another one.
pub struct Setting<T> {
    name: &'static str,
    key: Key,
    default: T,
}

impl<T: Value> Setting<T> {
    /// The name decides where the value is. With another name, a device starts from `default` again.
    ///
    /// # Panics
    /// If the name has something else than ASCII letters, digits and `_`, or if the value can be too long. In a
    /// constant, that stops the build.
    pub const fn new(name: &'static str, default: T) -> Self {
        Self {
            name,
            key: Key::setting(OWNER, number(name), 1 + T::LONGEST),
            default,
        }
    }

    pub const fn default(&self) -> T {
        self.default
    }

    /// What these bytes from flash say, or the default.
    pub fn or_default(&self, stored: Option<&[u8]>) -> T {
        stored.and_then(read).unwrap_or(self.default)
    }

    /// What belongs in flash. Returns the length.
    pub fn to_bytes(&self, value: T, to: &mut [u8; MAX_VALUE]) -> usize {
        write(value, to)
    }

    pub fn get<F: Flash>(&self, storage: &Storage, flash: &mut F) -> Result<T, Error<F::Error>> {
        let stored = storage
            .get(flash, &self.key, &mut [0; MAX_VALUE])?
            .and_then(read);
        Ok(stored.unwrap_or(self.default))
    }

    pub fn set<F: Flash>(
        &self,
        storage: &mut Storage,
        flash: &mut F,
        value: T,
    ) -> Result<(), Error<F::Error>> {
        let mut bytes = [0; MAX_VALUE];
        let length = write(value, &mut bytes);
        store(storage, flash, &self.key, &bytes[..length])
    }

    /// Back to the default.
    pub fn unset<F: Flash>(
        &self,
        storage: &mut Storage,
        flash: &mut F,
    ) -> Result<(), Error<F::Error>> {
        remove(storage, flash, &self.key)
    }
}

/// As [`Storage::set`], but it also works if the version of [`OWNER`] was damaged. Then no setting can be read any
/// more, so all of them go, and start from their defaults.
pub fn store<F: Flash>(
    storage: &mut Storage,
    flash: &mut F,
    key: &Key,
    value: &[u8],
) -> Result<(), Error<F::Error>> {
    match storage.set(flash, key, value) {
        Err(Error::Damaged) => {
            storage.clear_owner(flash, Kind::Setting, OWNER.id)?;
            storage.set(flash, key, value)
        }
        done => done,
    }
}

/// As [`Storage::remove`], with the same repair as [`store`].
pub fn remove<F: Flash>(
    storage: &mut Storage,
    flash: &mut F,
    key: &Key,
) -> Result<(), Error<F::Error>> {
    match storage.remove(flash, key) {
        Err(Error::Damaged) => storage.clear_owner(flash, Kind::Setting, OWNER.id),
        done => done,
    }
}

fn read<T: Value>(stored: &[u8]) -> Option<T> {
    match stored {
        [mark, bytes @ ..] if *mark == T::MARK => T::read(bytes),
        _ => None,
    }
}

fn write<T: Value>(value: T, to: &mut [u8; MAX_VALUE]) -> usize {
    to[0] = T::MARK;
    1 + value.write(&mut to[1..])
}

/// A setting of any type, for the shell. It only handles text and bytes, and whoever uses it stores them.
pub trait AnySetting: Sync {
    fn name(&self) -> &'static str;
    fn key(&self) -> &Key;
    /// Turns what somebody has typed into what belongs in flash, and returns its length. Nothing if this setting
    /// cannot be that.
    fn parse(&self, text: &str, to: &mut [u8; MAX_VALUE]) -> Option<usize>;
    /// Shows what was found in flash, or the default.
    fn show(&self, stored: Option<&[u8]>, out: &mut dyn Write) -> fmt::Result;
    /// Says what it can be.
    fn show_kind(&self, out: &mut dyn Write) -> fmt::Result;
}

impl<T: Value> AnySetting for Setting<T> {
    fn name(&self) -> &'static str {
        self.name
    }
    fn key(&self) -> &Key {
        &self.key
    }
    fn parse(&self, text: &str, to: &mut [u8; MAX_VALUE]) -> Option<usize> {
        Some(write(T::parse(text)?, to))
    }
    fn show(&self, stored: Option<&[u8]>, out: &mut dyn Write) -> fmt::Result {
        match stored.and_then(read::<T>) {
            Some(value) => value.show(out),
            None => {
                self.default.show(out)?;
                out.write_str(" (default)")
            }
        }
    }
    fn show_kind(&self, out: &mut dyn Write) -> fmt::Result {
        T::show_kind(out)
    }
}

/// The number of a setting in flash. It comes from the name, so nobody has to give out numbers.
const fn number(name: &str) -> u16 {
    let bytes = name.as_bytes();
    assert!(!bytes.is_empty(), "a setting needs a name");
    // FNV-1a
    let (mut hash, mut at) = (0x811C_9DC5u32, 0);
    while at < bytes.len() {
        assert!(
            bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_',
            "the name of a setting has only ASCII letters, digits and _"
        );
        hash = (hash ^ bytes[at] as u32).wrapping_mul(0x0100_0193);
        at += 1;
    }
    // The highest number is that of the version.
    (hash % 0xFFFF) as u16
}

/// Stops the build if two settings would share a place, or if there are more than the store has keys for. It does not
/// know how long the values get, or what earlier versions have left.
#[doc(hidden)]
pub const fn check(names: &[&str]) {
    assert!(names.len() < MAX_KEYS, "a program has at most 63 settings");
    let mut at = 0;
    while at < names.len() {
        let mut other = 0;
        while other < at {
            assert!(
                number(names[at]) != number(names[other]),
                "two settings have the same name, or names with the same number. Another name for one helps"
            );
            other += 1;
        }
        at += 1;
    }
}
