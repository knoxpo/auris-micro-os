# Log reference

These are in the module `auris::log`, with the feature `log` of `auris`. [The log](/docs/sdk/log.md) shows how to use it.

## Messages

The four macros take a text and its values. They never wait.

```rust
log::error!("the bus stands still, state {:#x}", state);
log::warn!("tank {} is at {} C", tank, degrees);
log::info!("the pump starts");
log::debug!("{volts:.2} V");
```

## `error!`

Logs that something does not work.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/log.rs#L38)

## `warn!`

Logs that something may stop working.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/log.rs#L42)

## `info!`

Logs what the program does.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/log.rs#L40)

## `debug!`

Logs details for whoever looks for a mistake. They are sent only after `set_level(Level::Debug)`.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/log.rs#L36)

## `Loggable`

```rust
pub trait Loggable {
    #[doc(hidden)]
    fn value(&self) -> Value;
}
```

What can be a value of a log message.

There is no array, no slice and no text that is made while the program runs. So a key or something that
a person has typed does not get into the log by mistake.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/log/src/value.rs#L49)

## `log::Level`

```rust
pub enum Level {
    Error = 1,
    Warn = 2,
    Info = 3,
    Debug = 4,
}
```

How important a message is.

**Variants**

| Name | What it is |
|---|---|
| `Error` | Something does not work. |
| `Warn` | Something may stop working. |
| `Info` | What the program does. |
| `Debug` | Details for whoever looks for a mistake. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/log/src/lib.rs#L20)

## Sending them

These exist only in a program for the ESP32.

## `log::over_cable`

```rust
pub fn over_cable(cx: ThreadCx) -> !
```

Sends the messages of the whole program over the cable, for `auris monitor`. It sends nothing while there
are none. A second thread that calls it says so and ends.

If the program panics, or the supervisor stops it, what is still waiting is sent before the report, also if
this thread has not run yet. After any other reset, it is gone.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/start/src/log.rs#L104)

## `set_level`

```rust
pub fn set_level(level: Level)
```

Chooses the least important messages that are sent. At the start, that is `Level::Info`. The others
do not count as lost.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/start/src/log.rs#L59)

## `log::STACK`

```rust
pub const STACK: usize = 2 * 1024;
```

The stack that the thread of `over_cable` needs.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/start/src/log.rs#L20)
