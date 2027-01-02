# Proposal: a shell on the device

Status: agreed on 28 December 2026, with [the recommended answers](#decided-on-28-december-2026).
**[Steps 1 to 4](#built-so-far) are done. They work in the emulator, and in Micro [on the ESP32](../benchmarks/shell-joined-esp32.txt).** So a
program can have all commands of the groups Look and Control, with `auris shell` and at the plain prompt. It can also
have [commands of its own, and several apps](#step-3-as-built). [No release has an open shell](#step-4-as-built), and
a signed one runs only what the owner of a key has signed. [`pins`](#step-5-as-built) shows the pins of the board file.
[Step 6, settings](#step-6-as-built), works in the emulator, and partly on the ESP32.
The [commands for files](#step-7-as-built) work in the emulator and on the ESP32.

**No outside expert has reviewed the shell, and that includes [signing in](#signing-in).**

Today a running device only prints. To see how deep a stack went, or to try another value, a developer
changes the program, builds it and writes it again. With a shell, they ask the device:

```
$ auris shell
lamp 0.3.0, confirmed. Tab shows the commands, Ctrl-D ends

lamp> threads
 #  NAME              PRIORITY  STATE    MOST STACK USED
 0  panel                    7  waiting  1,204 of 4,096
 1  console                  2  running  1,630 of 4,096
lamp> level 40
brightness is 40
```

`threads` is built in. `level` belongs to the program.

## Built so far

| Part | Where |
|---|---|
| The frames, unchanged, and the one reader | `crates/link` |
| The messages, the prompt, the seven commands | `crates/shell`. It knows no chip, so its tests run on a computer |
| The thread, with `shell::over_cable`, and `update::with_shell` | `ports/esp32/start` |
| `auris shell`, for a person and for scripts | `tools/cli/src/shell.rs`, `link.rs` and `line.rs` beside it. It uses the keys, colours and filter of `auris monitor --screen` |
| Release builds, the question about `release`, and the check of the finished program | `tools/cli/src/release_shell.rs`, `build.rs`. `tools/board/src/shell.rs` reads `[services.shell]` |
| The shell of a release: sessions, what is signed, and the check | `crates/shell/src/signed.rs` |
| A program that shows it, and a script that sends it commands | `examples/esp32/shell-test`, `scripts/shell_test.sh` |
| `#[auris::command]` | `crates/macros/src/command.rs`. `crates/auris/src/shell.rs` has `shell::commands!`, `shell::app!`, `shell::apps!` and `shell::println!` |
| The commands of a program, by app, and how a line becomes arguments | `crates/shell/src/program.rs` |
| Two apps with a `level` each | `examples/esp32/apps` |

Where this differs from the plan below:

- **`crates/shell` is a package more** than the plan names. The plan did not say where messages and prompt go.
- **The reader is stricter than the plan.** A zero byte starts a frame, and so does any control byte that no
  key of the prompt sends. The second byte of each frame is one, so a frame that lost its start is no text
  either. When the driver lost input, nothing counts as text until the next frame or a second of silence.
- **The first Enter only opens the prompt.** What was typed before it does not run. A frame closes the prompt
  again, and drops half a line.
- **The mark** is 12 fixed bytes in the program, and one that says the kind: open, signed, or signed without a
  key. Only a program that starts a shell has them. `auris` looks for them in the whole image, and the most open
  one counts. A kind that it does not know counts as open.
- **A line at the plain prompt does not run if anything got lost since the prompt,** also if no character had
  come before that. In step 3 the name of an app comes first, and what is left without it could be a command.
- **`priority` changes only threads that the program names.** All others count as threads of the system: `idle`,
  the supervisor, the end of the trial and the radio.
- **`restart` is also refused if flash does not say** whether the version is on trial.
- **Each command has a session of its own.** So a device that restarted meanwhile always says that it does not
  know the session, and `auris shell` never sends a command into a new start of the device.
- **`auris shell` waits about 15 seconds** for the device to take a command, and then says that nobody knows if it
  ran. Step 3 has changed what comes [after that](#how-long-a-command-may-take).
- **`auris shell` asks for the list of commands for 5 seconds at most,** and again when another program or version
  runs. A program has at most 255 commands. At 115,200 baud, the longest frame takes 11 ms, so
  all of them take about 3 seconds. That is calculated: the test has 11 commands, and prints how long they take. If
  the time is over, everything still works, only Tab does not know them all.
- **A window that gets narrower** can leave old copies of the line on the screen, in terminals that wrap old
  lines again. Moving up further would remove output in the terminals that do not, so `auris` leaves it.
- **The history is gone** when `auris shell` ends. It is in no file.
- **`crashes` reads the records in its own way.** The way of `auris::crash_record` has several records on the
  stack at once, and overran the 4 KiB of the shell. The test in the emulator found that.

To run it on the ESP32: `scripts/shell_test.sh board`, and
`scripts/update_test.sh board shell` for the shell beside updates. Both write the bootloader and slot A,
and the second one also erases slot B and all settings. The first one also tests the steps 3 and 4, needs nobody at
the board, and leaves a release of `shell-test` with a log on it.

### Step 3 as built

Where it differs from the plan in [In a program](#in-a-program) and
[Several apps in one project](#several-apps-in-one-project):

- **`shell::commands![level]` stands there without `&`,** as `shell::apps!` does.
- **`help <app>` is part of `help`,** for every program. A name that is no app is refused.
- **`shell::println!(SHELL, "...")`** prints with the name of the app in front of each line. The plan did not say
  how an app prints through its `SHELL`. Up to 126 bytes go out together, so no other thread gets into such a line.
- **More is refused than the plan names,** and all of it by the compiler. An app has a name of 1 to 16
  characters: letters, digits, `-` and `_`. It has no command `help`, but may have one called like another built-in
  command. Name, arguments and help of a command have at most 96 characters together, and only ASCII, so that they
  fit into one frame. A program has at most 255 commands.
- **The help is only the first paragraph of the comment.** The rest is for whoever reads the code.
- **Whole numbers are of any size up to 64 bits.** `f32` and other types are refused, and the message names those
  that are possible. A quote inside of a text is not possible.
- **`--app` has only the commands of that app,** and `help`. The built-in ones are not there, so that nobody
  restarts the device while they mean the app. It is also possible for a single command in a script.
- **After a panic or a restart, `--app` shows the next 25 lines** whoever prints them. `auris` finds the start of such
  a report by its first words.
- **While a command runs beside updates, no update goes on.** Both use one thread.
- **The build report names no apps.** It has the kind of the shell and the groups of built-in commands.

What every mistake gets as its message is in `crates/auris/tests/mistakes_shell`, one file for each.

### Step 4 as built

| Question | Answer |
|---|---|
| What makes a release? | `auris build --release`, `auris flash --release`, `auris ota recover --release`, and always `auris ota sign`. With signed start on, `auris flash` always makes one, also if only the board has it on |
| What does it change? | It passes a feature to the `auris` package: `shell-off`, or `shell-signed`, with `shell-control` for the group Control. Without the feature `shell`, nothing |
| Who looks? | After each release build, `auris` looks for the mark in the finished program. `--no-build` and `--file` look too. An open shell and one without a key are refused, by every command and for every profile |
| Signed start | A development build with an open shell is not signed with the start key, and a warning says so. So a bootloader with signed start on never starts one that `auris` made |

Where it differs from the plan in [Signing in](#signing-in) and [Messages](#messages):

- **A signed command and the answer with the random bytes have kinds of their own,** 20 and 151. The plan put them
  into 18 and 144. So a development build holds none of that code, and no message means two things.
- **More is signed than the plan says:** a fixed text, whether it is to sign in or to run a line, the ID of the key,
  the address, the random bytes, the session, the number, the name of the program, and the line.
- **One session goes on for all commands of a release,** because signing in costs a check. In a development build,
  each command still has its own. The numbers in a session only rise. After 60,000 of them, `auris` starts a new one,
  so none ever comes twice.
- **A session belongs to one key.** Who has signed in cannot be replaced without a new session.
- **The number of a command is used up once its signature was right,** also if the line is wrong. So a recorded line
  costs the device one check at most.
- **The key for updates is refused as a key for the shell** on the device too, if a program names it in both places
  and uses `update::with_shell`.
- **`commands` always has `look`,** because `auris shell` needs `help`.
- **A changed `[services.shell]`** makes an older release build too old for `--no-build`.
- **`"off"` leaves a little:** the thread that would have had the shell, which ends at once. That is 240 bytes in
  `shell-test`, and 16 beside updates.
- **`shell::STACK` depends on the build:** 6 KiB in development, 16 KiB in a signed release, and 2 KiB without a shell.

**Random numbers and the ADC.** Without the radio, the random bytes come from the noise of the ADC. A thread that reads
voltages through Auris shares the ADC with that: both wait for each other, and neither fails. `shell-test` has a
thread that reads a voltage every millisecond, while the test opens 100 sessions. **On the ESP32, that works:** the
sessions had [100 different random numbers, and no voltage was lost](../benchmarks/shell-joined-esp32.txt). The emulator cannot
show it, because it has neither ADC nor noise. There, the program pretends to have noise after 10 seconds. Before that,
the device refuses every session, and the test looks for that too.

**On the ESP32,** these two commands test steps 3 and 4. Both passed there on 29 December 2026. They need nobody at the
board, and the last line says if all passed:

```bash
scripts/shell_test.sh board
scripts/update_test.sh board shell
```

Nobody has tried the same by hand on the ESP32 yet, with a project that has the shell:

```bash
auris ota key lamp-shell --id 2     # and put the line that it prints for `shell::Access` there
auris flash --release               # asks once what a release does with the shell
auris shell                         # signs by itself
```

In a serial terminal, Enter must then show no prompt.

What is left open:

- **Someone between the computer and the device** can pass on to another device what is signed for it, while the owner
  types. The address does not stop that, because whoever answers can name any. Answers are not signed. So a signed
  shell needs a cable that nobody else holds.
- **The numbers of a session are in the memory of the device only.** That is enough, because each session has new
  random bytes. If those ever came twice, recorded commands would run again.

### Changed after a review

Reviewers of this project read steps 3 and 4 and tried to break them. That is no review by an outside expert, and there
still was none. What differs from the agreed plan since then:

- **A session has one minute, counted from its start.** Before, it had five minutes from the last command. Somebody on
  the cable could keep signed commands away from the device and send them much later, and each one that ran gave the
  next another five minutes. Now no command starts later than a minute after the session was opened. `auris` uses a
  session for half a minute, so that the last command has time to arrive. A person signs in more often, and sees
  nothing of that.
- **`auris shell` ends its session when it leaves,** or when it gives up on a command. It opens a new session that nobody
  signs in to, so this needs no new message. What was kept runs nothing then. If that message is kept away too, the
  minute counts.
- **A refused signature after a command was sent is exit code 3,** and no longer 1. An earlier try may have run.
- **`shell::Access` is made with `Access::new`,** and its fields are private. So a name that is too long and an ID that
  comes twice do not compile. Before, the first stopped the device at its start, and the second went unnoticed. The
  public keys stand there without `*`, because the compiler accepts only that in a call.
- **`auris ota key` prints a line for both places,** and what each gives away. It no longer guesses from the name.
- **`shell::STACK` is 6 KiB in a development build,** so that a command of the program has about 1.5 KiB. Nothing checks
  this after each command. Only the kernel looks, at each switch of threads, and an array can reach past that place.
- **A `Cargo.toml` that names `shell-signed`, `shell-control` or `shell-off` is refused.** Only `auris.toml` chooses.
- **If all keys of the shell are also for updates,** the device prints at its start that nobody can use it. `auris` cannot
  see that in the finished program.

### How long a command may take

- **The device says when it starts a command,** with a message of its own, kind 150. After that, `auris shell` waits
  for its end without a limit, and Ctrl-C stops the waiting. It asks for the end every 3 seconds. The device runs
  nothing again then, and answers once the command has ended.
- **If the device restarts meanwhile,** it does not know the session any more. Then `auris shell` says that the
  command has started, and that nobody knows if it ended.
- **A device that does not say that it has started** gets the 15 seconds of before. So does one whose message got
  lost, unless the command ends before.
- **In a script, a command has 60 seconds,** and `--timeout` changes that, up to a day. A script still always ends.
- **The limit of 1 MiB counts for each minute that has started.** A cable at 115,200 baud brings at most 0.7 MB in a
  minute. So this limit ends only what no real cable sends.
- **A command that nobody waits for goes on.** Nothing stops it from outside, and the shell answers nobody until it
  has ended. `auris shell` says so.

This page names code of phase 4, which this branch has merged: `crates/ota-link`, `auris::update`, the
supervisor, the settings store and the decorators.

### Step 5 as built

`pins` shows each pin that the board file names, with how the chip has it set up and its level. It only reads,
and no command changes a pin: the `pin` commands [below](#the-built-in-commands) do not exist.

It is not one of the built-in commands. The board module has it, and a program lists it as it lists a command
of its own: `shell::commands![board::pins]`. So a program that does not list it holds nothing of it, and
`auris.toml` has no group `pins` for a release. In a signed release, a listed `pins` is always there. The
package [documentation](../apps/docs/content/docs/sdk/shell.md#the-pins-of-the-board-file) says more.

## Two ways in, one set of commands

| | `auris shell` | Any serial terminal, 115200 baud |
|---|---|---|
| Who runs the commands | The device | The device |
| Typing | On the computer: history, Tab, colours | On the device: Backspace, Ctrl-C to clear the line, Ctrl-L to show it again |
| On the cable | Frames with a checksum, as for updates | Plain text |
| What the program prints meanwhile | Appears above the line that is being typed | Can break into that line |
| Scripts | `auris shell "threads"`, with an exit code | Not meant for them |
| Use it for | Daily work | A computer without `auris` |
| In a release | Only with a key, if the project allows it | Never, because a terminal cannot sign |

- `auris shell` asks the device for its commands, so Tab and `help` also know those of the program.
- Opening the shell does not restart the board. `auris ota install` does the same today.
- **The plain prompt appears only after somebody presses Enter.** So a program with the shell prints
  what it printed before, and `auris monitor --until` still works.
- One program on the computer has the port at a time, as now. So the shell and `auris monitor` do not
  run side by side, but the shell shows what the program prints too.

With `auris shell "<command>"`, the exit codes are those of the other commands: 0 if it worked, 1 if the
device said no, 2 for a command or an argument that does not exist, and 3 if no shell answers.

## Development and release

| | Development build | Release |
|---|---|---|
| Made with | `auris build`, `auris flash` | The same two with `--release`, and always `auris ota sign` and signed start |
| Shell | Open to whoever has the cable | Not there, or only with a key |
| Decided by | The feature `shell` | The feature, and a line in `auris.toml` |
| Plain prompt | Yes | No |

Before step 4, `auris` made only one kind of build, so `--release` is new. It is needed beside `auris ota sign`,
because the first program of a product is written with `auris flash`.

### The developer has to choose

```toml
[services.shell]
release = "signed"      # or "off"
commands = ["look"]     # built-in groups in a release. Those of the program are always there
```

- If the program has the shell and `release` is missing, a release **stops and asks**. In a script, it fails
  and names the line to add. So nobody ships a shell, or loses one, without having decided it.
- There is no value for an open shell in a release.
- `commands` starts with only Look. Control and pins have to be named. Settings and files have to be named in the program
  instead, see [step 6](#step-6-as-built) and [step 7](#step-7-as-built).
- With `"off"`, the release has no code of the shell.
- A program with the shell carries a mark that says which kind it is. `auris ota sign --no-build` and `--file`
  refuse a development build that has the shell.

### Signing in

The parts are there already: `auris ota key` makes keys, and the check of updates is ECDSA with P-256.
Nothing new is invented, and no password is stored on the device.

```bash
auris ota key lamp-shell --id 2
```

```rust
const ACCESS: shell::Access = shell::Access::new(
    env!("CARGO_PKG_NAME"),
    &[(2, include_bytes!("../lamp-shell.pub"))],
);
```

The device holds only the public key. The private one stays on the developer's computer. For the person, the
shell feels the same: `auris shell` finds the key and signs by itself.

1. The computer opens a session. The device answers with 32 new random bytes and its own address.
2. The computer signs them. Only then does the device say which commands it has.
3. **Every command is signed too,** together with those bytes and its number. So a command that has run is worth
   nothing later or on another device, and nobody on the cable can slip one in or change one. One that somebody
   kept away from the device can still run [until its session ends](#changed-after-a-review).

- **Its own key, not the one for updates.** Both are made and kept in the same way. But the key for updates can
  replace the program on every device, so few people should have it. A key for the shell can go to a person
  who repairs devices. Each person can have their own, by its ID.
- **A signature for the shell can never pass as one for an update.** What is signed starts with a fixed text
  that no manifest starts with.
- **Taking a key away** needs an update without it. Until a device has that update, the key works there.
- **Wrong signatures** cost the device 0.16 s each. It rests for a second after each, as for updates. A right
  one costs the same 0.16 s, so each command answers a little later.
- **A session ends** at a restart, or one minute after it was opened. *Changed after a review:* it was five minutes
  without a command.
- **Random bytes need a noise source** on this chip, the radio or the ADC. Without one, the device refuses the
  session. [Step 4](#step-4-as-built) shares the ADC with a program that uses it.

What this does **not** do:

- **It hides nothing.** Whoever listens on the cable can read commands and answers. Answers are not signed, so
  someone between the two could also fake them. Hiding them would need a key exchange, which is a larger
  protocol and needs a security review.
- **It is only as strong as the start of the device.** Without secure boot, whoever has the cable can write a
  program with an open shell. That program can read what the flash holds. So a product that relies on this needs
  secure boot as well.

## In a program

Turn on the feature `shell` of the `auris` package, and give the shell a thread:

```rust
use core::{fmt::Write, sync::atomic::{AtomicU8, Ordering}};
use auris::{ThreadCx, shell::{self, Out}};

static LEVEL: AtomicU8 = AtomicU8::new(0);

/// Sets the brightness, 0 to 100.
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
```

Add `console` to the `threads` of `#[auris::main]`. `ACCESS` holds the keys [from above](#signing-in). A
development build does not ask for them, so the list may stay empty until the first release with
`release = "signed"`. That one refuses an empty list.

- **The comment above the function is its help.** It takes room in the program, so one line is best.
- **Arguments** are whole numbers, `bool` and `&str`, in the order of the function. A missing, wrong or
  extra one is refused before the function runs. Text with spaces stands in `"quotes"`.
- **Commands are listed by hand**, as the threads are in `#[auris::main]`. One place says what there is,
  and the compiler warns about a command that nobody lists. A name twice, or one that is built in, does not
  compile.
- **A command runs in the thread of the shell.** It may block, and the shell waits for it. To reach another
  thread, it uses a `Queue`, a `Mutex` or an atomic, as any thread does.
- The decorator goes into `crates/macros` and needs no package that is not already there. A throwaway
  project outside this repository compiled this `level` and ran it on a computer, with a small stand-in
  for the `auris` package. `ACCESS` was not part of that.

**The priority is a choice.** At 2, the shell disturbs nothing, but a more urgent thread that never
rests also keeps the shell from answering. To look for such a thread, give the shell a higher priority.

With updates in the same program, there is one thread for both:

```rust
#[auris::thread(priority = 3, stack = update::STACK)]
fn cable(cx: ThreadCx) -> ! {
    update::with_shell(cx, &PRODUCT, || Ok(()), &ACCESS, shell::commands![level])
}
```

## Several apps in one project

The apps of a project are parts of one program, each in its own module or package. They have their own threads,
and share one console. **Each app brings its own shell commands:**

```rust
// src/lights.rs
pub static SHELL: shell::App = shell::app!("lights", [level, scene]);

/// Sets the brightness, 0 to 100.
#[auris::command]
fn level(_cx: &ThreadCx, out: &mut Out, percent: u8) -> shell::Result { ... }
```

```rust
// src/main.rs
#[auris::thread(priority = 2, stack = shell::STACK)]
fn console(cx: ThreadCx) -> ! {
    shell::over_cable(cx, &ACCESS, shell::apps![lights::SHELL, heater::SHELL])
}
```

`shell::commands!` stays for a program that is a single app, and goes in the same place.

```
lamp> lights level 40
brightness is 40
lamp> heater level 60
heating to 60
lamp> help heater
level <degrees>              Sets the temperature
off                          Switches the heater off
```

- **The name of the app comes first.** So two apps can both have a `level`. Built-in commands have no app.
- **An app keeps its commands to itself.** `main` names the apps, not their commands. Leaving an app out there
  leaves out its commands too.
- **Two apps with one name, or an app called like a built-in command, do not compile.** A small trial on a
  computer, with a stand-in for the `auris` package, showed both, and ran a `level` of each of two apps.
- **A console for one app:** `auris shell --app lights` takes `level 40` without the name in front. It shows
  only what that app prints, and hides the rest. Two of them at once on one cable are not possible.
- **Output with a name:** what an app prints through its `SHELL` starts with `lights: `. A plain `println!` has
  no name, so `--app` hides it. Panics and restarts always show.
- **From the shell to the app:** the command runs in the thread of the console. It hands its request to the
  app through a `Queue`, a `Mutex` or an atomic. A command that waits long holds up the shell for every app.
- **One owner for each device.** If the heater app wants the light on, it asks the lights app.

The apps are not separated from each other. They share memory, and a panic in one restarts the device. They
also share one version, one update, one signature and the shell key: whoever may sign in can use the commands
of every app. Apps that never run together belong in projects of their own.

## The built-in commands

| Group | Commands | What has to exist first |
|---|---|---|
| Look | `help`, `version`, `uptime`, `threads`, `crashes`, `power` | Nothing. `auris::info` and `auris::crash_record` are there |
| Control | `restart`, `priority <thread> <1 to 30>` | A small call in the kernel that finds a thread by its number |
| Time, only in a signed release with a clock | `time <milliseconds since 1970>`, which `auris time set` signs and sends | The [clock](sleep.md#the-time-of-day). In a development build, a frame of its own does it |
| Pins | `pins`, `pin <n>`, `pin <n> high`, `low` or `input` | The board module has to hand over which pins it uses |
| Settings | `settings`, `get`, `set`, `unset` | Names and types for settings, and one owner of the store |
| Files | `ls`, `cat`, `write`, `cp`, `mv`, `rm`, `mkdir`, `space` | The file system in the `auris` package |

A group that a program does not use should cost it nothing.

### Rules for what changes something

- **`restart`** first switches the outputs off, as a panic does. While a new version is on trial, it is
  refused: a restart then would bring the old version back.
- **`priority`** holds until the restart. It refuses the threads of the system. If a busy thread gets a
  higher priority than the shell, the shell may stop answering until the board restarts.
- **`pin`** changes only a pin that the board file gives to no device. It refuses those of the flash and
  the serial port, and says so if a pin also decides how the chip starts. A program can use a pin that is
  not in its board file, and the shell cannot know that. Without a board module, `pin` only reads.
- **A device in use**, such as a light, is changed by a command of the program. Only the program knows
  what is safe, and two owners of one output would undo each other's work.
- **`set`** stores a value. The running program sees it when it reads the setting again.
- **Pairing keys and the settings of the system** are in the same store. No command shows or changes them.

### What there will not be

- **Processor time in `threads`.** The kernel would have to count at every switch. One takes 4.0 of the 5 µs
  that it may take.
- **Stopping a thread.** Its locks and buses would stay taken, so the kernel has no such call.
- **Reading or writing raw memory and flash.** See [below](#safety).

## One reader for the cable

`update::over_cable` takes all serial input today, so a second thread would steal bytes from it. So one
thread reads the cable, and sorts what arrives:

| What arrives | Goes to |
|---|---|
| A whole frame between two zero bytes, with the right checksum | The update or the shell, by its kind |
| Text outside of frames | The line of the plain prompt |

- **The frames stay as they are.** `frame.rs` moves from `crates/ota-link` to a small package `crates/link`,
  so that the shell does not need the package for updates. The bytes do not change, so each `auris` can still
  update devices with an older or newer program.
- **Only one thread gets the cable.** If a second one asks, it prints why and ends.
- **A cut frame must not swallow the prompt.** After a zero byte, everything counts as part of a frame. If
  nothing more comes for one second, the reader goes back to text.

### Messages

They use numbers that updates do not. An older program ignores them, so `auris shell` gets no
answer and says that the program has no shell.

| Kind | From the computer | Holds |
|---|---|---|
| 16 | Open | Starts a session, with a random number |
| 17 | List | The number of a command. The reply describes it |
| 18 | Run | The session, then the line as it was typed, up to 120 bytes. A release refuses it |
| 19 | Sign in | The session, the ID of the key, then the signature. Only in a release |
| 20 | Signed run | The session, the signature, 64 bytes, then the line. Only in a release |

| Kind | From the device | Holds |
|---|---|---|
| 144 | Opened | The session, the version, whether it is on trial, the number of commands, and the name |
| 145 | Command | Its app if it has one, name, arguments and help |
| 146 | Output | Its place in the output, 2 bytes, then up to 113 bytes of text |
| 147 | Ended | Whether it worked, how much output there was, and the reason if it did not |
| 148 | Refused | Why it did not run |
| 149 | Signed in | How many commands there are |
| 150 | Started | Nothing. The command runs from now on |
| 151 | Locked | In a release in place of 144: the session, the version, whether it is on trial, the address, the 32 random bytes, and the name |

The comments in `crates/shell/src/message.rs` give each byte, and `crates/shell/src/signed.rs` what is signed.

A frame from the device has at most 126 bytes, because `Console::send_together` puts that many into the send
buffer at once. So no other thread prints into the middle of one.

**A command runs once.** Asking again is harmless for an update, but not for `restart`, or for a command of
the program that turns something further. So:

- Each Run has a number. The device remembers the last one and how it ended. The same number again gets the
  same end, and runs nothing.
- Output that got lost is not kept. The computer sees the gap and says that output is missing.
- If the device restarted meanwhile, it no longer knows the session and refuses. Then `auris shell` says
  that it does not know whether the command ran.

**Plain text has no checksum.** A line runs only if every byte is printable, it is not too long, no input was
lost meanwhile, and the command and its arguments are exact. A damaged character can still turn `level 40`
into `level 10`. The device shows each character that it got, so a person can see that before pressing Enter.
Whoever needs more uses `auris shell`.

## Safety

- **Only over the cable.** Not over Bluetooth, which has roles and pairing of its own in Auris Connect.
- **In development, there is no lock.** Whoever has the cable can use the shell. Without secure boot, that
  gives nothing new: they can already replace the whole program.
- **In a release, there is no shell, or one that needs a key.** With secure boot, an open shell would be a way
  in that is otherwise closed.
- **Off by default.** Without the feature, a program has to stay the same to the byte. With it, the build
  report says that the program has a shell, whether it is open or signed, and which groups it has.
- **Never reachable,** whatever else is allowed: pairing keys, the secret of the label code, fuses, the
  bootloader, the slot choice, and raw memory and flash. The PRD says that the device never sends the label
  code, and raw memory could show that and every other secret.
- **What a program's own command does is up to the program.** It can do whatever the program can.
- **On the computer,** `auris shell` drops codes from the device that would move the cursor, rename the window
  or type something. `auris monitor --screen` already does.

## Size

Measured in the build and in the emulator, in the profile `micro`. On the ESP32, the stacks of
[step 2](../benchmarks/shell-esp32.txt) and of [steps 3 and 4](../benchmarks/shell-joined-esp32.txt) were as deep as in the
emulator, and beside updates up to 256 bytes less deep.

| | Step 1: `help`, `version`, `threads` | Step 2: all of Look and Control | Step 3, without a command of the program |
|---|---|---|---|
| Flash, in a program that has nothing else on the cable | 9,024 bytes, 1,472 of them also in instruction memory. In `nano`, 11,392 and 2,404 | 13,392 bytes, 2,040 of them also in instruction memory. In `nano`, 15,904 and 3,500 | 13,488 bytes, 2,096 of them also in instruction memory. In `nano`, 16,064 and 3,592 |
| Flash, beside updates | 6,064 bytes | 10,416 bytes | 10,528 bytes |
| Stack, in a thread of its own | 2,240 of 4,096 bytes, in the emulator | 2,848 of 4,096 bytes, in the emulator. `crashes` needs the most | 3,008 of 4,096 bytes, in the emulator. Still `crashes`. **A quarter has to stay free, and that is 64 bytes away** |
| Stack, beside updates | 10,304 of 16,384 bytes for both, in the emulator. That was before an update was finished. The program restarts then, so nobody can ask | 10,288 in the same test, which does not ask for `crashes` | 10,320 in the same test |
| Other RAM | 1,028 bytes | The same. 1,024 of them are the input buffer of the serial driver. Beside updates none, because they have that buffer already. Line, frame and last result are on the stack | The same |

So the first goal, 8 KiB for the core with Look and Control, **is missed**, also beside updates. About 3 KB of
the first row is the way to the cable and to flash, which updates bring too. The new goal: at most 14 KiB in
`micro` and 16 KiB in `nano` for a program that has only the shell, and 11 KiB beside updates. **Step 3 meets
it.** Before step 3, the same build
had 13,408 bytes in `micro` and 15,984 in `nano`, because a little was added after the step 2 of the table. In `nano`,
320 bytes were left.

The command `power` came later, with light sleep. It is counted in the table of step 4, and not in this one.

A command of a program comes on top: its own code, its name and its help. The four of `shell-test` take 1,792 bytes
of flash together, with the text formatting that they bring.

### Step 4

| Without a command of the program | Development build | Signed, with Look | Signed, with Look and Control | `"off"` |
|---|---|---|---|---|
| Flash, in a program that has nothing else on the cable | 13,712 bytes. In `nano`, 16,288 | 67,792 bytes. In `nano`, 70,384 | 68,624 bytes. In `nano`, 71,200 | 240 bytes. In `nano`, 2,192 |
| Flash, beside updates | 10,896 bytes | 15,664 bytes | Not measured | 16 bytes |
| Stack, in a thread of its own, in the emulator | 3,072 of 6,144 bytes. With 4,096, only 16 more could be used, because a quarter has to stay free | | 6,416 of 16,384 bytes, with commands of the program | |
| Stack, beside updates, in the emulator | 10,256 of 16,384 bytes | 10,144 of 16,384 bytes | Not measured | |

- **The goals for the development build still hold:** 14 KiB in `micro`, 16 KiB in `nano` with 96 bytes left, and
  11 KiB beside updates. The owner decided on 30 December 2026 that the goal in `nano` stays at 16 KiB. So the next step
  has to save as much there as it adds.
- **The signed command `time`** is only in a signed release with a clock. The clock beside such a shell takes 14,704 bytes
  more, in `micro` and in `nano`. It made every other shell 64 to 128 bytes larger, because numbers in commands can
  be larger now, and a program without a shell not by a byte.
- **The goal for signing in, about 44 KB, is missed.** It takes 54,080 bytes more than the open shell: the check of
  signatures, the hash, the random numbers and the ADC. Beside updates it takes 4,768 bytes more, because the check is
  there already.
- **The stack for signing in** is 16 KiB, as planned.

Settings and files will be counted by themselves, without the store and the file system.

### Step 6 as built

- **The four commands belong to the program.** `auris::settings!` makes them, and `shell::commands![…]` names them. The plan
  was a built-in group that a release names in `auris.toml`. This way, a program without settings has nothing of
  them, also no reserved names, so a program can still have a `get` of its own. In a signed release, they are there if
  the program names them, as all its commands are.
- **One owner:** the program, the shell and the update go through `auris_start_esp32::settings`. It never opens the pairing
  keys.
- **Tested on the computer:** `crates/ota/tests/epoch.rs` cuts the power at every write and erase while the shell and the
  update change one store. Each value is the old or the new one, and no byte of the pairing keys changes.
- **Tested in the emulator:** `scripts/shell_test.sh emulator settings`. It passes in Micro, in
  Lite with 1 MB and in Nano. The shell used at most 4,464 of 8,192 bytes of stack, and beside updates 8,016 of 16,384.
- **On the ESP32,** in all four profiles, and beside updates in Micro and Lite, with
  [these results](../benchmarks/shell-all-profiles-esp32.txt). An earlier run beside updates had no room for the security epoch,
  because another test had left two keys of the system in flash.

### Step 7 as built

- **The eight commands belong to the program,** as those for settings do. `auris::storage!` makes them, and
  `shell::commands![…]` names them.
- **A path begins with a volume** of `auris.toml`, such as `data/docs/a.txt`. There is no path to anything else, so the
  settings, the pairing keys and the slots cannot be reached.
- **The shell never mounts a volume.** A blank one would become a volume with files, although the program may use it by
  position. So the commands see only what the program has mounted.
- **Nothing prints while a volume is locked,** because a slow cable would keep every other thread waiting.
- **Tested in the emulator:** `scripts/shell_test.sh emulator files`, in Micro with a volume in flash and one in RAM, and in
  Lite with 1 MB and in Nano with the one in RAM. The shell used at most 5,488 of 8,192 bytes of stack. The commands take
  about 3.5 KB of code.
- **On the ESP32,** in Micro: `scripts/shell_test.sh board files` passed, with
  [these results](../benchmarks/files-esp32.txt). Not covered: a signed release with these commands.

In the emulator, all four steps work in Micro, both sizes of Lite, and Nano. Nano has no updates over the cable, but
the shell does not need them.

## Steps

| Step | Work | Done when |
|---|---|---|
| 1, done | `crates/link`, the one reader, and `help`, `version` and `threads` | Size and stack are measured on the ESP32. `scripts/update_test.sh` still passes in the emulator and on the ESP32. Without the feature, `hello` is the same to the byte |
| 2, done | `auris shell`, the plain prompt, and all of Look and Control | Tests lose, damage, double and cut frames at every place, and no command runs twice. Random bytes run none. Both ways in work on the ESP32 beside a program that always prints |
| 3, done | `#[auris::command]`, apps with their own commands, `--app`, an example with two apps, and the documentation | Each mistake in a program has a tested message. Two apps with a command of the same name each run their own on the ESP32, and `--app` shows only one of them |
| 4, done | Release builds, the question about `release`, and signing in | No release has an open shell, whichever command made it. Recorded, changed, repeated and foreign signatures run nothing, and neither does one made for an update. Works on the ESP32 |
| 5, done | Pins | A test tries every pin of a board file, and none can be changed |
| 6, done | Settings | The update and the shell use the store in one program, with a power cut at every write and erase. No command reaches a pairing key |
| 7, done | Files | Each command works on a volume in RAM and one in flash |

After step 2, `auris inspect tasks` from the PRD can use the same messages. It waits today because a
running program cannot say which threads it has. It would work only with programs that have the shell.

## Not in the first version

- Moving files between the computer and the device
- Several commands in one line, variables and scripts on the device
- Roles for single commands or apps, hidden answers, and the shell over Bluetooth
- A serial terminal with history and Tab on the device

## Decided on 28 December 2026

- **Both ways in:** `auris shell`, and in development any serial terminal.
- **It may change things,** and it is off unless a program turns it on.
- **A release has a shell only by choice,** and then only with a signature.
- **Phase 5,** after phase 4 is in `main`. The shell needs the frames, the update thread and the decorators of
  phase 4, and that phase does not wait for it. *Changed the same day:* the work starts at once, on a branch
  of phase 5 that has merged `phase/4-ota-core`. Phase 4 has been in `main` since 28 December 2026.
- **`pin` refuses a pin that a device uses,** and nothing forces it. A command of the program does it better.
- **The PRD has the shell** in section 13, with the gate SH-01.
- **A key of its own,** made and kept like the one for updates. With one key for both, everyone who may use the
  shell could also replace the program.
- **Signed, not hidden.** It keeps strangers out with code that is there already. No built-in command shows a
  secret, so hiding can wait for a review.
- **Each app has its own commands,** behind its name. How that looks is in
  [Several apps in one project](#several-apps-in-one-project).
