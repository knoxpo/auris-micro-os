# Proposal: a shell on the device

Status: proposed on 28 December 2026. Nothing of this is built. Agreed so far: it can be reached with
`auris shell` and with any serial terminal, it may also change things, and it is off unless a program
turns it on. [Three decisions](#still-open) are open.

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

This page names code of phase 4, which is not in this branch yet: `crates/ota-link`, `auris::update`, the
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

- `auris shell` asks the device for its commands, so Tab and `help` also know those of the program.
- Opening the shell does not restart the board. `auris ota install` does the same today.
- **The plain prompt appears only after somebody presses Enter.** So a program with the shell prints
  what it printed before, and `auris monitor --until` still works.
- One program on the computer has the port at a time, as now. So the shell and `auris monitor` do not
  run side by side, but the shell shows what the program prints too.

With `auris shell "<command>"`, the exit codes are those of the other commands: 0 if it worked, 1 if the
device said no, 2 for a command or an argument that does not exist, and 3 if no shell answers.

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
    shell::over_cable(cx, &shell::commands![level])
}
```

Add `console` to the `threads` of `#[auris::main]`.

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
  for the `auris` package.

**The priority is a choice.** At 2, the shell disturbs nothing, but a more urgent thread that never
rests also keeps the shell from answering. To look for such a thread, give the shell a higher priority.

With updates in the same program, there is one thread for both:

```rust
#[auris::thread(priority = 3, stack = update::STACK)]
fn cable(cx: ThreadCx) -> ! {
    update::with_shell(cx, &PRODUCT, || Ok(()), &shell::commands![level])
}
```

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
| 18 | Run | The session, then the line as it was typed, up to 120 bytes |

| Kind | From the device | Holds |
|---|---|---|
| 144 | Opened | The session, version, name, and how many commands there are |
| 145 | Command | Name, arguments and help |
| 146 | Output | Its place in the output, 2 bytes, then up to 113 bytes of text |
| 147 | Ended | Whether it worked, how much output there was, and the reason if it did not |
| 148 | Refused | Why it did not run |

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
- **There is no password.** Whoever has the cable can use the shell.
  - Without secure boot, that gives nothing new: they can already replace the whole program.
  - **With secure boot, the shell can be a way in that would otherwise be closed.** A product then leaves
    it out, or accepts that.
- **Off by default.** Without the feature, a program has to stay the same to the byte. With it, the build
  report says that the program has a shell and which groups of commands.
- **Never reachable,** whatever else is allowed: pairing keys, the secret of the label code, fuses, the
  bootloader, the slot choice, and raw memory and flash. The PRD says that the device never sends the label
  code, and raw memory could show that and every other secret.
- **What a program's own command does is up to the program.** It can do whatever the program can.
- **On the computer,** `auris shell` drops codes from the device that would move the cursor, rename the window
  or type something. `auris monitor --screen` already does.

## Size

These are goals. **Nothing has been measured.** Step 1 measures them, and corrects this table.

| | Goal |
|---|---|
| Flash for the core, with Look and Control | At most 8 KiB |
| Stack of the shell | 4 KiB. None of its own beside updates, which have 16 KiB |
| Other RAM | At most 1 KiB, with the line, the frame and the last result |
| Settings, files | Counted by themselves, without the store and the file system |

The shell should work in Micro, Lite and Nano. Nano has no updates over the cable, but the shell does not
need them.

## Steps

| Step | Work | Done when |
|---|---|---|
| 1 | `crates/link`, the one reader, and `help`, `version` and `threads` | Size and stack are measured on the ESP32. `scripts/update_test.sh` still passes in the emulator and on the ESP32. Without the feature, `hello` is the same to the byte |
| 2 | `auris shell`, the plain prompt, and all of Look and Control | Tests lose, damage, double and cut frames at every place, and no command runs twice. Random bytes run none. Both ways in work on the ESP32 beside a program that always prints |
| 3 | `#[auris::command]`, an example and the documentation | Each mistake in a program has a tested message |
| 4 | Pins | A test tries every pin of a board file, and none can be changed |
| 5 | Settings | The update and the shell use the store in one program, with a power cut at every write and erase. No command reaches a pairing key |
| 6 | Files | Each command works on a volume in RAM and one in flash |

Step 6 waits for step 5 of the storage proposal, which brings files into the `auris` package. Settings need
the typed names from there too.

After step 2, `auris inspect tasks` from the PRD can use the same messages. It waits today because a
running program cannot say which threads it has. It would work only with programs that have the shell.

## Not in the first version

- Moving files between the computer and the device
- Several commands in one line, variables and scripts on the device
- Passwords, roles, and the shell over Bluetooth
- A serial terminal with history and Tab on the device

## Still open

1. **Which phase?** Recommended: phase 5, after phase 4 is in `main`. The shell needs the frames, the update
   thread and the decorators of phase 4, and that phase should not wait for it.
2. **May `pin` change a pin that a device uses, if somebody insists?** Recommended: no. A command of the
   program does it better. A way to force it can come later, but is hard to take away again.
3. **An item in the PRD.** It has no shell yet. Recommended: add one, so that the shell has a number and a
   "done when" like everything else.
