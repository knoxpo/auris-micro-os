# Shell reference

## `shell`

These are in the module `auris::shell`, with the feature `shell`. [The shell](/docs/sdk/shell.md) shows how to use it. In a development build, it is open to whoever has the cable. [In a release](/docs/sdk/shell.md#in-a-release), it is left out or wants a signature. No outside expert has reviewed the code for signing in.

A command is a function with [`#[auris::command]`](/docs/sdk/reference/decorators.md#auriscommand).

## `shell::commands!`

Names the commands of a program that is a single app: `shell::commands![level, scene]`. Somebody types
`level 40`. With `shell::commands![]`, there are only the built-in ones.

A name twice does not compile, and neither does the name of a built-in command:

```rust
use auris::{ThreadCx, shell::{self, Out}};

#[auris::command]
fn restart(_: &ThreadCx, _: &mut Out) -> shell::Result {
    Ok(())
}
let commands = shell::commands![restart];
```

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/shell.rs#L68)

## `shell::app!`

Makes the `App` of one app, with its name and its commands. Somebody types `lights level 40`. So two
apps can both have a `level`.

```rust
mod lights {
    use auris::{ThreadCx, shell::{self, Out}};

    pub static SHELL: shell::App = shell::app!("lights", [level]);

    /// Sets the brightness, 0 to 100.
    #[auris::command]
    fn level(_cx: &ThreadCx, _out: &mut Out, _percent: u8) -> shell::Result {
        Ok(())
    }
}
```

The name has 1 to 16 characters: letters, digits, `-` and `_`. An app may have a command with the name of
a built-in one, but not `help`, because `help lights` lists the commands of the app.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/shell.rs#L97)

## `shell::apps!`

Names the apps of a program, each with its `App`: `shell::apps![lights::SHELL, heater::SHELL]`. An app
that is not there has no commands on the device.

Two apps with one name do not compile, and neither does an app with the name of a built-in command. A
program has at most 255 commands, with the seven built-in ones.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/shell.rs#L75)

## `shell::println!`

Prints one line on the serial port with the name of the app in front, such as `lights: it is dark`. The
first argument is the `App`, and the others are those of `auris::println!`:
`shell::println!(SHELL, "it is {state}")`.

`auris shell --app lights` shows these lines, and hides those without the name. If the text has several
lines, each gets the name. Up to 126 bytes go out together, so no other thread prints into a line that is
not longer.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/shell.rs#L106)

## `Out`

```rust
pub struct Out<'a> { /* private */ }
```

Takes what a command prints, with `write!` and `writeln!`. It goes to whoever has sent the command.

It takes any amount, and never fails. Once 113 bytes have come together, it sends them, and waits
until the serial line has room.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/shell/src/out.rs#L29)

## `shell::Access`

```rust
pub struct Access { /* private */ }
```

Who the shell belongs to. `Access::new` makes it.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/shell/src/access.rs#L9)

### `shell::Access::new`

```rust
pub const fn new(
    product: &'static str,
    keys: &'static [(u32, &'static [u8; PUBLIC_KEY_LEN])],
) -> Self
```

`product` has 1 to 32 visible ASCII characters, and the prompt shows it. `env!("CARGO_PKG_NAME")` is the
name of the project. If that is longer, write a shorter one here.

`keys` are the public keys of those who may use the shell of a release, each with the ID that it was made
with. No two have the same ID. `auris ota key lamp-shell --id 2` makes one. It has to be another key than
those for updates: one of `update::Product` does not open the shell.

A development build is open and does not look at them, so the list may be empty there. A release with
`release = "signed"` needs at least one.

```rust
const ACCESS: Access = Access::new(
    env!("CARGO_PKG_NAME"),
    &[(2, include_bytes!("../lamp-shell.pub"))],
);
```

In a `const`, a wrong name or an ID that comes twice does not compile:

```rust
use auris_shell::Access;

const ACCESS: Access = Access::new("a name that has more than 32 characters", &[]);
```

**Panics.** The same, if the compiler does not work it out.

## `shell::Result`

```rust
pub type Result = core::result::Result<(), Error>;
```

What a command returns. The text of an error goes to whoever has sent the command.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/shell/src/program.rs#L23)

## `shell::Error`

```rust
pub struct Error(/* private */);
```

Why a command did not work. `Err("0 to 100".into())` makes one, and `?` does after `writeln!`.

`auris shell` shows the first 112 characters, and only ASCII.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/shell/src/program.rs#L29)

## `shell::App`

```rust
pub struct App { /* private */ }
```

The commands of one app.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/shell/src/program.rs#L74)

## `shell::Commands`

```rust
pub struct Commands { /* private */ }
```

All commands that a program brings. `shell::commands!` and `shell::apps!` make it.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/shell/src/program.rs#L142)

The rest exists only in a program for the ESP32.

## `over_cable`

```rust
pub fn over_cable(cx: ThreadCx, access: &Access, commands: &'static Commands) -> !
```

Answers commands that come over the cable, from a program on the computer or from a person at a
serial terminal, who presses Enter first. Before that, it prints nothing.

The built-in commands are `crashes`, `help`, `power`, `priority`, `restart`, `threads`, `uptime` and `version`.
`commands` are those of the program, from `shell::commands!` or `shell::apps!`. They run in this
thread, on its stack, and nothing else gets an answer until one has ended.

In a release, `auris.toml` decides. With `release = "signed"`, only the owner of a key in `access` can use
the shell, with `auris shell`. There is no prompt for a terminal, and `restart` and `priority` are there only
if `commands` names `control`. With `release = "off"`, this ends the thread at once.

The thread takes all serial input, so nothing else can read it. If another thread has it already, this
one says so and ends. For a program that takes updates too, there is `update::with_shell`.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/start/src/shell.rs#L47)

## `STACK`

```rust
pub const STACK: usize = stack();
```

The stack that the thread of `over_cable` needs: 6 KiB in a development build. In a signed release, 16 KiB,
because the check of a signature takes most of it. Without the shell, 2 KiB for a thread that only ends.

The commands of the program run on this stack too. One that needs more than about 1.5 KiB, such as for an
array, needs a larger one: `stack = shell::STACK + 4096`. A plain number may be too small for a release.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/start/src/shell.rs#L19)
