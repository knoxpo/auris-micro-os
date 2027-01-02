//! Values that stay in flash, each with a name, a type and a default. With the feature `settings`.
//!
//! [`settings!`](crate::settings!) makes them, once in a program, in a module of their own:
//!
//! ```
//! # fn main() {}
//! mod settings {
//!     use auris::settings::Text;
//!
//!     auris::settings! {
//!         /// In percent.
//!         brightness: u8 = 40,
//!         night: bool = false,
//!         name: Text<16> = Text::new("Lamp"),
//!     }
//! }
//! ```
//!
//! Any thread reads and changes them:
//!
//! ```ignore
//! use settings::SETTINGS;
//!
//! let percent = SETTINGS.brightness.get(&cx)?;
//! SETTINGS.brightness.set(&cx, 60)?;
//! SETTINGS.brightness.unset(&cx)?; // back to 40
//! ```
//!
//! They can be `u8`, `u16`, `u32`, `i8`, `i16`, `i32`, `bool` and [`Text`]. After a power cut, a setting has its old or
//! its new value. Each change writes to flash, which wears out, so a value that changes every second does not
//! belong here.
//!
//! The name decides where a value is. A setting with a new name or another type starts from its default, and the
//! version of the program before still finds the old value, until this one stores another.
//!
//! With the feature `shell`, the module also has four commands. They are there only if the program names them:
//!
//! ```ignore
//! shell::commands![settings::settings, settings::get, settings::set, settings::unset]
//! ```
//!
//! They reach the settings of this list and nothing else: no pairing key, and nothing that the system stores. A
//! running program sees a new value when it reads the setting again.
//!
//! **Nothing is encrypted**, and whoever may use the shell can read every setting. So no password belongs here.
//!
//! This owns the settings in flash. A program that uses it must not open the same place with `auris-storage`
//! itself, because each would miss what the other writes.

#[cfg(all(feature = "esp32", target_arch = "xtensa"))]
pub use auris_start_esp32::settings::Error;
pub use auris_storage::typed::{Text, Value};

use auris_storage::typed;

/// One of the settings that [`settings!`](crate::settings!) makes.
pub struct Setting<T>(typed::Setting<T>);

impl<T: Value> Setting<T> {
    #[doc(hidden)]
    pub const fn __new(name: &'static str, default: T) -> Self {
        Self(typed::Setting::new(name, default))
    }

    /// What it is until somebody stores something else.
    pub const fn default(&self) -> T {
        self.0.default()
    }

    #[doc(hidden)]
    pub const fn __any(&'static self) -> &'static dyn typed::AnySetting {
        &self.0
    }
}

#[doc(hidden)]
pub use auris_storage::typed::{AnySetting as __AnySetting, check as __check};

#[cfg(all(feature = "esp32", target_arch = "xtensa"))]
mod device {
    use auris_start_esp32::settings::{Error, read, remove, write};
    use auris_storage::MAX_VALUE;

    use super::{Setting, Value, typed::AnySetting};
    use crate::ThreadCx;

    impl<T: Value> Setting<T> {
        /// The stored value, or the default if there is none. An error means that flash does not work, or that the
        /// value was damaged there. Then `set` and `unset` repair it. If the damage is in the mark that all settings
        /// share, none can be read, and the first change puts all others back to their defaults.
        pub fn get(&self, cx: &ThreadCx) -> Result<T, Error> {
            let mut bytes = [0; MAX_VALUE];
            let length = read(cx, self.0.key(), &mut bytes)?;
            Ok(self.0.or_default(length.map(|n| &bytes[..n])))
        }

        /// Waits until the value is in flash. That can take a few hundred milliseconds if an erase is due. The same
        /// value again writes nothing.
        ///
        /// It can also fail because there is no room: `Full`, or `TooManyKeys`. Values under names that earlier versions
        /// of the program had still count for both.
        pub fn set(&self, cx: &ThreadCx, value: T) -> Result<(), Error> {
            let mut bytes = [0; MAX_VALUE];
            let length = self.0.to_bytes(value, &mut bytes);
            write(cx, self.0.key(), &bytes[..length])
        }

        /// Back to the default.
        pub fn unset(&self, cx: &ThreadCx) -> Result<(), Error> {
            remove(cx, self.0.key())
        }
    }
}

/// What the commands do.
#[cfg(feature = "shell")]
#[doc(hidden)]
pub mod __commands {
    use core::fmt::Write;

    use auris_storage::{MAX_VALUE, typed::AnySetting};

    use crate::{
        ThreadCx,
        shell::{Out, Result},
    };

    type List = &'static [&'static dyn AnySetting];

    #[cfg(all(feature = "esp32", target_arch = "xtensa"))]
    use auris_start_esp32::settings::{read, remove, write};

    /// So that a program also compiles for the computer, where nothing calls them.
    #[cfg(not(all(feature = "esp32", target_arch = "xtensa")))]
    mod none {
        use super::ThreadCx;
        use auris_storage::{Error, Key};

        type Done<T> = Result<T, Error<()>>;
        pub fn read(_: &ThreadCx, _: &Key, _: &mut [u8]) -> Done<Option<usize>> {
            Ok(None)
        }
        pub fn write(_: &ThreadCx, _: &Key, _: &[u8]) -> Done<()> {
            Err(Error::NotKept)
        }
        pub fn remove(_: &ThreadCx, _: &Key) -> Done<()> {
            Err(Error::NotKept)
        }
    }
    #[cfg(not(all(feature = "esp32", target_arch = "xtensa")))]
    use none::{read, remove, write};

    fn find(list: List, name: &str) -> core::result::Result<&'static dyn AnySetting, &'static str> {
        (list.iter().copied().find(|s| s.name() == name))
            .ok_or("there is no such setting. The command settings lists them")
    }

    const UNREADABLE: &str = "it cannot be read. Storing a value or unset helps if it is damaged";

    /// Nothing prints while the store is locked, because a slow cable would keep every other thread waiting.
    fn show(cx: &ThreadCx, out: &mut Out, setting: &dyn AnySetting) -> Result {
        let mut bytes = [0; MAX_VALUE];
        match read(cx, setting.key(), &mut bytes) {
            Ok(length) => setting.show(length.map(|n| &bytes[..n]), out)?,
            Err(e) => {
                writeln!(out, "flash: {e:?}")?;
                return Err(UNREADABLE.into());
            }
        }
        out.write_str("\n")?;
        Ok(())
    }

    pub fn all(cx: &ThreadCx, out: &mut Out, list: List) -> Result {
        let mut done = Ok(());
        for setting in list {
            write!(out, "{:<20} ", setting.name())?;
            // One that is damaged must not hide the others.
            done = done.and(show(cx, out, *setting));
        }
        done
    }

    pub fn get(cx: &ThreadCx, out: &mut Out, list: List, name: &str) -> Result {
        show(cx, out, find(list, name)?)
    }

    pub fn set(cx: &ThreadCx, out: &mut Out, list: List, name: &str, value: &str) -> Result {
        let setting = find(list, name)?;
        let mut bytes = [0; MAX_VALUE];
        let Some(length) = setting.parse(value, &mut bytes) else {
            write!(out, "{name} can be ")?;
            setting.show_kind(out)?;
            out.write_str("\n")?;
            return Err("that is not possible, so nothing changed".into());
        };
        if let Err(e) = write(cx, setting.key(), &bytes[..length]) {
            writeln!(out, "flash: {e:?}")?;
            return Err("it was not stored".into());
        }
        show(cx, out, setting)
    }

    pub fn unset(cx: &ThreadCx, out: &mut Out, list: List, name: &str) -> Result {
        let setting = find(list, name)?;
        if let Err(e) = remove(cx, setting.key()) {
            writeln!(out, "flash: {e:?}")?;
            return Err("it was not removed".into());
        }
        show(cx, out, setting)
    }
}

/// Makes the settings of a program: the static `SETTINGS` with one field for each, and with the feature `shell` the
/// commands `settings`, `get`, `set` and `unset`.
///
/// A program has one list. A second one does not compile or link, because two settings with one name would share
/// a value. Neither does a name twice:
///
/// ```compile_fail,E0124
/// # fn main() {}
/// auris::settings! { level: u8 = 1, level: u16 = 2 }
/// ```
///
/// or a default that is too long:
///
/// ```compile_fail,E0080
/// # fn main() {}
/// use auris::settings::Text;
/// auris::settings! { name: Text<4> = Text::new("Lampe") }
/// ```
#[macro_export]
macro_rules! settings {
    ($($(#[$about:meta])* $name:ident: $kind:ty = $default:expr),* $(,)?) => {
        /// The settings of this program.
        pub struct Settings {
            $($(#[$about])* pub $name: $crate::settings::Setting<$kind>,)*
        }

        /// The settings of this program.
        pub static SETTINGS: Settings = Settings {
            $($name: $crate::settings::Setting::__new(::core::stringify!($name), $default),)*
        };

        const _: () = {
            $crate::settings::__check(&[$(::core::stringify!($name)),*]);
            // A second list would have the same name.
            #[unsafe(no_mangle)]
            static AURIS_SETTINGS_ARE_THERE_ONCE: u8 = 0;
        };

        $crate::__if_shell! {
            #[allow(dead_code)]
            static __LIST: &[&dyn $crate::settings::__AnySetting] = &[$(SETTINGS.$name.__any()),*];

            /// Lists the settings
            #[allow(dead_code)]
            #[$crate::command]
            pub fn settings(cx: &$crate::ThreadCx, out: &mut $crate::shell::Out) -> $crate::shell::Result {
                $crate::settings::__commands::all(cx, out, __LIST)
            }

            /// Shows one setting
            #[allow(dead_code)]
            #[$crate::command]
            pub fn get(cx: &$crate::ThreadCx, out: &mut $crate::shell::Out, name: &str) -> $crate::shell::Result {
                $crate::settings::__commands::get(cx, out, __LIST, name)
            }

            /// Stores a value
            #[allow(dead_code)]
            #[$crate::command]
            pub fn set(
                cx: &$crate::ThreadCx,
                out: &mut $crate::shell::Out,
                name: &str,
                value: &str,
            ) -> $crate::shell::Result {
                $crate::settings::__commands::set(cx, out, __LIST, name, value)
            }

            /// Goes back to the default
            #[allow(dead_code)]
            #[$crate::command]
            pub fn unset(cx: &$crate::ThreadCx, out: &mut $crate::shell::Out, name: &str) -> $crate::shell::Result {
                $crate::settings::__commands::unset(cx, out, __LIST, name)
            }
        }
    };
}
