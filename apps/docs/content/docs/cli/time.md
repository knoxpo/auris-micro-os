---
description: Give a device the time of this computer, and find the line of a time zone.
branch: phase/5-packages-and-power
code: [tools/cli/src/clock.rs, tools/cli/src/frames.rs, tools/cli/tests/clock.rs]
---

# auris time

```bash
auris time set
auris time zone Europe/Berlin
```

A device forgets [the time](../sdk/clock.md) when its power goes away. `auris` brings it back.

## By itself

You rarely need a command for it:

| Command | When the device gets the time |
|---|---|
| `auris monitor` | When the device asks, which it does at each start |
| `auris shell`, `auris inspect power` | When it connects. The device asks then too |
| `auris flash` | After the write, if the new program takes the time |

A program without `[services.clock]` never asks, and gets nothing. With `--no-reset`, `auris monitor` sends nothing either, unless the device asks meanwhile.

`auris ota install` does not set the time. A release takes no time from the cable, because whoever has the cable could then change it.

## auris time set

Sends the time to the device that runs, without a restart, and shows what the device did with it:

```text
The device was wrong by 2 h. It said 2026-12-28 22:49:24 UTC, and now it is 2026-12-29 00:49:24 UTC
```

It tries for 5 seconds. If nobody answers, it ends with exit code 3. In deep sleep, a device hears nothing.

| Option | Meaning |
|---|---|
| `--port <PORT>` | The [serial port](index.md#which-port) of the board |
| `--json` | Prints `what` the device did: `first`, `corrected`, `kept` or `jumped`. Also the times before and now, in milliseconds since 1970 |

## auris time zone

Prints the lines for `auris.toml`, and changes no file:

```toml
[services.clock]
time_zone = "CET-1CEST,M3.5.0,M10.5.0/3"
```

Without a place, it takes the time zone of this computer. The line comes from the database in `/usr/share/zoneinfo`, which macOS and most Linux systems have. Windows has none, so there you need the line from somewhere else. These are some:

| Place | Line |
|---|---|
| UTC | `UTC0` |
| London | `GMT0BST,M3.5.0/1,M10.5.0` |
| Berlin | `CET-1CEST,M3.5.0,M10.5.0/3` |
| New York | `EST5EDT,M3.2.0,M11.1.0` |
| Los Angeles | `PST8PDT,M3.2.0,M11.1.0` |
| India | `IST-5:30` |
| Tokyo | `JST-9` |
| Sydney | `AEST-10AEDT,M10.1.0,M4.1.0/3` |

The number in it counts to the west, so Berlin has a minus, and `UTC+2` is two hours behind UTC. `auris build` says in words what it has understood. A line cannot say every rule. If it goes wrong for a place, the command warns, and says from when on.

All of this works in the emulator and with a stand-in for the device, except `auris flash`. Nobody has run it with a real board yet.
