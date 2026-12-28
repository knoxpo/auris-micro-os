---
description: Commands on a running device, in any serial terminal, for development.
branch: phase/5-packages-and-power
code:
  - crates/shell/src/shell.rs
  - crates/shell/src/commands.rs
  - ports/esp32/start/src/shell.rs
  - examples/esp32/shell-test/src/main.rs
  - scripts/shell_test.sh
---

# The shell

A program can answer commands over the USB cable while it runs. This is the first part of [a larger plan](../../../../../proposals/device-shell.md). It works in the emulator. **Nobody has run it on the ESP32 yet.**

**It is open to whoever has the cable,** so it is only for development. [`auris ota sign`](../cli/ota.md#auris-ota-sign) refuses a program that has it.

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

Open any serial terminal with 115200 baud, and press Enter. Before that, the shell prints nothing.

```
lamp> version
lamp 0.3.0, confirmed
lamp> threads
 #  NAME              PRIORITY  STATE    MOST STACK USED
 0  panel                    7  waiting  1,204 of 4,096
 1  console                  2  running  2,240 of 4,096
```

| Command | What it says |
|---|---|
| `help` | The commands |
| `threads` | Each thread, with its priority, what it does now, and how deep its stack went |
| `version` | Which version runs, and whether it is on trial |

Backspace works. Ctrl-C clears the line, and Ctrl-L shows it again. What the program prints can break into the line that you type.

A line runs only if it is exact, has at most 120 characters, and none of it got lost. Otherwise the shell says why not.

There is no `auris shell` yet, and a program cannot add commands of its own yet.

## What it takes

Alone in a program, 9 KB of flash, 1.5 KB of it also in instruction memory, and 5 KiB of data memory, 4 KiB of it for the stack. Beside updates, 6 KB of flash and no more data memory. These numbers are from the build for `micro`. In the emulator, the thread used 2,240 bytes of its stack.

A more urgent thread that never rests keeps the shell from answering.
