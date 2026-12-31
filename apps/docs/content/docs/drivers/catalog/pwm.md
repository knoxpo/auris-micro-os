---
description: Connect and use an output that is on for a part of each period, for a fan or a servo.
branch: main
code:
  - crates/auris/src/wiring/pwm.rs
  - tools/board/src/drivers.rs
---

# PWM output

An output that is on for a part of each period. That sets the speed of a fan or the angle of a servo. For an LED, use [a light with a brightness](pwm-led.md). **Nothing here makes it safe to connect a heater, or a motor that can hurt somebody.**

|  |  |
|---|---|
| Package | `auris-pwm` |
| In the program | [`PwmOutput`](../reference/devices/pwm.md) |
| Connected by | One output pin |
| How many | 8 outputs, with 4 different frequencies |

## 1. Install

**There is nothing to install.** `auris-pwm` comes with Auris, so every project of `auris new` has it. The entry in the board file switches it on, and a program without such an entry does not carry its code. `auris add auris-pwm` is not needed.

## 2. Connect

| The part | The ESP32 |
|---|---|
| The control line of the fan or the servo | GPIO25 |
| GND of the part and of its power supply | GND |

The part needs its own power supply. A pin only gives the signal, with 3.3 V. Put 10 kOhm from the pin to the level that means off, so that the part stays off while the chip resets.

## 3. Configure

Add this to the board file of your project, which is the one in `boards/`:

```toml
[devices.fan]
driver = "auris-pwm"
bind = { output = 25 }
frequency_hz = 25000
```

| Setting | Values | Without it |
|---|---|---|
| `frequency_hz` | 10 to 40,000. The datasheet of the part has it, such as 50 for most servos | Is an error |
| `active_low` | `true`: on means low | `false` |

Then check it. This needs no board:

```bash
auris board check
```

## 4. Use it

A whole `src/main.rs`:

```rust
#![no_std]
#![no_main]

use auris::{Duration, ThreadCx, embedded_hal::pwm::SetDutyCycle};

auris::board!();

#[auris::main(priority = 5, stack = 4096)]
fn main(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    loop {
        for percent in [0, 40, 100] {
            let Ok(()) = board.fan.set_duty_cycle_percent(percent);
            cx.sleep(Duration::from_millis(2000));
        }
    }
}
```

```bash
auris flash --monitor
```

The fan stops, runs at 40 % and then at full speed. A new value counts from the next period on. [PWM](../../sdk/devices.md#pwm) says what each pin does during a restart.

## If it does not work

| What you see | What to look at |
|---|---|
| On and off are swapped | `active_low` |
| A servo trembles or does not move | `frequency_hz`, or its power supply is too weak |
| `HW-010` | More than 8 outputs or 4 frequencies |
| `HW-001` | The pin is only an input, such as 34 to 39 |
| `HW-003` | Another device or the console has this pin already |

## Before you rely on it

**This driver was not tried with a real part yet.** [Testing](../testing/index.md#how-the-drivers-were-tested) says what was tested.
