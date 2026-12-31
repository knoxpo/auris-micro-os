---
description: Connect and use the measurement of pulses, for a remote control or the speed of a fan.
branch: main
code:
  - crates/auris/src/wiring/pulse.rs
  - tools/board/src/drivers.rs
---

# Pulse input

Measures how long a pin is high and low. That reads a remote control, the speed signal of a fan or the echo of a distance sensor. The hardware measures, so other threads change nothing.

|  |  |
|---|---|
| Package | `auris-pulse-input` |
| In the program | [`PulseInput`](../reference/devices/pulse.md) |
| Connected by | One input pin |
| How many | 2 |

## 1. Install

**There is nothing to install.** `auris-pulse-input` comes with Auris, so every project of `auris new` has it. The entry in the board file switches it on, and a program without such an entry does not carry its code. `auris add auris-pulse-input` is not needed.

## 2. Connect

| The part | The ESP32 |
|---|---|
| The output of the infrared receiver | GPIO27 |
| VCC | 3.3 V |
| GND | GND |

**A signal with 5 V needs two resistors in front of the pin,** which takes 3.3 V and no more.

## 3. Configure

Add this to the board file of your project, which is the one in `boards/`:

```toml
[devices.remote]
driver = "auris-pulse-input"
bind = { input = 27 }
pull = "up"
longest_us = 12000              # the longest level inside a signal
```

| Setting | Values | Without it |
|---|---|---|
| `pull` | `"up"`, `"down"` or `"none"` | `"none"` |
| `longest_us` | 10 to 98,000. A level that lasts longer ends the signal | 20,000 |

A smaller `longest_us` measures finer.

Then check it. This needs no board:

```bash
auris board check
```

## 4. Use it

A whole `src/main.rs`:

```rust
#![no_std]
#![no_main]

use auris::{Deadline, ThreadCx, println, wiring::Pulse};

auris::board!();

#[auris::main(priority = 5, stack = 4096)]
fn main(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    let mut buffer = [Pulse::default(); 100];
    loop {
        match board.remote.capture(&cx, &mut buffer, Deadline::NEVER) {
            Ok(pulses) => {
                println!("{} levels", pulses.len());
                for pulse in pulses {
                    println!("{} for {} us", pulse.high, pulse.us());
                }
            }
            Err(error) => println!("no signal: {error:?}"),
        }
    }
}
```

```bash
auris flash --monitor
```

Each press of the remote control prints its levels. For a signal that repeats, such as that of a fan, `measure` gives the average. Between two calls nothing is measured, so a program has to check the start and the length of what it gets.

## If it does not work

| What you see | What to look at |
|---|---|
| `TimedOut` | No signal came until the deadline, or it did not end |
| `TooLong` | More than 255 levels, or more than `buffer` holds |
| A signal comes in two parts | `longest_us` is shorter than a pause inside the signal |
| Very short pulses are missing | Below 1 us, they are taken for noise |
| `HW-010` | More than 2 pulse inputs |

## Before you rely on it

**This driver was not tried with a real part yet.** [Testing](../testing/index.md#how-the-drivers-were-tested) says what was tested.
