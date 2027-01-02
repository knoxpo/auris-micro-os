---
description: Commands on a running device, built in and of your own, with auris shell or any serial terminal. In a release only for the owner of a key.
branch: main
code:
  - crates/shell/src/shell.rs
  - crates/shell/src/commands.rs
  - crates/shell/src/program.rs
  - crates/shell/src/tree.rs
  - crates/auris/src/tree.rs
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

A program can answer commands over the USB cable while it runs. A few commands are built in, and it can have its own. These are the first four steps of [a larger plan](../../../../../proposals/device-shell.md). The built-in commands, commands of a program, and the [shell of a release](#in-a-release) work in the emulator, and in `micro` [on the ESP32](../../../../../benchmarks/shell-joined-esp32.txt).

**In a development build, it is open to whoever has the cable.** [In a release](#in-a-release), it is left out, or it runs only what the owner of a key has signed. **No outside expert has reviewed the code for signing in.**

## Add it to a program

Turn on the feature `shell` of `auris` in `Cargo.toml`, and nothing more there: [`auris.toml`](#in-a-release) says what a release does with it. Then give the shell a thread. This is a whole program, with one command of its own:

```rust
// src/main.rs
#![no_std]
#![no_main]

use core::{fmt::Write, sync::atomic::{AtomicU8, Ordering}};

use auris::{Duration, ThreadCx, shell::{self, Access, Out}};

/// Who the shell belongs to.
const ACCESS: Access = Access::new(env!("CARGO_PKG_NAME"), &[]);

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

#[auris::thread(priority = 2, stack = shell::STACK)]
fn console(cx: ThreadCx) -> ! {
    shell::over_cable(cx, &ACCESS, shell::commands![level])
}

#[auris::main(priority = 5, stack = 4096, threads = [console])]
fn main(cx: ThreadCx) -> ! {
    loop {
        // Your program. It reads `LEVEL`.
        cx.sleep(Duration::from_millis(500));
    }
}
```

- **`Access::new`** takes the name of the program and the keys. The name has 1 to 32 visible ASCII characters, or it does not compile. If your project has a longer name, write a shorter one there. The keys are for [a release](#in-a-release), and a development build does not look at them.
- **`shell::commands![level]`** lists the commands of your own. With `shell::commands![]`, there are only the built-in ones.

If the program takes [updates](../ota/cable.md) too, one thread does both. Only one can have the cable, and a second one prints that and ends:

```rust
#[auris::thread(priority = 3, stack = update::STACK)]
fn cable(cx: ThreadCx) -> ! {
    update::with_shell(cx, &PRODUCT, || Ok(()), &ACCESS, shell::commands![level])
}
```

While a command runs, no update goes on.

## A command of your own

Write a function, put `#[auris::command]` above it, as above `level` in the program, and list it where the shell starts.

```
lamp> level 40
brightness is 40
lamp> level 200
0 to 100
lamp> level high
this command does not take these arguments. Type help to see them
```

- **The name of the function** is the name of the command. It cannot be that of a built-in one, also not `time`, which only a release has.
- **The comment above it** is the help, up to the first empty line. `help` and Tab show it. It takes room in the program, so one short line is best. Name, arguments and help have at most 96 characters together.
- **The arguments** come behind `out`. They are whole numbers such as `u8` and `i32`, `bool`, which somebody types as `true` or `false`, and `&str`. Text with spaces stands in `"quotes"`. If one is missing, too much or does not fit its type, the function does not run.
- **What it writes to `out`** goes to whoever typed the command.
- **An `Err`** says why it did not work. A script gets the exit code 1 then.

With [settings](settings.md), four commands are ready to list: `settings`, `get`, `set` and `unset`. With [files](storage.md#in-the-shell), eight are: `ls`, `cat`, `write`, `cp`, `mv`, `rm`, `mkdir` and `space`.

The compiler refuses a name twice and the name of a built-in command. It warns about a command that no list has.

**A command runs in the thread of the shell,** and on [its stack](#stack), which has room for about 1.5 KiB of yours. It may block, and the shell answers nobody until it has ended. A device with [sleep](light-sleep.md#what-keeps-it-awake) stays awake until then. It hands its work to another thread with an [atomic, a `Mutex` or a `Queue`](../kernel/reference/index.md), as any thread does.

## The pins of the board file

A program with a [board file](board-module.md) also has a command that shows its pins. It is there only if the program lists it, and a program without it holds nothing of it:

```rust
auris::board!();

shell::over_cable(cx, &ACCESS, shell::commands![board::pins, level])
```

```
lamp> pins
NAME                  GPIO  SET UP AS   LEVEL
boot                    25  input       high
light                   23  output      low
battery                 35  -           -
```

- **The names are those of the board file.** A bus or a device with several pins has one line for each, such as `i2c0 sda`.
- **It only reads.** No command changes a pin, and `pins` takes no argument. To switch a device, write a command of your own, which knows what is safe.
- **`SET UP AS`** is how the chip has the pin at that moment: `input`, `output`, `open drain`, or `-`. The pins of a bus or of an analog input are set up at their first use. `LEVEL` is `-` if the chip cannot read it, as for an analog input.
- **Pins that are not in the board file** are not listed.
- With several apps, list it in one of them: `shell::app!("lights", [board::pins, level])`.

In a signed release it is there like any command of your own, also with `commands = ["look"]`.

## The tree of names

One tree of names shows what the device is and does, as `/proc` and `/sys` do in Linux. The program makes it with one line, and lists the commands that it wants:

```rust
auris::tree!();

shell::over_cable(cx, &ACCESS, shell::commands![tree::ls, tree::cat, tree::stat])
```

```
lamp> ls /
  folder boot
  folder proc
  folder sys
lamp> cat /sys/uptime
1 h 2 min 3 s
lamp> cat /proc/2/stack
984 of 4,096
lamp> stat /boot/slot
value
```

| Name | Shows |
|---|---|
| `/boot/layout`, `/boot/slot`, `/boot/state` | The flash layout, the slot that the program was started from, and whether this version is confirmed or on trial |
| `/proc/<number>/name`, `priority`, `stack`, `state` | One thread, with its number in `threads` |
| `/sys/reset`, `/sys/uptime`, `/sys/version` | Why the chip started, how long ago, and the version |
| `/mnt/<volume>/...` | The files of a volume, for a program with [files](storage.md#the-tree-of-names) |

A program with a [board file](../boards/board-files.md) gets its devices too, with `auris::tree!(board)`:

```
lamp> ls /dev
  folder light
  folder gpio
lamp> cat /dev/light/driver
auris-gpio-led
lamp> ls /dev/gpio/23
   value class
   value driver
   value pins
```

`/dev/light` and `/dev/gpio/23` are the same device. The tree shows what the board file says. It does not ask the device, so it cannot tell you whether something is connected.

- **`cd` and `pwd`** are in [`auris shell`](../cli/shell.md#move-through-the-tree), which sends whole paths.
- **It is only for looking.** Nothing is changed through it, and a program reads these values with its own calls.
- **Nothing secret has a name there:** no keys, no settings, no raw memory and no raw flash.
- **A value that the device does not know** is `not known`. The emulator does not know why it started.
- A program that lists none of the three commands holds nothing of it. In a signed release they are there like any command of your own.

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
 1  console                  2  running  2,848 of 6,144
```

| Command | What it does |
|---|---|
| `crashes` | What the last crashes left behind, the newest first |
| `help`, `help <app>` | All commands, or those of one app |
| `power` | How the device sleeps, what keeps it awake, [the time](clock.md), and the last voltage of the battery. [`auris inspect power`](../cli/power.md) shows an example |
| `priority <thread> <1 to 30>` | Gives a thread another priority, until the next restart. The number of the thread is in `threads` |
| `restart` | Switches the outputs off, as a panic does, and restarts |
| `threads` | Each thread, with its priority, what it does now, and how deep its stack went. With the feature `task-times`, also its [processor time](../cli/tasks.md) |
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
| `commands` | The built-in commands in a signed release. `look` has `help`, `version`, `uptime`, `threads`, `crashes` and `power`, and is always there. `control` adds `restart` and `priority`. Without this line, there is only `look`. With [`[services.clock]`](clock.md), the shell also has `time`, which [`auris time set`](../cli/time.md#a-release) uses |

Choose it only there. The features `shell-signed`, `shell-control` and `shell-off` belong to `auris`, which refuses a `Cargo.toml` that names one.

The commands of your program are always there, so a release has them without being asked. Look through them before you choose `signed`.

### The key

```bash
auris ota key lamp-shell --id 2
```

makes a pair. The name is that of the program with `-shell` behind it. The private half stays in your home folder, where `auris shell` finds it. The public half, `lamp-shell.pub`, belongs into the program:

```rust
const ACCESS: Access = Access::new(
    env!("CARGO_PKG_NAME"),
    &[(2, include_bytes!("../lamp-shell.pub"))],
);
```

- **It is not the key for updates.** That one can replace the program on every device. The shell does not take a key that is also in `update::Product`. `auris` refuses a signed release without any key in the list. It cannot see that all of them are also for updates. Then nobody can use the shell, and the device prints that at its start.
- **To take a key away,** send an update without it. Until a device has that update, the key works there.
- The private half is not encrypted. Whoever has the file can use the shell of your devices.

**A second person** gets a key of their own, with another ID. They make it on their computer, and send you only the `.pub` file:

```bash
auris ota key lamp-shell-service --id 3
```

```rust
    &[
        (2, include_bytes!("../lamp-shell.pub")),
        (3, include_bytes!("../lamp-shell-service.pub")),
    ],
```

Two keys with the same ID do not compile. `auris shell` looks only for `lamp-shell.key` by itself, so the second person names the file:

```bash
auris shell --key ~/.auris/keys/lamp-shell-service.key
```

### What it does

You type as before: [`auris shell`](../cli/shell.md) signs by itself. The device makes 32 random bytes for each session. `auris` signs them to sign in, and signs each command with them, its number, the name of the program and the address of the device. So a command that has run does not run again, whoever sends it, and a recorded one runs nothing on another device. Nobody can change one on the cable either.

**A command that did not arrive can still run for up to a minute.** Somebody between the computer and the device can keep it, and send it a little later. `auris` says then that nobody knows if the command ran. When `auris shell` ends, it also ends the session, and after that the command runs nothing. If the device does not hear that, the session ends by itself.

- **There is no plain prompt.** A terminal cannot sign, so Enter does nothing.
- **A session ends** one minute after it was opened, whatever happens in it, or at a restart. A command that runs then goes on. `auris shell` opens a new one after half a minute, and signs in again by itself.
- **After a wrong signature,** the device rests for a second.
- **The random bytes** come from noise in the radio, or in the ADC while the radio is off. A program can read voltages beside it: a reading waits until the bytes are there. If something else holds the ADC, nobody can sign in, and `auris shell` says so. The first session without the radio gives the ADC its power, if no voltage was read before. Pins 36 and 39 then read low for about 80 ns. A button does not notice it, but nobody has tested a [serial line](../drivers/serial-lines.md), an SPI input or a pulse input there. With `release = "signed"`, `auris` warns of every input on them, with [HW-102](../boards/checks.md).

### What it does not do

- **It hides nothing.** Whoever listens on the cable reads commands and answers.
- **Answers are not signed.** Somebody between the computer and the device could fake them, or pass on what you sign to another device that they hold. So use it only with a cable that you trust.
- **It is only as strong as the start of the device.** Whoever has the cable can write another program, with an open shell, unless the [secure boot of the chip](../../../../../proposals/secure-boot.md) is on. Auris does not offer that yet.
- **No outside expert has reviewed it.**

## What it takes

| | Alone | Beside updates |
|---|---|---|
| Flash | 13,712 bytes. In Nano, 16,288 | 10,896 bytes |
| Flash in a signed release | 67,792 bytes. In Nano, 70,384 | 15,664 bytes, because updates check signatures too |
| Instruction memory, already part of the flash | 2,096 bytes. In Nano, 3,592 | |
| Data memory | About 1 KB, and `shell::STACK` for its thread: 6 KiB, 8 KiB with [settings](settings.md) or [files](storage.md), or 16 KiB in a signed release | It uses the stack of the updates |

This is without a command of your own, and in a signed release with `look` only and no clock, measured in the build. Each of those adds its code, its name and its help. A program without the feature `shell` holds nothing of it.

### Stack

In the emulator and on the ESP32, the built-in commands used at most 3,072 of the 6,144 bytes of the stack, and 6,416 of the 16,384 in a signed release. A command of yours has room for about 1.5 KiB, for its arrays and everything that it calls. That leaves a quarter of the stack free. With an array of 1,536 bytes in a command that prints, the test went to 3,168. `threads` shows how much was used.

If it needs more, add to `shell::STACK`:

```rust
#[auris::thread(priority = 2, stack = shell::STACK + 4096)]
```

Do not write a plain number such as 8192. In a signed release, the check of a signature alone needs more than half of that, and `shell::STACK` grows there by itself.

**Too much is not always noticed.** The kernel [looks at the end of each stack](../kernel/threads.md) when it switches threads, and stops the program if a thread has written there. A large array can reach past that place without touching it. Then the command writes over the data of something else, and the device can crash later, with a message about another thread. So keep large arrays out of a command, in a `static` with a `Mutex`.

A more urgent thread that never rests keeps the shell from answering.
