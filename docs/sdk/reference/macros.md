# app!, println! and board!

These are the parts of the package `auris` that are not from the kernel. A name with `!` is a macro: it writes code for you when the program is built. So do the [decorators](/docs/sdk/reference/decorators.md), such as `#[auris::main]`.

```rust
#[auris::main(priority = 5, stack = 4096)]
fn hello(cx: ThreadCx) -> ! {
    loop {
        println!("running for {} us", cx.now().as_micros());
        cx.sleep(Duration::from_millis(1000));
    }
}
```

## `app!`

Names the threads of a program that does not use `#[auris::main]`. The system starts all of them once the chip is ready. Use it once, outside any function. More threads than `MAX_APP_THREADS` do not compile. After a `;`, it can name a `Supervisor`: `app!(PUMP; supervisor = SUPERVISOR)`. [The supervisor](/docs/sdk/supervisor.md) says what that does.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/lib.rs#L312)

The decorators use it too, so most programs do not name it. It is for threads that are made by hand:

```rust
static STACK: Stack<4096> = Stack::new();
static PUMP: Thread = Thread::new("pump 1", Priority::new(20), &STACK, pump);

auris::app!(PUMP);
```

## `println!`

Prints one line on the serial port, at 115200 baud. Returns when all of it is in the
send buffer, which holds 126 bytes. Lines can mix if several threads print at once.

It takes the same patterns as the `println!` of Rust: `{}` for a value, and `{:?}` for the details of one.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/lib.rs#L360)

## `board!`

Makes the module `board` from the board file of the project. Use it once, at the top of the program. `board::Board` then has one field for each bus and device in the file, so the program names a device and never a pin. A device that the board does not have does not compile. A wrong board file does not compile either, and the message says the file, the line and the reason.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/lib.rs#L70)

[The board module](/docs/sdk/board-module.md) shows how to take the board, and [Devices in detail](/docs/drivers/reference/devices.md) has the types of its fields.

## `MAX_APP_THREADS`

```rust
pub const MAX_APP_THREADS: usize = MAX_THREADS - 2;
```

The most threads that `app!` takes. The system keeps two for itself.

That makes 30.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/lib.rs#L265)

## Modules

| Module | What is in it |
|---|---|
| `auris::wiring` | The types of [devices and buses](/docs/drivers/reference/devices.md) |
| `auris::device` | [One interface for each kind of device](/docs/drivers/reference/device-classes.md) of the package `auris-device` |
| `auris::embedded_hal` | The common traits for pins and buses of the package `embedded-hal` 1.0. A driver that you bring takes these |
| `auris::embedded_io` | The common traits for [serial lines](/docs/drivers/serial-lines.md#with-other-packages) of the package `embedded-io` 0.7 |
| `auris::log` | [Log messages](/docs/sdk/reference/log.md) whose texts stay on the computer |
| `auris::update` | [Signed updates](#update) over the cable |
| `auris::embassy_time` and two more | [The packages of Embassy](/docs/sdk/reference/decorators.md#the-packages-of-embassy) for async tasks |

## `update`

The module `auris::update` takes signed updates over the cable. It is there with the feature `update`. A program without it holds none of this code. [Updates over the cable](/docs/ota/cable.md) shows how to use it.
