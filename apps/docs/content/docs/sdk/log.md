---
description: Log messages with a level and a time, whose texts stay on the computer, and how they compare with println!.
branch: phase/5-packages-and-power
code:
  - crates/auris/src/log.rs
  - crates/macros/src/log.rs
  - crates/log/src/lib.rs
  - ports/esp32/start/src/log.rs
  - tools/cli/src/log.rs
  - examples/esp32/log-test/src/test.rs
  - scripts/log_test.sh
---

# The log

A log message is short on the cable. The device sends a number and the values, and [`auris monitor`](../cli/monitor.md#log-messages) puts them into the text, which stays on your computer:

```text
    1.204117  warn   tank 2 is at 61 C  (src/main.rs:31)
```

**This is a first version, and it is only proposed.** Names can still change. [The proposal](../../../../../proposals/compact-log.md) has the reasons and the open questions. It works in Espressif's emulator in all four profiles, and in `micro` [on the ESP32](../../../../../benchmarks/log-and-update-points-esp32.txt).

`println!` stays as it is, and a program can use both.

## Add it to a program

Turn on the feature `log` of `auris` in `Cargo.toml`, and give the log a thread:

```rust
use auris::{Duration, ThreadCx, log};

#[auris::thread(priority = 2, stack = log::STACK)]
fn logs(cx: ThreadCx) -> ! {
    log::over_cable(cx)
}

#[auris::main(priority = 5, stack = 4096, threads = [logs])]
fn main(cx: ThreadCx) -> ! {
    let (tank, degrees) = (2u8, 61i32);
    loop {
        log::warn!("tank {} is at {} C", tank, degrees);
        cx.sleep(Duration::from_millis(1000));
    }
}
```

Then `auris flash --monitor` shows the messages. If the thread is missing, `auris build` warns.

## What a message takes

| Part | Allowed |
|---|---|
| Values | Whole numbers up to 64 bits, `bool`, `f32`, and `&'static str`. At most 6 |
| In the text | `{}`, a name such as `{degrees}`, `{:x}` and `{:#x}` for whole numbers, `{:.2}` for an `f32` |
| Levels | `error!`, `warn!`, `info!` and `debug!` |

Anything else does not compile, also a pattern that does not fit the type of its value. The message says why. A text that is too long for the message is cut, and ends with `…`.

At the start, `debug!` is off. `log::set_level(Level::Debug)` turns it on while the program runs.

**Never log a pairing key or something about a person.** The compiler refuses arrays, slices and texts that were made while the program runs, so most mistakes do not get far. But it cannot know what a single number means.

## Nothing waits, and nothing gets lost in secret

A message goes into a buffer of 1 KiB, and the thread sends it later. If there is no room, the message is dropped, and `auris monitor` shows how many are missing:

```text
--- 13 log messages were lost here ---
```

It shows the same if messages got lost on the cable.

If the program panics, or the supervisor stops it, the messages that still wait are sent before the report. That also holds for a panic at the start of `main`, before the thread of the log has run. If the memory of the log itself is damaged, nonsense can come before the report, but the report and the crash record are right. After a power cut, the reset button or `restart` in the shell, they are gone, and nobody counts them.

An interrupt handler can log, but no `f32`. It must not log if it can run while flash is written.

## Log or println!

| | Log | `println!` |
|---|---|---|
| Any serial terminal | Shows odd characters | Shows the text |
| If the cable is behind | Goes on at once, and may drop the message | Waits |
| Time, level, file and line | In each message | Only if you print them |
| Flash | About 3.8 KB once, then 25 bytes for a message | About 62 bytes for a message |
| Data memory | 3.1 KB, with the stack of the thread | Nothing more |
| Stack of each thread that writes | About 400 bytes | About 200 bytes |

So a small program with a few messages is better off with `println!`. The sizes are from a build for `micro`, on average of 20 messages. [All numbers](../../../../../benchmarks/compact-log-emulator.txt)

On the ESP32, a message with two numbers takes 3.8 µs. `println!` takes 8.5 µs for the same text, if the cable is not behind.

A program with the [shell](shell.md) or [updates](../ota/cable.md) can have the log too, each with its own thread, also in a [release](shell.md#in-a-release). While `auris shell` or `auris ota install` has the cable, nobody sees the log messages.

[Log reference](reference/log.md) has every call.
