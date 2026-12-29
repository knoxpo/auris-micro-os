# Proposal: a compact log

Status: proposed and agreed on 29 December 2026, with the [three answers](#questions-and-answers) at the end. A first version
is built, and the numbers below are from it. [What is built](#built-so-far) says how far it is.

Today a program prints with `println!`. That is easy to read in any terminal, but it has three costs. Each text
takes room in flash. Each value is turned into text on the device. And the thread waits as soon as the send
buffer of the chip is full, which holds 126 bytes.

With the compact log, the texts stay on the computer. The device sends a number and the values:

```rust
auris::log::warn!("tank {} is at {} C", tank, degrees);
```

```
$ auris monitor
    1.204117  warn   tank 2 is at 61 C  (src/main.rs:31)
```

`println!` stays as it is, and both can be in one program.

## What a program writes

Turn on the feature `log` of the `auris` package, and give the log a thread. The shell and updates do the same:

```rust
use auris::{ThreadCx, log};

#[auris::thread(priority = 2, stack = log::STACK)]
fn logs(cx: ThreadCx) -> ! {
    log::over_cable(cx)
}
```

Then any thread or interrupt handler can write a message.

- **Values** are whole numbers up to 64 bits, `bool`, `f32`, and texts that are fixed in the program. At most 6 in
  one message.
- **In the text**, a value is `{}` or a name such as `{degrees}`. Whole numbers can also be `{:x}` or `{:#x}`,
  and an `f32` can be `{:.2}`. Nothing else is taken, and no pattern for a value of another type.
- **A mistake does not compile:** too few or too many values, a pattern that the log does not know or that
  does not fit the type of its value, or a line break in the text.

### What cannot go in

No pairing key and no user data belong in a log. The compiler helps with that: an array, a slice, a `String`, a
text that was made while the program runs, and a number of 128 bits are all refused. So a key does not get in by
mistake. **It is no full protection.** A program can still log one number that says something about a person. The
page about the log says so. No part of Auris itself writes to the log in this version.

## Levels

`error`, `warn`, `info` and `debug`. At the start, the device sends all but `debug`. `log::set_level` changes that
while the program runs. A message below the level is not sent, and does not count as lost.

Messages below the level still take their code in flash. Leaving them out of a build can come later.

## The way of a message

1. The macro puts the text, the level, the file and the line into a part of the program file that no device gets.
   The place in there is the number of the message.
2. On the device, the message goes into a buffer of 1 KiB in RAM, with its time and a running number.
3. The thread of the log takes messages out, puts them into a frame, and sends it.
4. `auris monitor` finds the frames between the text, and puts the message together.

The frames are those of updates and of the shell, from `crates/link`, with a checksum. The kinds are 176 and 177,
which nobody else uses. An `auris` that does not know them shows them as odd characters, or drops them.

| Kind | Holds |
|---|---|
| 176, state | The build ID, 8 bytes. The number of the next message, 4 bytes. 1 byte that is 1 right after the start |
| 177, messages | One or more messages, as many as fit |

| Bytes of a message | Hold |
|---|---|
| 1 | How many bytes follow |
| 2 | The running number of the message |
| 2 | The number of the text |
| 6 | Microseconds since the start. This lasts for almost 9 years |
| 1 to 9 for each number | Its type and length in one byte, then the number without leading zeros |
| 2 and more for each text | Its type, its length, and the text. One that is too long is cut, and shown with `…` |

A state goes out at the start, then before a message if the last one is a second old, and wherever messages were
dropped. The number in a message has only 16 bits, so without that a gap of more than 32,767 could not be told.

So `auris monitor --no-reset` knows the build after a second at most. A program that logs nothing sends nothing
after its start.

## When the buffer is full

**A message that has no room is dropped, and counted.** Logging never waits. Each message gets a running number,
also a dropped one. So the computer sees a gap, wherever the message got lost: in the buffer or on the cable.
The buffer notes each gap with the whole number of the next message, so the count is right for any length.

```
--- 13 log messages were lost here ---
```

- If the last messages were dropped, nothing would come after the gap. So the device sends its state again.
- After a panic, the device switches its outputs off, keeps the crash record, sends what is still in the buffer,
  and prints the report. The same holds if the supervisor stops the program.
- That also works if the thread of the log has not run yet, such as in a panic at the start of `main`.
- A message leaves the buffer only when its frame is in the send buffer of the chip. So a panic at any moment
  loses none of them and sends none twice.
- If the buffer itself is damaged, the device stops after as many bytes as it can hold. The record and the report
  are still the right ones. What comes before the report can then be nonsense.
- **After any other reset, the rest of the buffer is gone, and nobody counts it.** That is a power cut, the
  reset button, the hardware watchdog, or `restart` in the shell.

## Time and interrupts

- The message is put together outside of any critical section. Only the copy into the buffer blocks interrupts, at
  most 75 bytes, with the reading of the clock. This code runs from RAM.
- An interrupt handler can log. It must not log an `f32`, because handlers have no floating point.
- A handler that runs while flash is written must not log. The code around a message is in flash. This is as with
  `println!`.
- The thread looks into the buffer every 20 ms. It has a low priority, so logging slows nothing that is urgent.
  If a busy thread keeps it away, the buffer fills up, and the gap shows.

## What `auris` shows

`auris build` writes the texts to `target/auris/log/<build ID>.txt`, if the program has any. The build ID is the
hash that crash records have too. The image also holds a hash of all texts, which `auris build` puts behind a mark
in it. So the build ID changes even if only a letter of one text did. Files of older builds stay there as they
were, so an older program on a board can still be read. `cargo clean` removes them.

`auris monitor` looks in `target` of the current folder and of all folders above it, and in `CARGO_TARGET_DIR`.
`auris flash --monitor` looks where it has built. For any other place, `--log-texts <PATH>` names them. Whoever
makes a release should keep the file with it.

| What happens | What `auris monitor` shows |
|---|---|
| The texts of this build are there | The message |
| There are none for this build | One line with the build ID and what to do. Then each message as numbers, such as `text 0x01a4: 2, 61` |
| The file belongs to another build | The same. **It never guesses:** the same number is another text in another build |
| The state has not come yet | The message waits until it comes, which is within a second if the program goes on logging |
| A frame is damaged | Its bytes, as they came. The gap shows how many messages that were |

- A message never breaks a line of `println!`. It waits for the end of that line, for 0.2 seconds at most.
- With `--json`, a message has `line` as every line does, and also `log` with its level, time, file and line.
- `--until`, `--save` and `--screen` see the finished message.
- **A plain serial terminal** shows `println!` as before, and between it the odd characters of the frames.
  So a program that is meant for a plain terminal should use `println!`.

`auris build` warns if a program has messages, but no thread that sends them.

## What it costs, against `println!`

[Measured](../benchmarks/compact-log-emulator.txt) with the profile `micro`. **The sizes are from the build. The
cycles are from [the ESP32](../benchmarks/log-and-update-points-esp32.txt).**

| | Compact log | `println!` |
|---|---|---|
| Flash for each message, on average of 20 | 25 bytes | 62 bytes |
| Flash once | 3.8 KB, 0.4 KB of it also in instruction memory | Nothing. Every program has it already |
| Data memory once | 3.1 KB: 2 KiB for the stack of the thread, 1 KiB for the buffer | Nothing |
| Cycles for a message with two numbers | 903, or 3.8 us | 2,031, or 8.5 us, if the send buffer is empty |
| If the cable is behind | The same, and the message is dropped and counted | The thread waits, 87 us for each byte |
| Stack that the writing thread needs | **432 bytes** | 240 bytes |
| On the cable, `tank 2 is at 61 C` | 26 bytes alone, 17 if seven go out together. Once a second, 24 more for the state | 18 bytes, without time, level and place |

- **A small program pays more flash and memory for the log.** It takes less flash than `println!` from about 105
  messages on. A thread also needs about 200 bytes more stack to log than to print.
- The gain is somewhere else: a thread never waits for the cable, an interrupt handler can write a message, and
  each message has its time in 6 bytes. Its level, file and line take none on the cable.
- A program without the feature stays the same to the byte. `hello` and `buttons` show that.

## Not in the first version

- Showing the log in `auris shell`, and one thread for the log, the shell and updates together
- Leaving a level out of a build, and levels for one module
- Keeping messages in flash. The 64 KiB for crash records and logs have room for it in Micro
- Log messages of the kernel and the drivers
- The log over Bluetooth
- Old files of texts that go away by themselves

## Built so far

| Part | Where |
|---|---|
| Values, messages and the buffer. It knows no chip, so its tests run on a computer | `crates/log` |
| The macros | `crates/macros/src/log.rs`, `auris::log` |
| The thread, the clock and the way out after a panic | `ports/esp32/start/src/log.rs` |
| Reading the texts from the program file | `tools/pack/src/log.rs`, also as `auris-pack log` |
| `auris monitor` | `tools/cli/src/log.rs` |
| A program that shows it, and a script | `examples/esp32/log-test`, `scripts/log_test.sh` |

## Questions and answers

The owner agreed to all three recommendations on 29 December 2026: the log has a thread of its own, texts of old
builds stay until `cargo clean`, and the level at the start is `info`, so debug messages are off.

1. **Is the feature right as a separate thread?** It costs a stack. The other way is one thread for everything on
   the cable, but then a program without the shell needs a second way anyway. I recommend to keep the thread, and
   to let the shell send the log later.
2. **Should texts of old builds go away?** They are a few KB for each build. I recommend to keep them.
3. **Is `info` the right level at the start?** I recommend it.
