---
description: Commands on a running device, with auris shell or any serial terminal, for development.
branch: phase/5-packages-and-power
code:
  - crates/shell/src/shell.rs
  - crates/shell/src/commands.rs
  - ports/esp32/start/src/shell.rs
  - examples/esp32/shell-test/src/main.rs
  - scripts/shell_test.sh
---

# The shell

A program can answer commands over the USB cable while it runs. These are the first two steps of [a larger plan](../../../../../proposals/device-shell.md). It works in the emulator and [on the ESP32](../../../../../benchmarks/shell-esp32.txt).

**It is open to whoever has the cable,** so it is only for development. [`auris ota sign`](../cli/ota.md#auris-ota-sign) refuses a program that has it. `auris build` and `auris flash` do not: they say that the shell is there, and warn if the program is signed for [signed start](../ota/signed-start.md).

## Add it to a program

Turn on the feature `shell` of `auris` in `Cargo.toml`, and give the shell a thread:

```rust
use auris::shell::{self, Access};

const ACCESS: Access = Access {
    product: env!("CARGO_PKG_NAME"),
};

#[auris::thread(priority = 2, stack = shell::STACK)]
fn console(cx: ThreadCx) -> ! {
    shell::over_cable(cx, &ACCESS)
}
```

Add `console` to the `threads` of `#[auris::main]`.

If the program takes [updates](../ota/cable.md) too, one thread does both. Only one can have the cable, and a second one prints that and ends:

```rust
#[auris::thread(priority = 3, stack = update::STACK)]
fn cable(cx: ThreadCx) -> ! {
    update::with_shell(cx, &PRODUCT, || Ok(()), &ACCESS)
}
```

The release then has to be built without the shell.

## Use it

The best way is [`auris shell`](../cli/shell.md), with history, Tab and a check of each byte. It also works in scripts.

Without it, open any serial terminal with 115200 baud, and press Enter. Before that, the shell prints nothing.

```
lamp> version
lamp 0.3.0, confirmed
lamp> threads
 #  NAME              PRIORITY  STATE    MOST STACK USED
 0  panel                    7  waiting  1,204 of 4,096
 1  console                  2  running  2,848 of 4,096
```

| Command | What it does |
|---|---|
| `crashes` | What the last crashes left behind, the newest first |
| `help` | The commands |
| `power` | How the device sleeps, what keeps it awake, and [the time](clock.md). [`auris inspect power`](../cli/power.md) shows an example |
| `priority <thread> <1 to 30>` | Gives a thread another priority, until the next restart. The number of the thread is in `threads` |
| `restart` | Switches the outputs off, as a panic does, and restarts |
| `threads` | Each thread, with its priority, what it does now, and how deep its stack went |
| `uptime` | How long the device has run |
| `version` | Which version runs, and whether it is on trial |

`restart` is refused while a new version is [on trial](../ota/trial.md), because then the old one would come back. It is also refused if flash does not say whether there is a trial.

`priority` changes only the threads that your program names. It refuses those of the system: `idle`, the supervisor, the end of the trial and the radio. If a busy thread gets a higher priority than the shell, the shell may not answer until the board restarts.

Backspace works. Ctrl-C clears the line, and Ctrl-L shows it again. What the program prints can break into the line that you type.

A line runs only if it is exact, has at most 120 characters, and none of it got lost, not even its start. Otherwise the shell says why not.

A program cannot add commands of its own yet.

## What it takes

Alone in a program, 13 KB of flash, 2 KB of it also in instruction memory, and 5 KiB of data memory, 4 KiB of it for the stack. Beside updates, 10 KB of flash and no more data memory. These numbers are from the build for `micro`. In `nano`, it takes 16 KB of flash. In the emulator and on the ESP32, the thread used 2,848 bytes of its stack.

A more urgent thread that never rests keeps the shell from answering.
