---
description: The macros app!, println! and board!, and what else the auris package adds to the kernel.
branch: main
code: [crates/auris/src/lib.rs, crates/macros/src/lib.rs, tools/board/src/module.rs]
---

# app!, println! and board!

These are the parts of the package `auris` that are not from the kernel. A name with `!` is a macro: it writes code for you when the program is built. So do the [decorators](decorators.md), such as `#[auris::main]`.

```rust
#[auris::main(priority = 5, stack = 4096)]
fn hello(cx: ThreadCx) -> ! {
    loop {
        println!("running for {} us", cx.now().as_micros());
        cx.sleep(Duration::from_millis(1000));
    }
}
```

::api crates/auris/src/lib.rs app
- app= Names the threads of a program that does not use `#[auris::main]`. The system starts all of them once the chip is ready. Use it once, outside any function. More threads than `MAX_APP_THREADS` do not compile. After a `;`, it can name a `Supervisor`: `app!(PUMP; supervisor = SUPERVISOR)`. [The supervisor](../supervisor.md) says what that does.

The decorators use it too, so most programs do not name it. It is for threads that are made by hand:

```rust
static STACK: Stack<4096> = Stack::new();
static PUMP: Thread = Thread::new("pump 1", Priority::new(20), &STACK, pump);

auris::app!(PUMP);
```

::api crates/auris/src/lib.rs println
- println: It takes the same patterns as the `println!` of Rust: `{}` for a value, and `{:?}` for the details of one.

::api crates/auris/src/lib.rs board
- board= Makes the module `board` from the board file of the project. Use it once, at the top of the program. `board::Board` then has one field for each bus and device in the file, so the program names a device and never a pin. A device that the board does not have does not compile. A wrong board file does not compile either, and the message says the file, the line and the reason.

[The board module](../board-module.md) shows how to take the board, and [Devices in detail](../../drivers/reference/devices/index.md) has the types of its fields.

::api crates/auris/src/lib.rs MAX_APP_THREADS
- MAX_APP_THREADS: That makes 30.

## Modules

| Module | What is in it |
|---|---|
| `auris::wiring` | The types of [devices and buses](../../drivers/reference/devices/index.md) |
| `auris::device` | [One interface for each kind of device](../../drivers/reference/device-classes/index.md) of the package `auris-device` |
| `auris::embedded_hal` | The common traits for pins and buses of the package `embedded-hal` 1.0. A driver that you bring takes these |
| `auris::embedded_io` | The common traits for [serial lines](../../drivers/serial-lines.md#with-other-packages) of the package `embedded-io` 0.7 |
| `auris::log` | [Log messages](log.md) whose texts stay on the computer |
| `auris::storage` | [Files and folders](storage.md) in flash and RAM |
| `auris::settings` | [Values with a name and a type](settings.md) that stay in flash |
| `auris::update` | [Signed updates](#update) over the cable |
| `auris::embassy_time` and two more | [The packages of Embassy](decorators.md#the-packages-of-embassy) for async tasks |

## `update`

The module `auris::update` takes signed updates over the cable. It is there with the feature `update`. A program without it holds none of this code. [Updates over the cable](../../ota/cable.md) shows how to use it.
