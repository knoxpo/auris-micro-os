---
description: Let the device sleep by itself after a time without use, wake at a time of day, and go off at night.
branch: main
code: [crates/auris/src/sleep/device.rs, crates/sleep/src/unused.rs, crates/clock/src/schedule.rs, tools/board/src/sleep.rs, ports/esp32/start/src/itself.rs, examples/esp32/schedule-test/src/main.rs]
---

# Sleep by itself

A device can go to sleep by itself: when nobody used it for some time, or because it is night. For that the program needs no line. `auris.toml` says when. The [light](light-sleep.md) and [deep](sleep.md) sleep behind it are the same as on the other pages.

> It works on the ESP32, on a board with nothing wired to it, with [these results](../../../../../benchmarks/sleep-esp32.txt). [What is tested](#what-is-tested) has the details.

## Four devices

| | `[services.sleep]` | Example |
|---|---|---|
| Measures every 15 minutes | `mode = "deep"`, `wake_every = "15min"`, and the program calls `sleep::now` after its work | `sleep-every` |
| Sleeps after 5 minutes without use | `mode = "light"`, `after = "5min"` | `sleep-after` |
| Goes off at 22:00 and comes on at 7:00 | `mode = "deep"`, `off_at = "22:00"`, `on_at = "07:00"`, and [something that sets the clock](#what-sets-the-clock) | `sleep-night` |
| Must not sleep while it works | A [wake lock](light-sleep.md#wake-locks) in the program | `stay-awake` |

**`wake_every` only wakes the device.** It does not send it to sleep. With `mode = "deep"`, that takes a call of [`sleep::now`](sleep.md#a-program), `after`, or `off_at`. Without all three the device stays awake for ever, and `auris build` warns.

The examples are in [`examples/esp32`](../../../../../examples/esp32).

## All settings

| Setting | Values | |
|---|---|---|
| `mode` | `"light"`, `"deep"` | How it sleeps. It has to be there |
| `after` | `"10s"` to `"24h"` | Sleeps after this time without use. It also stays awake for this long after each wake-up, unless `timed_wake_is_use` says no |
| `wake_every` | `"1s"` to `"30d"` | Wakes every so often |
| `wake_at` | Up to 8 times, such as `["06:00", "18:00"]` | Wakes at these times of day |
| `off_at`, `on_at` | A time of day each, always both | Goes off, and comes on |
| `off_mode` | `"light"`, `"deep"` | How it sleeps between those two. Without it, as `mode` says |
| `timed_wake_is_use` | `true`, `false` | Whether a wake-up by time keeps it awake for the whole `after`. Without it, `true`. It needs `after` |

`wake_at` and `off_at` need [the time of day](clock.md), a time zone, and [something that sets the clock](#what-sets-the-clock):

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

The number in a time zone counts to the west, so `UTC+2` is two hours **behind** UTC. Take the line that [`auris time zone`](../cli/time.md) prints.

In the mode `light`, `wake_every` and `wake_at` need `after`. Without it, the device sleeps only while all threads wait, and a thread that waits wakes it itself.

`auris build` refuses settings that cannot work, with the line and the reason: a device that nothing would wake, a time to wake while it should be off, or `off_at` without `on_at`. It warns of settings that work, but maybe not as you think.

### What sets the clock

**The settings alone do not tell the device the time.** Something in the program has to, or it never goes off and never wakes at a time of day:

- For development, the cable: a thread with [`clock::over_cable`](clock.md#a-program), as in `sleep-night`, or [the shell](shell.md).
- In a release with [a signed shell](shell.md#in-a-release), [`auris time set`](../cli/time.md#a-release) with your key. Somebody has to run it again each time the power was gone.
- In any other release, **there is no built-in source yet.** `auris ota sign` refuses a program that takes the time from the cable without a signature, and Bluetooth and Wi-Fi are not built. So your program brings the time, for example from a clock part on the board, and [calls `clock::offer`](clock.md#bring-the-time-with-your-own-connection).

`auris build` warns if nothing in the program can set the clock. At each start without the time, the device says so too:

```text
nobody has told the device the time yet. Until then, no time of day wakes it or switches it off
```

## After a time without use

| Counts as use | |
|---|---|
| A button of the board file, pressed or held | By itself, as soon as a thread looks at it |
| Something that came over the cable, or an update | By itself |
| The start, and each wake-up | By itself. [A wake-up by time](#a-wake-up-by-time) only if `timed_wake_is_use` does not say no |
| The time was set for the first time, or jumped | By itself |
| Anything else, such as a sensor that sees movement | When the program calls `sleep::used()` |

**So each step of `wake_every` keeps the device awake for the whole `after`.** With `after = "5min"` and `wake_every = "15min"`, it is awake for at least 5 of every 15 minutes. If `after` is more than half of `wake_every`, `auris build` warns. A program that is done with its work can call `sleep::now()` instead, which does not wait, and always sleeps deep.

### A wake-up by time

It depends on the device what should happen then. A device that somebody may be waiting for stays awake. A sensor that measures and sends wants to sleep again at once:

```toml
[services.sleep]
mode = "deep"
after = "5min"
wake_every = "15min"
timed_wake_is_use = false
```

After `wake_every`, `wake_at`, `on_at` or `sleep::wake_in`, this device stays awake for 1 to 2 seconds only, and then sleeps again. **Work that waits for longer than that needs a [wake lock](light-sleep.md#wake-locks),** taken within the first second. Otherwise the device sleeps in the middle of it. A button, the cable or `sleep::used()` after such a wake-up still keeps it awake for the whole `after`. So does the start after power on or a reset.

With `off_at` and `on_at`, the device comes on in the morning, and sleeps again after those 1 to 2 seconds if nobody uses it.

A [wake lock](light-sleep.md#wake-locks) is not use, but it holds the device awake. If the time runs out meanwhile, the device sleeps soon after the lock ends.

If something keeps the device awake, it says so once for each reason, and tries again every second:

```text
it is time to sleep, but the button on GPIO 32 is pressed
```

**After light sleep, the program goes on where it was.** During this sleep the waits of the threads do not wake the device. A `cx.sleep` of 10 seconds then ends when something else wakes it. What has to run in time belongs into `wake_every`, or under a wake lock. In the short sleeps of the idle time, every wait still ends in time.

These wake it: any button on any pin, `wake_every`, `wake_at`, `on_at`, `sleep::wake_in`, and something on the cable if the program reads it. A very short press, or a few characters on the cable, can be over before the chip is awake. If both could have been it, `sleep::woken()` says `Wake::Unknown`. A version on trial does not begin this sleep.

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

Between `off_at` and `on_at` the device is off. Only `on_at` and a button wake it. **If it sleeps deep then, the button needs `wake = true`** in the board file, also with `mode = "light"` and `off_mode = "deep"`. `auris build` warns if no button has it. If it sleeps light then, any button does, and so does the cable if the program reads it. A `wake_every` or `wake_in` that ends meanwhile is left out.

- Somebody can use it at night. After the time in `after`, or after a minute if that is not set, it goes off again.
- If somebody uses it at `off_at`, it waits in the same way.
- `sleep::woken()` says `Wake::OnTime` when it comes on.

`after` counts by day too. If the device should only go off at night, leave `after` out.

## If the time is not known

| | |
|---|---|
| `after`, `wake_every` | Work as always |
| `off_at` | The device stays on at night. It never goes off on a guess. `after` still works |
| `wake_at`, `on_at` | They do not wake the device. If a button or `wake_every` does, it sleeps all the same, and `after` works |
| Nothing but `wake_at` or `on_at` could wake it | The device stays awake, because it would never come back. `sleep::now` says `NoTime`. `auris build` warns. `wake_every` beside it solves that |

**This is also how it is after each empty battery,** until something sets the clock again.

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
| The same with real sleep, the nights against the clock of the computer, the cable, and that the watchdog of the supervisor pauses in a long light sleep | On the ESP32, with `scripts/schedule_test.sh board`. A night of one minute was 0.2 seconds too short |
| `timed_wake_is_use = false`, in light and deep sleep, with use and a lock after such a wake-up | In the emulator, with `scripts/schedule_test.sh emulator timed-wake`. **Not yet on the ESP32** |
| A press that ends the long light sleep, and what a contact that bounces does then | **Not tested.** It needs a finger |
| Current | Not measured. It needs a meter |

The [reference](reference/sleep.md) has every call.
