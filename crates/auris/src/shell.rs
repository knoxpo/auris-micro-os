//! Answers commands on the running device over the cable, with the feature `shell`. A program without it
//! holds none of this code.
//!
//! **In a development build, it is open to whoever has the cable.** No release has that. `auris build --release`,
//! `auris flash --release` and `auris ota sign` ask once what a release does with the shell, and keep the answer
//! in `auris.toml`: it is left out, or it runs only what the owner of a key has signed. [`Access`] has the
//! public halves of those keys. `auris ota key <name>-shell --id 2` makes a pair.
//!
//! **No outside expert has reviewed the code for signing in.**
//!
//! It needs a thread of its own:
//!
//! ```ignore
//! use auris::shell::{self, Access};
//!
//! const ACCESS: Access = Access::new(
//!     env!("CARGO_PKG_NAME"),
//!     &[(2, include_bytes!("../lamp-shell.pub"))],
//! );
//!
//! #[auris::thread(priority = 2, stack = shell::STACK)]
//! fn console(cx: ThreadCx) -> ! {
//!     shell::over_cable(cx, &ACCESS, shell::commands![level])
//! }
//! ```
//!
//! With `&[]` in place of the keys, only development builds have a shell, and `auris` makes no release with one. A key that
//! signs updates must not be in the list, and does not open the shell.
//!
//! A program with a [board module](crate::board) also has `board::pins`, which shows the pins of the board file and
//! changes none: `shell::commands![board::pins]`.
//!
//! `level` is a function with [`command`](crate::command). `shell::commands![]` is for a program that has
//! only the built-in commands, and [`apps`] for one with several apps.
//!
//! Together with updates, both use one thread, with `update::with_shell` and the stack of updates.

use core::any::Any;

use auris_kernel::ThreadCx;

pub use auris_shell::{Access, App, Commands, Error, Out, Result};
#[cfg(all(feature = "esp32", target_arch = "xtensa"))]
pub use auris_start_esp32::shell::{STACK, over_cable};

#[doc(hidden)]
pub use auris_shell::{Arguments as __Arguments, Command as __Command};
/// Behind the command `pins` of a board module.
#[cfg(all(feature = "esp32", target_arch = "xtensa"))]
#[doc(hidden)]
pub use auris_start_esp32::shell::pins as __pins;
#[cfg(all(feature = "esp32", target_arch = "xtensa"))]
#[doc(hidden)]
pub use auris_start_esp32::shell::print as __print;
/// What the shell passes on to a command. It is always this, because `over_cable` puts it in.
#[doc(hidden)]
pub fn __cx(cx: &dyn Any) -> Option<&ThreadCx> {
    cx.downcast_ref()
}

/// Names the commands of a program that is a single app: `shell::commands![level, scene]`. Somebody types
/// `level 40`. With `shell::commands![]`, there are only the built-in ones.
///
/// A name twice does not compile, and neither does the name of a built-in command:
///
/// ```compile_fail,E0080
/// use auris::{ThreadCx, shell::{self, Out}};
///
/// #[auris::command]
/// fn restart(_: &ThreadCx, _: &mut Out) -> shell::Result {
///     Ok(())
/// }
/// let commands = shell::commands![restart];
/// ```
pub use crate::__shell_commands as commands;

/// Names the apps of a program, each with its [`App`]: `shell::apps![lights::SHELL, heater::SHELL]`. An app
/// that is not there has no commands on the device.
///
/// Two apps with one name do not compile, and neither does an app with the name of a built-in command. A
/// program has at most 255 commands, with the seven built-in ones.
pub use crate::__shell_apps as apps;

/// Makes the [`App`] of one app, with its name and its commands. Somebody types `lights level 40`. So two
/// apps can both have a `level`.
///
/// ```
/// # fn main() {}
/// mod lights {
///     use auris::{ThreadCx, shell::{self, Out}};
///
///     pub static SHELL: shell::App = shell::app!("lights", [level]);
///
///     /// Sets the brightness, 0 to 100.
///     #[auris::command]
///     fn level(_cx: &ThreadCx, _out: &mut Out, _percent: u8) -> shell::Result {
///         Ok(())
///     }
/// }
/// ```
///
/// The name has 1 to 16 characters: letters, digits, `-` and `_`. An app may have a command with the name of
/// a built-in one, but not `help`, because `help lights` lists the commands of the app.
pub use crate::__shell_app as app;

/// Prints one line on the serial port with the name of the app in front, such as `lights: it is dark`. The
/// first argument is the [`App`], and the others are those of `auris::println!`:
/// `shell::println!(SHELL, "it is {state}")`.
///
/// `auris shell --app lights` shows these lines, and hides those without the name. If the text has several
/// lines, each gets the name. Up to 126 bytes go out together, so no other thread prints into a line that is
/// not longer.
pub use crate::__shell_println as println;
#[doc(hidden)]
pub use crate::__shell_println_without_app as __println_without_app;

#[doc(hidden)]
#[macro_export]
macro_rules! __shell_commands {
    ($($command:path),* $(,)?) => {{
        const __LIST: &[$crate::shell::__Command] = &[$(<$command>::COMMAND),*];
        const __APP: &$crate::shell::App = &$crate::shell::App::whole_program(__LIST);
        const __ALL: &$crate::shell::Commands = &$crate::shell::Commands::new(&[__APP]);
        __ALL
    }};
    ($($other:tt)*) => {
        ::core::compile_error!(
            "only names of commands can stand here, such as `shell::commands![level, scene]`"
        )
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __shell_apps {
    ($($app:path),* $(,)?) => {{
        const __APPS: &[&$crate::shell::App] = &[$(&$app),*];
        const __ALL: &$crate::shell::Commands = &$crate::shell::Commands::new(__APPS);
        __ALL
    }};
    ($($other:tt)*) => {
        ::core::compile_error!(
            "only names can stand here, such as `shell::apps![lights::SHELL, heater::SHELL]`"
        )
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __shell_app {
    ($name:expr, [$($command:path),* $(,)?] $(,)?) => {{
        const __LIST: &[$crate::shell::__Command] = &[$(<$command>::COMMAND),*];
        $crate::shell::App::new($name, __LIST)
    }};
    ($($other:tt)*) => {
        ::core::compile_error!(
            "an app has a name and a list of commands, such as `shell::app!(\"lights\", [level, scene])`"
        )
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __shell_println {
    // Only a text, or a text and its values. An app is never a literal.
    ($text:literal $($values:tt)*) => {
        $crate::shell::__println_without_app!()
    };
    ($app:expr, $($part:tt)+) => {
        $crate::shell::__print($app.name(), ::core::format_args!($($part)+))
    };
    ($($other:tt)*) => {
        $crate::shell::__println_without_app!()
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __shell_println_without_app {
    () => {
        ::core::compile_error!(
            "the app and a comma come first, such as `shell::println!(SHELL, \"it is dark\")`"
        )
    };
}
