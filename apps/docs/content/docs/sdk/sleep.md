---
description: Send the device to deep sleep, wake it by time or by a button, and keep some data.
branch: main
code: [crates/auris/src/sleep/mod.rs, crates/auris/src/sleep/device.rs, crates/sleep/src/lib.rs, tools/board/src/sleep.rs, examples/esp32/sleep-test/src/main.rs]
---

# Deep sleep

A device that measures every 15 minutes has nothing to do in between. In deep sleep almost the whole chip is off. A clock wakes it, or a button.

**Waking up is a new start.** The program begins at its top, and its variables are gone. Only what it marked as kept is still there. A device that has to answer a button at once, or that only pauses for seconds, uses [light sleep](light-sleep.md).

> It works on the ESP32, on a board with nothing wired to it, with [these results](../../../../../benchmarks/sleep-esp32.txt). No finger has pressed a button there, and nobody has measured the current. [What is tested](#what-is-tested) has the details.

It is on when `auris.toml` has this table:

```toml
[services.sleep]
mode = "deep"
wake_every = "15min"            # from 1s to 30d, with s, min, h or d
```

## A program

```rust
use auris::{Duration, ThreadCx, println, sleep::{self, Kept, Wake}};

auris::board!();

#[auris::kept]
static COUNT: Kept<u32> = Kept::new();

#[auris::main(priority = 5, stack = 4096)]
fn sensor(cx: ThreadCx) -> ! {
    let _board = board::Board::take().expect("only this thread takes the board");
    let count = COUNT.get(&cx).unwrap_or(0) + 1;
    COUNT.set(&cx, &count);
    match sleep::woken() {
        Some(Wake::Time) => println!("wake-up {count}, by time"),
        Some(why) => println!("wake-up {count}: {why:?}"),
        None => println!("a new start"),
    }
    loop {
        let Err(why) = sleep::now(&cx);
        println!("still awake: {why:?}");
        cx.sleep(Duration::from_millis(1000));
    }
}
```

[`auris inspect power`](../cli/power.md) says what woke the device and what keeps it awake, if you ask while it is awake.

`sleep::now` comes back only if something keeps the device awake. So the loop at the end belongs to every program that sleeps. The thread that sleeps has to take the board first, because the board brings the settings.

Threads do not get a warning. Whatever they are doing ends. If one of them must finish, let the thread that sleeps wait for it.

## What wakes it

| | How |
|---|---|
| Every so often | `wake_every` in `auris.toml` |
| Once, after some time | `sleep::wake_in(...)` before `sleep::now` |
| At a time of day | [`wake_at`](sleep-schedules.md) in `auris.toml` |
| A button | `wake = true` in [the board file](../boards/board-files.md) |

**The work does not push the steps away.** With 15 minutes and 2 minutes of work, the device sleeps 13. A step that comes while it still works is left out. `sleep::missed()` counts those. It also counts a step in which the program restarted before the device slept again.

A button has to be on one of these pins: 4, 13, 14, 25 to 27, 32 to 36 or 39. **Wire buttons to 3.3 V if you have several.** Any number of those can wake the chip, but only two to ground, or one to ground beside others to 3.3 V. `auris build` checks this.

## What keeps it awake

| `sleep::now` says | Why |
|---|---|
| `Trial` | [A new version is on trial](../ota/trial.md). The bootloader would take a wake-up for a failed start and go back |
| `Update` | An update sent something in the last 30 seconds, or waits for its restart |
| `Flash` | Another thread is in the middle of a write |
| `Pressed` | A button that wakes the device is pressed. It would wake again at once |
| `Radio` | The radio is on |
| `NoWakeUp` | Nothing would ever wake it |
| `NoTime` | [Nothing but a time of day](sleep-schedules.md#if-the-time-is-not-known) would wake it, and the device does not know the time. With a button that wakes it, or with `wake_every`, it sleeps |
| `Lock` | A [wake lock](light-sleep.md#wake-locks) is held, and this is its name. `cable` means that something came over the cable in the last 30 seconds, `command` that a command of the shell runs, and `i2c`, `spi`, `1-wire` and `pulse` that a transfer or a measurement goes on. `uart` means that the last bytes are still being sent. If a lock is held for longer than its time, the device also prints a warning, once |
| `Emulator` | The emulator cannot sleep |

So a sensor that is awake for 2 seconds stays awake a little longer once, after an update. The supervisor goes on watching all threads meanwhile.

One change to flash can take several writes, and the device can sleep between two of them. For the data, that is the same as a power cut. The settings and the updates of Auris are made for that. If you write to flash yourself, finish before you sleep.

## Data that stays

A static with `#[auris::kept]` survives deep sleep and a restart. It can be a number, a `bool`, an array, or a struct of those:

```rust
#[derive(Clone, Copy, Kept)]
struct Best {
    level: u16,
    at_wake_up: u32,
}

#[auris::kept]
static BEST: Kept<Best> = Kept::new();
```

- `get` gives `None` after power on, after an update, and if the memory was damaged. So a program always says what it does then.
- `set` writes a second copy first. A restart in the middle leaves the old value.
- There are 4,096 bytes for all of them. Each value takes two copies, with 16 bytes more in each. `auris build` shows the sum, and refuses more.
- **It is not storage.** An empty battery takes all of it.

## Outputs

An output goes off before the device sleeps, and stays off until the program takes the board again. A pin that has to stay as it is, such as the switch of a sensor's supply, gets this in the board file:

```toml
[devices.sensor_supply]
driver = "auris-gpio-led"
bind = { output = 25 }
in_sleep = "keep"
```

That works on pins 4, 13, 14, 25 to 27, 32 and 33. **What needs a level to be off needs a resistor on the board as well.** While the chip starts after power on, its pins are free, with sleep and without.

## Off

`sleep::off(&cx)` is for storage and transport. No time and no button brings the device back, only the reset pin or the power. An output goes off, also one with `in_sleep = "keep"`. If the program has not taken the board since a wake-up, the device lets go of such a pin, and a resistor on the board decides its level. The same things keep it awake, except for `NoWakeUp` and `Pressed`.

## How fast it starts

The bootloader runs its clock faster after a wake-up and prints nothing. It leaves out **no check**: the whole program is hashed at every wake-up, and with [signed start](../ota/signed-start.md) its signature is checked. So a large program takes longer. From the moment of the alarm to the first line of the program, on the ESP32 in Micro:

| Program | Time |
|---|---|
| 68 KB | 72 ms |
| 718 KB, almost the largest | 445 ms |

That is without signed start, whose time at a wake-up is not measured. A device that has to answer sooner uses [light sleep](light-sleep.md).

## How exact the time is

In deep sleep only the slow clock inside the chip counts. Auris counts it against the crystal right before each sleep. **It then runs a little faster while the chip sleeps, so the device woke 0.3 to 0.6 % too early** on our board: 5 seconds took 4.97, and a minute took 59.8. Another chip or another temperature can give other numbers. This error adds up. [The time of day](clock.md#how-exact-it-is) has what that means for a clock.

## What is tested

| | |
|---|---|
| The rules for steps, kept data, pins and settings | Tests on the computer. Each byte of a kept value was damaged once |
| A wake-up by time, the kept data, a missed step, a trial, an update, a write to flash, and a program that is damaged while the device sleeps | In the emulator, with a restart in place of sleep |
| Signed start at a wake-up: a signature that was damaged while the device sleeps, with a checksum that fits, does not start | In the emulator, with a restart in place of sleep: `scripts/sleep_test.sh emulator signed` |
| The first steps above with real sleep, 200 wake-ups in a row, both levels of a wake-up pin, an output that still has its level after waking, off, and coming back by the reset line | On the ESP32, with `scripts/sleep_test.sh board`. A resistor inside the chip plays the button |
| `auris flash` while the device sleeps | On the ESP32. It worked each time. In an earlier run it sometimes needed its second try, which it makes by itself |
| A finger on the BOOT button, in light sleep | On the ESP32, one press woke it |
| **A finger on a button in deep sleep, a very short press, the level of an output during sleep, a whole night, signed start at a wake-up on the ESP32, random numbers after a wake-up** | **Not tested** |
| Current | Not measured. It needs a meter |

A device can also sleep [by itself](sleep-schedules.md), after a time without use or at a time of day. The [reference](reference/sleep.md) has every call.
