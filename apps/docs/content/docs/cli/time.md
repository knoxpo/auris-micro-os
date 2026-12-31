---
description: Give a device the time of this computer, and find the line of a time zone.
branch: phase/5-packages-and-power
code: [tools/cli/src/clock.rs, tools/cli/src/frames.rs, tools/cli/src/shell.rs, tools/cli/tests/clock.rs, tools/cli/tests/shell.rs]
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

`auris ota install` does not set the time. No [release](#a-release) gets it by itself, because whoever has the cable could then change it.

## auris time set

Sends the time to the device that runs, without a restart, and shows what the device did with it:

```text
The device was wrong by 2 h. It said 2026-12-28 22:49:24 UTC, and now it is 2026-12-29 00:49:24 UTC. It is right within 1 s
```

The last number is how far off the time can be, by the count of the device. It is rounded up.

It tries for 5 seconds. If nobody answers, it ends with exit code 3. In deep sleep, a device hears nothing.

| Option | Meaning |
|---|---|
| `--port <PORT>` | The [serial port](index.md#which-port) of the board |
| `--key <FILE>` | The key for [a release](#a-release). Without it, `~/.auris/keys/<program>-shell.key` |
| `--json` | Prints `what` the device did: `first`, `corrected`, `kept` or `jumped`. Also the times `before_ms` and `now_ms`, in milliseconds since 1970, and `within_ms`, how far off the time can be |

### A release

A release takes the time only from the owner of a key. It needs `[services.clock]` and [a signed shell](../sdk/shell.md#in-a-release). Then the same command works:

```bash
auris time set
```

It finds that by itself, takes the key as [`auris shell`](shell.md#a-release) does, signs in, and sends the time as a signed command.

- **An old one does nothing.** The device takes each signed time once, and only in the session that it was signed for. A session lasts a minute at most.
- **The device counts the way.** Nobody can sign a time before the device has opened the session. So if it arrives 3 seconds after that, the device counts it as right within about 4.2 seconds instead of 1. In the emulator, a quick one counted as right within 1.2 seconds. The next good time corrects the rest.
- **A time that cannot be right** is refused: before 2026 or after 2099.
- **A release without a shell** never answers, so the command ends with exit code 3. One with a shell and no clock says so, and the exit code is 1. So does one that has no random numbers, because nobody can sign in there.

`auris monitor`, `auris shell` and `auris flash` do not set the time of a release. No outside expert has reviewed the code for signing in.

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

`auris time set` and `auris monitor` work [on the ESP32](../../../../../benchmarks/sleep-esp32.txt) with a development build. With a release, `auris time set` works in the emulator and with a stand-in for the device. **Nobody has run that with a real board yet.**
