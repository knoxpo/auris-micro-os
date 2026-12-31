# Power service

These are in `auris::power`. They exist in a program for the ESP32, and the [board module](/docs/sdk/board-module.md) has them only when `auris.toml` has `[services.power]`. [Power](/docs/sdk/power.md) shows how to use them.

## `Supply`

```rust
pub enum Supply {
    Mains,
    Battery {
        level: Level,
        /// If there is none, the level is [`Level::Unknown`].
        voltage: Result<Reading<Voltage>, AnalogError>,
    },
}
```

Where the power comes from, and what is known about it.

There is no `Debug`, because one would show both variants, and so put the code for a battery into a
program on mains. `match` leaves it out.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/power.rs#L29)

### `Supply::is_enough`

```rust
pub fn is_enough(&self) -> bool
```

Whether there is enough power, for example for an update.

On mains there is always enough. On a battery, `level` is the decision, and `voltage` the reading that it comes from.

## `Level`

```rust
pub enum Level {
    /// No voltage yet, not for long enough, or the last reading failed.
    Unknown,
    Low,
    Enough,
}
```

Whether a battery has enough, from the limits in `auris.toml`.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/power/src/lib.rs#L20)

`Low` comes at once, after one reading below `low_mv`, or if the first is below `enough_mv`. `Enough` needs 10 seconds in which every reading was good. Between the two limits, the level stays as it was.

## `PowerBattery`

```rust
pub struct PowerBattery { /* private */ }
```

The service for `source = "battery"`.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/power.rs#L50)

### `PowerBattery::measure`

```rust
pub fn measure(&mut self, cx: &ThreadCx) -> Supply
```

Measures the voltage and decides. Call it every few seconds: the first `Enough` takes 10 seconds
of good readings, and any answer wears off after 30.

With `source = "mains"`, `board.power` has the type `auris::power::Mains`. Its `measure` measures nothing and gives `Supply::Mains`.
