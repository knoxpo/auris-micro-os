---
description: Commands on a running device, built in and of your own, with auris shell or any serial terminal, for development.
branch: phase/5-packages-and-power
code:
  - crates/shell/src/shell.rs
  - crates/shell/src/commands.rs
  - crates/shell/src/program.rs
  - crates/auris/src/shell.rs
  - crates/macros/src/command.rs
  - ports/esp32/start/src/shell.rs
  - examples/esp32/apps/src/main.rs
  - examples/esp32/shell-test/src/main.rs
  - scripts/shell_test.sh
---

# The shell

A program can answer commands over the USB cable while it runs. A few commands are built in, and it can have its own. These are the first three steps of [a larger plan](../../../../../proposals/device-shell.md). The built-in commands work in the emulator and [on the ESP32](../../../../../benchmarks/shell-esp32.txt). **Commands of a program work in the emulator, and have not run on the ESP32 yet.**

**It is open to whoever has the cable,** so it is only for development. [`auris ota sign`](../cli/ota.md#auris-ota-sign) refuses a program that has it. `auris build` and `auris flash` do not: they say that the shell is there, and warn if the program is signed for [signed start](../ota/signed-start.md).

## Add it to a program

Turn on the feature `shell` of `auris` in `Cargo.toml`, and give the shell a thread:

```rust
use auris::shell::{self, Access};

const ACCESS: Access = Access {
    product: env!("CARGO_PKG_NAME"),
};

#[auris::thread(priority = 2, stack = shell::STACK)]
fn console(cx: ThreadCx) -> ! {
    shell::over_cable(cx, &ACCESS, shell::commands![])
}
```

Add `console` to the `threads` of `#[auris::main]`. `shell::commands![]` stands for no commands of your own. [The next part](#a-command-of-your-own) adds some.

If the program takes [updates](../ota/cable.md) too, one thread does both. Only one can have the cable, and a second one prints that and ends:

```rust
#[auris::thread(priority = 3, stack = update::STACK)]
fn cable(cx: ThreadCx) -> ! {
    update::with_shell(cx, &PRODUCT, || Ok(()), &ACCESS, shell::commands![])
}
```

The release then has to be built without the shell. While a command runs, no update goes on.

## A command of your own

Write a function, and put `#[auris::command]` above it:

```rust
use core::{fmt::Write, sync::atomic::{AtomicU8, Ordering}};
use auris::{ThreadCx, shell::{self, Out}};

static LEVEL: AtomicU8 = AtomicU8::new(0);

/// Sets the brightness, 0 to 100
#[auris::command]
fn level(_cx: &ThreadCx, out: &mut Out, percent: u8) -> shell::Result {
    if percent > 100 {
        return Err("0 to 100".into());
    }
    LEVEL.store(percent, Ordering::Relaxed);
    writeln!(out, "brightness is {percent}")?;
    Ok(())
}
```

Then list it where the shell starts: `shell::over_cable(cx, &ACCESS, shell::commands![level])`.

```
lamp> level 40
brightness is 40
lamp> level 200
0 to 100
lamp> level high
this command does not take these arguments. Type help to see them
```

- **The name of the function** is the name of the command.
- **The comment above it** is the help, up to the first empty line. `help` and Tab show it. It takes room in the program, so one short line is best. Name, arguments and help have at most 96 characters together.
- **The arguments** come behind `out`. They are whole numbers such as `u8` and `i32`, `bool`, which somebody types as `true` or `false`, and `&str`. Text with spaces stands in `"quotes"`. If one is missing, too much or does not fit its type, the function does not run.
- **What it writes to `out`** goes to whoever typed the command.
- **An `Err`** says why it did not work. A script gets the exit code 1 then.

The compiler refuses a name twice and the name of a built-in command. It warns about a command that no list has.

**A command runs in the thread of the shell,** and on [its stack](#what-it-takes). It may block, and the shell answers nobody until it has ended. It hands its work to another thread with an [atomic, a `Mutex` or a `Queue`](../kernel/reference/index.md), as any thread does.

## Several apps in one program

A program can have several parts, such as lights and a heater, each in its own file with its own threads. Each part can be an app of the shell, and bring its own commands:

```rust
// src/lights.rs
pub static SHELL: shell::App = shell::app!("lights", [level, off]);
```

```rust
// src/main.rs
shell::over_cable(cx, &ACCESS, shell::apps![lights::SHELL, heater::SHELL])
```

The name of the app comes first, so both can have a `level`:

```
lamp> lights level 40
the lights are at 40 %
lamp> heater level 25
the heater is at 25 degrees
lamp> help heater
level <degrees>              Sets the temperature, 5 to 30
```

`main` names only the apps. An app that is not there has no commands on the device.

**To work on one app,** open [`auris shell --app lights`](../cli/shell.md#one-app). Nobody types the name of the app there, and what the other apps print is hidden. For that, print with the app:

```rust
shell::println!(SHELL, "it is dark");    // lights: it is dark
```

A plain `println!` works as before, and has no name in front.

The apps are not protected from each other. They share memory, and a panic in one restarts the device. [`examples/esp32/apps`](../../../../../examples/esp32/apps/src/main.rs) has two of them, and needs nothing wired to the board.

## Use it

The best way is [`auris shell`](../cli/shell.md), with history, Tab and a check of each byte. It also works in scripts.

Without it, open any serial terminal with 115200 baud, and press Enter. Before that, the shell prints nothing.

```
lamp> version
lamp 0.3.0, confirmed
lamp> threads
 #  NAME              PRIORITY  STATE    MOST STACK USED
 0  panel                    7  waiting  1,204 of 4,096
 1  console                  2  running  2,848 of 4,096
```

| Command | What it does |
|---|---|
| `crashes` | What the last crashes left behind, the newest first |
| `help`, `help <app>` | All commands, or those of one app |
| `priority <thread> <1 to 30>` | Gives a thread another priority, until the next restart. The number of the thread is in `threads` |
| `restart` | Switches the outputs off, as a panic does, and restarts |
| `threads` | Each thread, with its priority, what it does now, and how deep its stack went |
| `uptime` | How long the device has run |
| `version` | Which version runs, and whether it is on trial |

`restart` is refused while a new version is [on trial](../ota/trial.md), because then the old one would come back. It is also refused if flash does not say whether there is a trial.

`priority` changes only the threads that your program names. It refuses those of the system: `idle`, the supervisor, the end of the trial and the radio. If a busy thread gets a higher priority than the shell, the shell may not answer until the board restarts.

Backspace works. Ctrl-C clears the line, and Ctrl-L shows it again. What the program prints can break into the line that you type.

A line runs only if it is exact, has at most 120 characters, and none of it got lost, not even its start. Otherwise the shell says why not.

## What it takes

| | Alone | Beside updates |
|---|---|---|
| Flash | 13,488 bytes. In Nano, 16,064 | 10,528 bytes |
| Instruction memory, already part of the flash | 2,096 bytes. In Nano, 3,592 | |
| Data memory | About 1 KB, and 4 KiB for the stack of its thread | It uses the stack of the updates |

This is without a command of your own, measured in the build. Each of those adds its code, its name and its help. A program without the feature `shell` holds nothing of it.

In the emulator, the built-in commands used 3,008 of the 4,096 bytes of the stack. If a command of yours needs more than they do, give the thread a larger stack than `shell::STACK`, such as `stack = 8192`. `threads` shows how much it has used.

A more urgent thread that never rests keeps the shell from answering.
