---
description: Ask whether there is enough power before something that must not be interrupted.
branch: phase/5-packages-and-power
code: [docs/power.md, crates/power/src/lib.rs, crates/auris/src/power.rs, examples/esp32/power/src/main.rs, examples/esp32/update-power/src/main.rs]
---

# Power

Some work must not be interrupted by an empty battery. The power service answers one question for it: is there enough power now? The same program works on a battery and on mains.

It is on when `auris.toml` has this table:

```toml
[services.power]
source = "battery"
monitor = "battery"             # a device in the board file with the driver auris-adc-voltage
low_mv = 3500                   # below this, there is not enough
enough_mv = 3700                # from this on, there is enough again
```

On mains, it is only `source = "mains"`. The two limits have no default, because they depend on your battery. The ones here are an example and not a recommendation.

## In a program

One thread measures every few seconds. Any other thread can ask at once.

```rust
match board.power.measure(&cx) {
    Supply::Mains => println!("mains"),
    Supply::Battery { level, voltage } => println!("{level:?}, {voltage:?}"),
}

if board::enough_power() {
    // start what must not be interrupted
}
```

- There is enough only after 10 seconds of good readings. This also holds after a start.
- One reading below `low_mv` is enough for a no.
- An answer wears off after 30 seconds. So a thread that hangs leaves no old yes behind.
- Without the table in `auris.toml`, neither name exists, and the program holds none of this code.

### Before an update

[Updates over the cable](../ota/cable.md) ask a function of the program first. Without enough power, the device takes no part and does not restart:

```rust
fn ready() -> Result<(), NotReady> {
    if board::enough_power() { Ok(()) } else { Err(NotReady::Power) }
}
```

Another thread has to call `measure` every few seconds, or the answer becomes a no. [`update-power`](../../../../../examples/esp32/update-power/src/main.rs) is a whole program.

The [reference](reference/power.md) has every call. [All rules](../../../../../docs/power.md) also says how far off the voltage can be, and what `auris build` refuses.

## What is tested

The [`power` example](../../../../../examples/esp32/power/src/main.rs) ran in the emulator and [on the ESP32](../../../../../benchmarks/phase-5-esp32.txt), for a battery and for mains. **No real battery was connected, and no voltage was compared with a multimeter.** The program that takes updates and asks this service passes [its test](../contributing/scripts.md#updates-and-the-power-service) in the emulator and [on the ESP32](../../../../../benchmarks/log-and-update-points-esp32.txt), on mains, with a made-up voltage and without a battery.

It never says how full a battery is, because the voltage alone does not tell.
