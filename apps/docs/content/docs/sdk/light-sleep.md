---
description: Let the device sleep by itself while all threads wait, and keep it awake with a wake lock.
branch: phase/5-packages-and-power
code: [crates/auris/src/sleep/device.rs, crates/sleep/src/light.rs, crates/sleep/src/locks.rs, ports/esp32/start/src/light.rs, examples/esp32/light-sleep-test/src/main.rs]
---

# Light sleep

A program waits most of the time: for a button, for the next measurement, for a second to pass. With light sleep, the device sleeps in those pauses by itself. **The program stays as it is.** It goes on where it was, with all its data, and its waits end when they should.

> It works on the ESP32, on a board with nothing wired to it, with [these results](../../../../../benchmarks/sleep-esp32.txt). Nobody has measured the current. [What is tested](#what-is-tested) has the details.

It is on when `auris.toml` has this table:

```toml
[services.sleep]
mode = "light"
```

For a device that has nothing to do for minutes or hours, there is [deep sleep](sleep.md). After that, the program starts from its top. Or let it sleep light through its waits [after a time without use](sleep-schedules.md).

## A program

```rust
use auris::{Deadline, Duration, ThreadCx, println, sleep, wiring::ButtonEvent};

auris::board!();

#[auris::main(priority = 5, stack = 4096)]
fn panel(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    loop {
        // The device sleeps here until somebody presses the button.
        if board.start.next(&cx, Deadline::NEVER) != Ok(ButtonEvent::Pressed) {
            continue;
        }
        let _awake = sleep::stay_awake("work", Duration::from_millis(10_000));
        for round in 1..=3 {
            println!("round {round}");
            cx.sleep(Duration::from_millis(1000));
        }
    }
}
```

The thread that takes the board has to do that at the start, because the board brings the settings.

## When it sleeps

The device sleeps when all threads wait, nothing [keeps it awake](#what-keeps-it-awake), and the next deadline is at least a few milliseconds away.

| What wakes it | |
|---|---|
| The next deadline of any thread | A `cx.sleep`, or a wait with a time limit. The chip wakes a little before it |
| A button | On every pin, and any number of them. It needs no `wake = true` |
| Something on the cable | If the program has [the shell](shell.md) or takes [updates](../ota/cable.md). **What is sent before the chip is awake gets lost.** `auris` asks again by itself. In another terminal, press Enter twice |

It sleeps for at most 10 seconds at a time, because it then counts its clock anew. A program with a [supervisor](supervisor.md) wakes at least once each second. The threads notice neither.

**Short waits keep it awake.** A thread that calls `poll` of its buttons every 5 ms leaves almost no time to sleep. Give each button a thread that calls [`next`](devices.md#buttons), or wait for longer.

## Is the clock right?

The clock of the system stands still in light sleep. A second, slower clock goes on, and after each sleep the first one is moved on by the time that passed there. That happens before any thread runs, so time never goes back.

The slow clock changes with the temperature. It is counted against the crystal every 10 seconds. On the ESP32, the clock of the device was less than 0.1 seconds off after 10 minutes, compared with the computer. In the first seconds it was worse, about 0.3 %, because the chip was still warm.

**A deadline can be late.** The chip needs time to wake. Auris measures how long that takes and wakes it that much earlier. It begins with 3 ms and learns with each sleep. On the ESP32 it came down to 1.9 ms, and no deadline was more than 0.02 ms late by its own clock. By another clock, a wait is also as wrong as the clock of the device is. If it was late all the same, `auris inspect power` shows the longest delay.

## What keeps it awake

| | For how long |
|---|---|
| `sleep::stay_awake` | Until its result goes away |
| I2C, SPI and 1-Wire | During a transfer |
| Pulse capture | During a measurement |
| A UART port of the board | As long as the program has it and it receives. What comes in light sleep would be lost. A port that only sends, until its last byte is out |
| A PWM output | As long as its duty is above 0. Its clock stops in light sleep |
| A write to flash | Until it is done |
| Something that came over the cable | 30 seconds |
| A command of the shell | Until it ends, and 30 seconds after that. If it runs for more than 30 seconds, the device prints the same warning as for [a wake lock](#wake-locks), with the name `command` |
| An update | 30 seconds after its last message, and until its restart |
| The radio | As long as it is on |

These also keep the device from [deep sleep](sleep.md#what-keeps-it-awake), except a UART port that only waits, and PWM. A version [on trial](../ota/trial.md) sleeps too: light sleep needs no new start, so it does not end the trial.

**So a program with an open UART port that receives never sleeps light.** Drop the port when you do not need it, and make it again later. `auris inspect power` shows `uart` or `pwm` meanwhile.

Text that is still being sent goes out before the device sleeps. With [the log](log.md), the device sleeps for at most 20 ms at a time, because the thread of the log looks for messages that often.

**Other hardware of the chip stands still in light sleep.** If you use a timer or another part of the chip with code of your own, hold a wake lock while it runs. A pin that watches for edges with such code keeps the device awake, because sleep would miss them.

## Wake locks

```rust
let _awake = sleep::stay_awake("calibration", Duration::from_millis(120_000));
calibrate(&cx);
```

It ends when the variable goes away, also if the function returns early. Give it a name such as `_awake`: with a plain `_`, it would end at once. Several can be held at the same time.

The second value is the time that the work should not exceed. **After it, the lock still holds,** because sleep would cut into the work. The device prints a warning once, with the name. It does that in each mode. With `mode = "deep"`, that is when the device or the program next tries to sleep:

```text
the wake lock calibration is held for more than its 120000 ms, and the device cannot sleep
```

So a mistake in a program can empty a battery, and this line is the way to find it.

## Outputs

Outputs stay as they are in light sleep, with `in_sleep` and without. Otherwise a light would flicker in each pause. `sleep::deep` and `sleep::off` still switch them off.

## Ask the device

[`auris inspect power`](../cli/power.md) shows how much the device sleeps, how late a deadline was at most, and which locks are held.

## What it takes

Two small programs in Micro, which differ only in the table. By the build report, light sleep takes 4,944 bytes more of flash, 152 of them also in instruction memory, and 260 bytes more of data memory. The first use of `stay_awake` and of `next` adds a little more. It needs no stack of its own.

A program without the table holds nothing of it.

## What is tested

| | |
|---|---|
| The rules for deadlines, the clock, the margin and the locks | Tests on the computer |
| 60 waits of different lengths, the clock against the slow clock, locks, the warning, a command that takes too long, an interrupt in the middle of a sleep, the supervisor, a trial, and `auris inspect power` | In the emulator, with waiting in place of sleep. The clock stands still there too |
| The same with real sleep, the clock against that of the computer for 10 minutes, a button, waking over the cable, a thread that does not check in, and a system that hangs | On the ESP32, with `scripts/light_sleep_test.sh board`. A resistor inside the chip plays the button |
| **A whole night, another chip, warm and cold places** | **Not tested** |
| Current | Not measured. It needs a meter |

The [reference](reference/sleep.md) has every call.
