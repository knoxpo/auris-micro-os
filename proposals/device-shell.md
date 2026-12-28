# Proposal: a shell on the device

Status: agreed on 28 December 2026, with [the recommended answers](#decided-on-28-december-2026).
**[Steps 1 and 2](#built-so-far) are built, and work in the emulator and [on the ESP32](../benchmarks/shell-esp32.txt).** So a
program can have all commands of the groups Look and Control, with `auris shell` and at the plain prompt.
**[Step 3](#step-3-as-built) is built too, and works in the emulator. It has not run on the ESP32 yet, so it is
not done.** A program can have commands of its own, and several apps. Nothing else of this page exists yet:
no release build, no signing in, no pins, no settings and no files.

No outside expert has reviewed the shell, and nobody has built the part about [signing in](#signing-in) yet.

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
| `auris ota sign` refuses every program that has the shell | `tools/cli/src/ota.rs` |
| A program that shows it, and a script that sends it commands | `examples/esp32/shell-test`, `scripts/shell_test.sh` |
| `#[auris::command]` | `crates/macros/src/command.rs`. `crates/auris/src/shell.rs` has `shell::commands!`, `shell::app!`, `shell::apps!` and `shell::println!` |
| The commands of a program, by app, and how a line becomes arguments | `crates/shell/src/program.rs` |
| Two apps with a `level` each | `examples/esp32/apps` |

Where this differs from the plan below:

- **`crates/shell` is a package more** than the plan names. The plan did not say where messages and prompt go.
- **`Access` has only the product** until step 4 brings the keys.
- **The reader is stricter than the plan.** A zero byte starts a frame, and so does any control byte that no
  key of the prompt sends. The second byte of each frame is one, so a frame that lost its start is no text
  either. When the driver lost input, nothing counts as text until the next frame or a second of silence.
- **The first Enter only opens the prompt.** What was typed before it does not run. A frame closes the prompt
  again, and drops half a line.
- **The mark** is 12 fixed bytes in the program, and one that says that the shell is open. Only a program that
  starts a shell has them. `auris ota sign` looks for them in the whole image, whatever the kind is.
- **`auris build` and `auris flash` say** that a program has an open shell, and warn if it is also signed for
  signed start. They do not refuse it. So **until step 4, a signed program can have an open shell:** whoever
  makes a device with `auris flash` has to heed the warning. In Nano nothing else looks, because
  `auris ota sign` never works there. The build report itself does not name the shell yet.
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
and the second one also erases slot B and all settings. The first one also tests step 3, needs nobody at the
board, and leaves the example `apps` on it.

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
- **The build report does not name the shell and its apps yet.** `auris build` only says that there is a shell.

What every mistake gets as its message is in `crates/auris/tests/mistakes_shell`, one file for each.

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

Today `auris` makes only one kind of build, so `--release` is new. It is needed beside `auris ota sign`,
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
- `commands` starts with only Look. Control, pins, settings and files have to be named.
- With `"off"`, the release has no code of the shell.
- A build carries a mark that says which kind it is. `auris ota sign --no-build` and `--file` refuse a
  development build that has the shell.

### Signing in

The parts are there already: `auris ota key` makes keys, and the check of updates is ECDSA with P-256.
Nothing new is invented, and no password is stored on the device.

```bash
auris ota key lamp-shell --id 2
```

```rust
const ACCESS: shell::Access = shell::Access {
    product: env!("CARGO_PKG_NAME"),
    keys: &[(2, *include_bytes!("../lamp-shell.pub"))],
};
```

The device holds only the public key. The private one stays on the developer's computer. For the person, the
shell feels the same: `auris shell` finds the key and signs by itself.

1. The computer opens a session. The device answers with 32 new random bytes and its own address.
2. The computer signs them. Only then does the device say which commands it has.
3. **Every command is signed too,** together with those bytes and its number. So a recorded command is worth
   nothing later or on another device, and nobody on the cable can slip one in or change one.

- **Its own key, not the one for updates.** Both are made and kept in the same way. But the key for updates can
  replace the program on every device, so few people should have it. A key for the shell can go to a person
  who repairs devices. Each person can have their own, by its ID.
- **A signature for the shell can never pass as one for an update.** What is signed starts with a fixed text
  that no manifest starts with.
- **Taking a key away** needs an update without it. Until a device has that update, the key works there.
- **Wrong signatures** cost the device 0.16 s each. It rests for a second after each, as for updates. A right
  one costs the same 0.16 s, so each command answers a little later.
- **A session ends** at a restart, or after five minutes without a command.
- **Random bytes need a noise source** on this chip, the radio or the ADC. Without one, the device refuses the
  session. Step 4 has to show that this gets along with a program that uses the ADC.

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
| Look | `help`, `version`, `uptime`, `threads`, `crashes` | Nothing. `auris::info` and `auris::crash_record` are there |
| Control | `restart`, `priority <thread> <1 to 30>` | A small call in the kernel that finds a thread by its number |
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
| 18 | Run | The session, then the line as it was typed, up to 120 bytes. In a release, also the signature, 64 bytes |
| 19 | Sign in | The ID of the key, then the signature. Only in a release |

| Kind | From the device | Holds |
|---|---|---|
| 144 | Opened | The session, the version, whether it is on trial, the number of commands, and the name. In a release, the address and the random bytes to sign in place of the number |
| 145 | Command | Its app if it has one, name, arguments and help |
| 146 | Output | Its place in the output, 2 bytes, then up to 113 bytes of text |
| 147 | Ended | Whether it worked, how much output there was, and the reason if it did not |
| 148 | Refused | Why it did not run |
| 149 | Signed in | How many commands there are |
| 150 | Started | Nothing. The command runs from now on |

The comments in `crates/shell/src/message.rs` give each byte of the kinds 16 to 18, 144 to 148 and 150.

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
  report says that the program has a shell, whether it is open or signed, and which groups and apps it has.
- **Never reachable,** whatever else is allowed: pairing keys, the secret of the label code, fuses, the
  bootloader, the slot choice, and raw memory and flash. The PRD says that the device never sends the label
  code, and raw memory could show that and every other secret.
- **What a program's own command does is up to the program.** It can do whatever the program can.
- **On the computer,** `auris shell` drops codes from the device that would move the cursor, rename the window
  or type something. `auris monitor --screen` already does.

## Size

Measured in the build and in the emulator, in the profile `micro`. On the ESP32, only
[step 2 was measured](../benchmarks/shell-esp32.txt), and its stack was as deep as in the emulator. The rows
[further down](#still-to-come) are goals. Step 4 corrects them.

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
320 bytes are left, so step 4 will need a new goal there.

A command of a program comes on top: its own code, its name and its help. The four of `shell-test` take 1,792 bytes
of flash together, with the text formatting that they bring.

### Still to come

| Still to come | Goal |
|---|---|
| Flash for signing in | About 44 KB, as measured for the check of updates in `hello`. Beside updates or pairing, much less, because they use the same code |
| Stack of the shell | 4 KiB in development. Up to 16 KiB in a signed release, as for updates, because the check needs it. None of its own beside updates |
| Settings, files | Counted by themselves, without the store and the file system |

In the emulator, all three steps work in Micro, both sizes of Lite, and Nano. Nano has no updates over the cable, but
the shell does not need them.

## Steps

| Step | Work | Done when |
|---|---|---|
| 1, built | `crates/link`, the one reader, and `help`, `version` and `threads` | Size and stack are measured on the ESP32. `scripts/update_test.sh` still passes in the emulator and on the ESP32. Without the feature, `hello` is the same to the byte |
| 2, built | `auris shell`, the plain prompt, and all of Look and Control | Tests lose, damage, double and cut frames at every place, and no command runs twice. Random bytes run none. Both ways in work on the ESP32 beside a program that always prints |
| 3, built, not run on the ESP32 | `#[auris::command]`, apps with their own commands, `--app`, an example with two apps, and the documentation | Each mistake in a program has a tested message. Two apps with a command of the same name each run their own on the ESP32, and `--app` shows only one of them |
| 4 | Release builds, the question about `release`, and signing in | No release has an open shell, whichever command made it. Recorded, changed, repeated and foreign signatures run nothing, and neither does one made for an update. Works on the ESP32 |
| 5 | Pins | A test tries every pin of a board file, and none can be changed |
| 6 | Settings | The update and the shell use the store in one program, with a power cut at every write and erase. No command reaches a pairing key |
| 7 | Files | Each command works on a volume in RAM and one in flash |

Until step 4 is done, `auris ota sign` refuses every program that has the shell. This works since step 1.
`auris flash` still writes such a program, because that is what development needs. If it is signed for signed
start, `auris build` and `auris flash` warn.

Step 7 waits for step 5 of the storage proposal, which brings files into the `auris` package. Settings need
the typed names from there too.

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
