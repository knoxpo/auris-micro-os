---
description: Commands on a running device, built in and of your own, with auris shell or any serial terminal. In a release only for the owner of a key.
branch: phase/5-packages-and-power
code:
  - crates/shell/src/shell.rs
  - crates/shell/src/commands.rs
  - crates/shell/src/program.rs
  - crates/shell/src/signed.rs
  - tools/board/src/shell.rs
  - tools/cli/src/release_shell.rs
  - crates/auris/src/shell.rs
  - crates/macros/src/command.rs
  - ports/esp32/start/src/shell.rs
  - examples/esp32/apps/src/main.rs
  - examples/esp32/shell-test/src/main.rs
  - scripts/shell_test.sh
---

# The shell

A program can answer commands over the USB cable while it runs. A few commands are built in, and it can have its own. These are the first four steps of [a larger plan](../../../../../proposals/device-shell.md). The built-in commands work in the emulator and [on the ESP32](../../../../../benchmarks/shell-esp32.txt). **Commands of a program, and the [shell of a release](#in-a-release), work in the emulator, and have not run on the ESP32 yet.**

**In a development build, it is open to whoever has the cable.** [In a release](#in-a-release), it is left out, or it runs only what the owner of a key has signed. **No outside expert has reviewed the code for signing in.**

## Add it to a program

Turn on the feature `shell` of `auris` in `Cargo.toml`, and give the shell a thread:

```rust
use auris::shell::{self, Access};

const ACCESS: Access = Access {
    product: env!("CARGO_PKG_NAME"),
    keys: &[],
};

#[auris::thread(priority = 2, stack = shell::STACK)]
fn console(cx: ThreadCx) -> ! {
    shell::over_cable(cx, &ACCESS, shell::commands![])
}
```

Add `console` to the `threads` of `#[auris::main]`. `shell::commands![]` stands for no commands of your own. [The next part](#a-command-of-your-own) adds some. `keys` is for [a release](#in-a-release), and a development build does not look at it.

If the program takes [updates](../ota/cable.md) too, one thread does both. Only one can have the cable, and a second one prints that and ends:

```rust
#[auris::thread(priority = 3, stack = update::STACK)]
fn cable(cx: ThreadCx) -> ! {
    update::with_shell(cx, &PRODUCT, || Ok(()), &ACCESS, shell::commands![])
}
```

While a command runs, no update goes on.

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

## In a release

`auris build` and `auris flash` make a development build. A release is what [`auris build --release`](../cli/build.md), [`auris flash --release`](../cli/flash.md) and [`auris ota sign`](../cli/ota.md#auris-ota-sign) make, and every build for a board with [signed start](../ota/signed-start.md) on. **No release has an open shell.** `auris` looks into the finished program and refuses one that does.

The first release of a program with the shell asks what to do with it, and puts the answer into `auris.toml`. A script cannot answer, so it stops and names the lines to add:

```toml
[services.shell]
release = "signed"
commands = ["look"]
```

| Setting | Meaning |
|---|---|
| `release = "signed"` | The shell runs only what the owner of a key has signed |
| `release = "off"` | The release has no shell. In a program with nothing else on the cable, a small thread is left that ends at once |
| `commands` | The built-in commands in a signed release. `look` has `help`, `version`, `uptime`, `threads` and `crashes`, and is always there. `control` adds `restart` and `priority`. Without this line, there is only `look` |

The commands of your program are always there, so a release has them without being asked. Look through them before you choose `signed`.

### The key

```bash
auris ota key lamp-shell --id 2
```

makes a pair. The name is that of the program with `-shell` behind it. The private half stays in your home folder, where `auris shell` finds it. The public half, `lamp-shell.pub`, belongs into the program:

```rust
const ACCESS: Access = Access {
    product: env!("CARGO_PKG_NAME"),
    keys: &[(2, *include_bytes!("../lamp-shell.pub"))],
};
```

- **It is not the key for updates.** That one can replace the program on every device. The shell does not take a key that is also in `update::Product`, and `auris` refuses a signed release without any key in the list.
- **Several people** can each have a key, with an ID of its own.
- **To take a key away,** send an update without it. Until a device has that update, the key works there.
- The private half is not encrypted. Whoever has the file can use the shell of your devices.

### What it does

You type as before: [`auris shell`](../cli/shell.md) signs by itself. The device makes 32 random bytes for each session. `auris` signs them to sign in, and signs each command with them, its number, the name of the program and the address of the device. So a command that somebody has recorded runs nothing later, and nothing on another device. Nobody can change one on the cable either.

- **There is no plain prompt.** A terminal cannot sign, so Enter does nothing.
- **A session ends** at a restart, or after five minutes without a command. `auris shell` then signs in again by itself.
- **After a wrong signature,** the device rests for a second.
- **The random bytes** come from noise in the radio, or in the ADC while the radio is off. A program can read voltages beside it: a reading waits until the bytes are there. If something else holds the ADC, nobody can sign in, and `auris shell` says so.

### What it does not do

- **It hides nothing.** Whoever listens on the cable reads commands and answers.
- **Answers are not signed.** Somebody between the computer and the device could fake them, or pass on what you sign to another device that they hold. So use it only with a cable that you trust.
- **It is only as strong as the start of the device.** Whoever has the cable can write another program, with an open shell, unless the [secure boot of the chip](../../../../../proposals/secure-boot.md) is on. Auris does not offer that yet.
- **No outside expert has reviewed it.**

## What it takes

| | Alone | Beside updates |
|---|---|---|
| Flash | 13,520 bytes. In Nano, 16,096 | 10,544 bytes |
| Flash in a signed release | 67,184 bytes. In Nano, 69,760 | 14,928 bytes, because updates check signatures too |
| Instruction memory, already part of the flash | 2,096 bytes. In Nano, 3,592 | |
| Data memory | About 1 KB, and `shell::STACK` for its thread: 4 KiB, or 16 KiB in a signed release | It uses the stack of the updates |

This is without a command of your own, and in a signed release with `look` only, measured in the build. Each of those adds its code, its name and its help. A program without the feature `shell` holds nothing of it.

In the emulator, the built-in commands used 3,056 of the 4,096 bytes of the stack, and 6,416 of the 16,384 in a signed release. If a command of yours needs more than they do, give the thread a larger stack than `shell::STACK`, such as `stack = 8192`. `threads` shows how much it has used.

A more urgent thread that never rests keeps the shell from answering.
