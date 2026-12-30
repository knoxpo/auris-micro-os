---
description: Know the date and the time, set by whatever connects, kept through sleep and a restart, with time zones.
branch: phase/5-packages-and-power
code: [crates/auris/src/clock/mod.rs, crates/auris/src/clock/device.rs, crates/clock/src/rules.rs, crates/clock/src/zone.rs, ports/esp32/start/src/clock.rs, examples/esp32/clock-test/src/connection.rs]
---

# The time of day

A chip does not know the time by itself. When its power goes away, it forgets it. So **whatever connects to the device brings the time**, and nobody has to set a clock. From then on the device goes on counting.

> It works on the ESP32, with [these results](../../../../../benchmarks/sleep-esp32.txt).

It is on when `auris.toml` has this table:

```toml
[services.clock]
time_zone = "CET-1CEST,M3.5.0,M10.5.0/3"
```

`auris time zone Europe/Berlin` prints it for any place. The zone can be left out, and then the device knows only UTC.

**The number counts to the west.** So Berlin, one hour ahead of UTC, has `-1`, and `UTC+2` is two hours *behind* UTC. `auris build` says in words what it has understood, such as `1 hour ahead of UTC, and 2 hours in summer`, and warns of names such as `UTC+2`.

## A program

```rust
use auris::{Duration, ThreadCx, clock, println};

auris::board!();

/// Takes the time from the cable.
#[auris::thread(priority = 2, stack = clock::STACK)]
fn cable(cx: ThreadCx) -> ! {
    clock::over_cable(cx)
}

#[auris::main(priority = 5, stack = 4096, threads = [cable])]
fn wall_clock(cx: ThreadCx) -> ! {
    let _board = board::Board::take().expect("only this thread takes the board");
    loop {
        match clock::local() {
            Some(now) => println!("{:02}:{:02}", now.hour, now.minute),
            None => println!("--:--"),
        }
        cx.sleep(Duration::from_millis(60_000));
    }
}
```

A device can [wake, go off and come on](sleep-schedules.md) by this clock. `clock::now()` gives the time in UTC, and `clock::local()` what a clock on the wall shows. **Both give `None` while nobody has set the time.** An old time that looks right never comes back.

The thread that takes the board has to do that at the start, because the board brings the time zone.

## Who sets it

| | When | |
|---|---|---|
| The cable | By itself, at `auris flash`, `auris monitor` and `auris shell`. Or with [`auris time set`](../cli/time.md) | Works on the ESP32 |
| The cable, in a release with a [signed shell](shell.md#in-a-release) | Only with `auris time set`, [signed with your key](../cli/time.md#a-release) | Works in the emulator. Not run on the ESP32 yet |
| Your program | When it calls `clock::offer` | Works on the ESP32, with a stand-in for a network |
| Bluetooth, Wi-Fi | By itself, after each connection | Not built yet |

A program with [the shell](shell.md) needs no thread for the cable. The shell takes the time beside its commands.

**The table alone sets no clock.** Without one of these the device never knows the time, and `auris build` warns.

**The cable is for development.** Whoever has it can set the time, and a wrong time can do harm. So a release never asks for it there and takes none without a signature, and `auris ota sign` refuses a program that calls `clock::over_cable`. Until Bluetooth or Wi-Fi is built, a release without a shell needs a source of its own that calls `clock::offer`.

A computer counts as right within 1 second. That number is chosen, not measured. For a signed time, the device adds how long the session has been open, because nobody could sign it earlier. So a time that somebody held back counts as less exact, and it is refused after a minute.

## What keeps it, and what does not

| | |
|---|---|
| Light sleep, deep sleep, a restart, a crash, an update | The time goes on. A slow clock in the chip counts meanwhile |
| Power off, an empty battery, the reset pin | The time is gone until the next connection |

`auris monitor` restarts the device with its reset line. That takes the time away, and the device gets it back at once.

After a crash, the device goes on from what it wrote down last, at most about 10 minutes earlier. So the time can be a little less exact then.

## A wrong time

A source can be wrong. The device compares each time with its own:

| | What happens |
|---|---|
| Before 2026 or after 2099 | Refused, whoever says it. Such a computer has lost its own time |
| It agrees with ours | We keep ours, or take the new one if that is more exact |
| It does not agree, and comes from a computer, a phone or a network | It wins |
| It does not agree, and comes from a clock part or the program | It is refused |

A change of more than 2 seconds is a jump. The log says so, and `clock::changed()` tells the program once:

```text
the time jumped from 2026-12-29 00:41:22 UTC to 2026-12-29 01:41:22 UTC, set by a network
```

`clock::state()` says who set the time, how long ago, and how far off it can be by now. That grows with time, because no clock is exact. From two good times at least a day apart, the device learns how fast its own clock runs, and corrects it. Until then it assumes a lot, above all for time in sleep. These numbers are chosen, and they are wider than what we measured.

## How exact it is

On one ESP32 in a room, compared with the clock of the computer:

| | Off by |
|---|---|
| Awake, or in light sleep, over 10 minutes | Less than 0.1 seconds |
| Mostly in deep sleep, over 10 minutes and 42 seconds | 3.1 seconds too fast. The device itself said "within 50 seconds" |

**So a device that is mostly in deep sleep can be some minutes off after a day.** That is only arithmetic from those 10 minutes. No test ran for a day, and what the device learns from two good times a day apart has only run on the computer.

## Threads do not notice

**`cx.sleep`, time limits and `cx.now()` do not use this clock.** They count from the start, and setting the time never moves them. To measure how long something takes, use `cx.now()`.

If your program writes down `cx.now()` with its data before the time is known, `clock::at` turns that into a time of day later, within the same start.

## Time zones

The device counts in UTC. The line of the zone has the rule for summer time in it, so the device needs no list of all places. If a country changes its rule, the device needs a new line. `clock::set_zone` sets one until the next start.

A few places have no fixed rule. Their summer time follows the moon, as in Casablanca and Gaza. `auris time zone` warns there.

## Bring the time with your own connection

This is all that a connection has to do for the clock: call `offer` once when it is up, and once a day while it stays up.

```rust
let result = clock::offer(clock::Reading {
    utc: Utc::from_millis(millis_since_1970),
    taken: cx.now(),
    within: Duration::from_millis(500),
    source: clock::Source::Network,
});
```

**First it has to know who is on the other side.** The clock trusts whoever calls this. A complete example, which stands in for a network, is in `examples/esp32/clock-test/src/connection.rs`.

## What it takes

Small programs in Micro, which differ only in the clock. The numbers are from the build report:

| | Flash | Data memory | Kept in sleep |
|---|---|---|---|
| The table, and `clock::local()` printed | 9,840 bytes | 196 bytes | 160 bytes |
| The program above, with its thread for the cable | 17,136 bytes | 4,292 bytes, of which the stack is 3,072 | 160 bytes |
| The table beside the shell | 14,816 bytes | 192 bytes | 160 bytes |
| The table beside the shell of a signed release, with the command `time` | 14,704 bytes | 196 bytes | 160 bytes |

A program without the table holds nothing of it.

## What is tested

| | |
|---|---|
| The rules: each kind of jump, sources that disagree, drift, damaged data, a year with both changes of summer time | Tests on the computer |
| The time from `auris flash`, `auris monitor`, `auris shell` and `auris time set`, a stand-in for a network, a restart, a crash, and that no wait notices | In the emulator, except `auris flash`, which only a board can show |
| `auris time set` with a signed release: the right key, a wrong one, a command that is sent twice, held back or kept for another session, a wrong time, and releases without a clock or a shell | In the emulator and on the ESP32, with `scripts/shell_test.sh emulator time` and `board time` |
| The time over the cable in a development build, and how it goes on through light and deep sleep | On the ESP32, with `scripts/clock_test.sh board` |
| That the time is unknown after the reset line | On the ESP32 |
| **Power that goes away, and a whole day** | **Not tested** |

The [reference](reference/clock.md) has every call.
