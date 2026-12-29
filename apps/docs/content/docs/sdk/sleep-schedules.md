---
description: Let the device sleep by itself after a time without use, wake at a time of day, and go off at night.
branch: phase/5-packages-and-power
code: [crates/auris/src/sleep/device.rs, crates/sleep/src/unused.rs, crates/clock/src/schedule.rs, tools/board/src/sleep.rs, ports/esp32/start/src/itself.rs, examples/esp32/schedule-test/src/main.rs]
---

# Sleep by itself

A device can go to sleep without a line in the program: when nobody used it for some time, or because it is night. `auris.toml` says when. The [light](light-sleep.md) and [deep](sleep.md) sleep behind it are the same as on the other pages.

> **It has not run on a real chip yet.** The emulator cannot sleep. There, waiting and a restart took the place of sleep. [What is tested](#what-is-tested) has the details.

## Four devices

| | `[services.sleep]` | Example |
|---|---|---|
| Measures every 15 minutes | `mode = "deep"`, `wake_every = "15min"` | `sleep-every` |
| Sleeps after 5 minutes without use | `mode = "light"`, `after = "5min"` | `sleep-after` |
| Goes off at 22:00 and comes on at 7:00 | `mode = "deep"`, `off_at = "22:00"`, `on_at = "07:00"` | `sleep-night` |
| Must not sleep while it works | A [wake lock](light-sleep.md#wake-locks) in the program | `stay-awake` |

The examples are in [`examples/esp32`](../../../../../examples/esp32).

## All settings

| Setting | Values | |
|---|---|---|
| `mode` | `"light"`, `"deep"` | How it sleeps. It has to be there |
| `after` | `"10s"` to `"24h"` | Sleeps after this time without use |
| `wake_every` | `"1s"` to `"30d"` | Wakes every so often |
| `wake_at` | Up to 8 times, such as `["06:00", "18:00"]` | Wakes at these times of day |
| `off_at`, `on_at` | A time of day each, always both | Goes off, and comes on |
| `off_mode` | `"light"`, `"deep"` | How it sleeps between those two. Without it, as `mode` says |

`wake_at` and `off_at` need [the time of day](clock.md) and a time zone:

```toml
[services.clock]
time_zone = "CET-1CEST,M3.5.0,M10.5.0/3"

[services.sleep]
mode = "light"
after = "5min"
off_at = "22:00"
on_at = "07:00"
off_mode = "deep"
```

In the mode `light`, `wake_every` and `wake_at` need `after`. Without it, the device sleeps only while all threads wait, and a thread that waits wakes it itself.

`auris build` refuses settings that cannot work, with the line and the reason: a device that nothing would wake, a time to wake while it should be off, or `off_at` without `on_at`.

## After a time without use

| Counts as use | |
|---|---|
| A button of the board file, pressed or held | By itself, as soon as a thread looks at it |
| Something that came over the cable, or an update | By itself |
| The start, and each wake-up | By itself |
| The time was set for the first time, or jumped | By itself |
| Anything else, such as a sensor that sees movement | When the program calls `sleep::used()` |

A [wake lock](light-sleep.md#wake-locks) is not use, but it holds the device awake. If the time runs out meanwhile, the device sleeps soon after the lock ends.

If something keeps the device awake, it says so once and tries again every second:

```text
it is time to sleep, but the button on GPIO 32 is pressed
```

**After light sleep, the program goes on where it was.** During this sleep the waits of the threads do not wake the device. A `cx.sleep` of 10 seconds then ends when something else wakes it. What has to run in time belongs into `wake_every`, or under a wake lock. In the short sleeps of the idle time, every wait still ends in time.

These wake it: any button on any pin, `wake_every`, `wake_at`, `on_at`, `sleep::wake_in`, and something on the cable if the program reads it. A version on trial does not begin this sleep.

**After deep sleep, the program starts from its top.** There only buttons with `wake = true` wake it.

## Before it sleeps

```rust
fn save(cx: &ThreadCx) {
    MINUTES.set(cx, &NOW.load(Relaxed));
}

sleep::before(save);
```

This runs before every deep sleep, before `sleep::off`, and before the long light sleep, for at most one second. It does not run in the short pauses. If something keeps the device awake at the last moment, it runs again before the next try.

Outputs stay as they are in light sleep. **A light that is on stays on for hours then.** Switch it off yourself before. In deep sleep [outputs go off](sleep.md#outputs).

## Off at night

Between `off_at` and `on_at` the device is off. Only `on_at` and a button wake it. A `wake_every` or `wake_in` that ends meanwhile is left out.

- Somebody can use it at night. After the time in `after`, or after a minute if that is not set, it goes off again.
- If somebody uses it at `off_at`, it waits in the same way.
- `sleep::woken()` says `Wake::OnTime` when it comes on.

`after` counts by day too. If the device should only go off at night, leave `after` out.

## If the time is not known

| | |
|---|---|
| `after`, `wake_every` | Work as always |
| `off_at` | The device stays on. It never goes off on a guess |
| Only `wake_at` | The device stays awake, and `sleep::now` says `NoTime`. `auris build` warns. `wake_every` beside it solves that |

## If the time changes

| | |
|---|---|
| Forward over a time to wake | It runs once, at the next sleep. `sleep::missed()` says how many others were passed |
| Back before a time that already ran today | It does not run again |
| Into the night | The device goes off after `after` or a minute, and not at once |
| Set for the first time | Only what lies ahead counts |
| Summer time leaves an hour out | 02:30 runs at 03:00 |
| Summer time has an hour twice | 02:30 runs the first time only |

## Change it while it runs

```rust
sleep::set_after(Some(Duration::from_millis(600_000)))?;
sleep::set_wake_at(&[TimeOfDay::new(6, 30)])?;
sleep::set_off(Some((TimeOfDay::new(23, 0), TimeOfDay::new(6, 0))))?;
```

The same limits hold, and a wrong value is an error. **A change lasts until the next start, also after deep sleep.** Then `auris.toml` counts again. A program that lets people choose keeps the choice in its storage and sets it at each start, after `Board::take`.

The last two need a project that has `wake_at` or `off_at` in `auris.toml`.

## Ask the device

[`auris inspect power`](../cli/power.md) shows the last use, what is set, and what comes next.

## What it takes

Small programs in Micro that differ only in the settings, by the build report:

| More bytes | Flash | Of that, also instruction memory | Data memory | Memory that survives |
|---|---|---|---|---|
| `after`, beside light sleep | 14,240 | 3,452 | 4,160 | 96 |
| `after`, beside deep sleep | 1,760 | 0 | 4,100 | 0 |
| `wake_at`, beside deep sleep and the clock | 6,704 | 0 | 192 | 168 |
| `off_at`, beside deep sleep and the clock | 9,344 | 0 | 4,304 | 168 |

4,096 bytes of the data memory are the stack of a thread that Auris starts for `after` and `off_at`. The first line is that large because it brings most of deep sleep along. A program without these settings holds none of it.

## What is tested

| | |
|---|---|
| The rules for times of day, the time without use, the settings and their messages | Tests on the computer, with made-up times. One compares each minute with a slow and simple second version, and one moves the clock at random |
| All settings together, three nights with the clock moved forward and back, a lock, a jump over two times to wake, a supervisor, and `auris inspect power` | In the emulator, with waiting and a restart in place of sleep |
| That its watchdog pauses in a long light sleep | **Not tested.** The emulator has no such watchdog. On the board, a mistake there would restart the device in the middle of the test |
| **Real sleep, and waking by a button or the cable** | **Not tested.** `scripts/schedule_test.sh board` is written for the sleep, the nights and the cable. A resistor inside the chip plays a button that is held. That a press ends the long light sleep needs a finger |
| Current | Not measured. It needs a meter |

The [reference](reference/sleep.md) has every call.
