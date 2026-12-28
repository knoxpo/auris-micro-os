# app!, println! and board!

These are the parts of the package `auris` that are not from the kernel. A name with `!` is a macro: it writes code for you when the program is built.

```rust
static STACK: Stack<4096> = Stack::new();
static HELLO: Thread = Thread::new("hello", Priority::new(5), &STACK, hello);

auris::app!(HELLO);

fn hello(cx: ThreadCx) -> ! {
    loop {
        println!("running for {} us", cx.now().as_micros());
        cx.sleep(Duration::from_millis(1000));
    }
}
```

## `app!`

Names the threads of the program. The system starts all of them once the chip is ready. Use it once, outside any function. More threads than `MAX_APP_THREADS` do not compile.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/lib.rs#L81)

## `println!`

Prints one line on the serial port, at 115200 baud. Returns when all of it is in the
send buffer, which holds 126 bytes. Lines can mix if several threads print at once.

It takes the same patterns as the `println!` of Rust: `{}` for a value, and `{:?}` for the details of one.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/lib.rs#L100)

## `board!`

Makes the module `board` from the board file of the project. Use it once, at the top of the program. `board::Board` then has one field for each bus and device in the file, so the program names a device and never a pin. A device that the board does not have does not compile. A wrong board file does not compile either, and the message says the file, the line and the reason.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/lib.rs#L52)

[The board module](/docs/sdk/board-module.md) shows how to take the board, and [Devices in detail](/docs/drivers/reference/devices.md) has the types of its fields.

## `MAX_APP_THREADS`

```rust
pub const MAX_APP_THREADS: usize = MAX_THREADS - 2;
```

The most threads that `app!` takes. The system keeps two for itself.

That makes 30.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/lib.rs#L64)

## Modules

| Module | What is in it |
|---|---|
| `auris::wiring` | The types of [devices and buses](/docs/drivers/reference/devices.md) |
| `auris::embedded_hal` | The common traits for pins and buses of the package `embedded-hal` 1.0. A driver that you bring takes these |
