# auris-bh1750

A driver for the light sensor BH1750 from ROHM on an I2C bus, for Auris Micro OS. It provides `sensor.light.v1` and
`sensor.light.continuous.v1`, so a program for a light sensor works with it without knowing the part.

> **Only simulated: no real sensor was ever connected.** The driver passes tests with a simulated sensor, which was
> written from the same datasheet. Compare its numbers with a lux meter before you rely on them.

## In the board file

```toml
[devices.room]
class = "sensor.light.v1"
driver = "auris-bh1750"
bind = { bus = "i2c0" }
address = 0x23                  # 0x23 if the pin ADDR is low, 0x5C if it is high
resolution = "one-lux"          # or "half-lux", "four-lux"
```

```rust,ignore
use auris::device::{light_sensor::v1::LightSensor, wait};

let mut room = board.room.in_thread(&cx);
let light = wait(room.measure_light())?;
println!("{} mlx, {:?}", light.value.millilux, light.quality);
```

The package is not published yet. Until then, a project names its folder: `auris add auris-bh1750 --path
<the repository of Auris>/examples/packages/bh1750`.

## Without a board file

```rust
use auris_bh1750::{Bh1750, Bind, Options, Resolution};
use auris_device::{Clock, Error, light_sensor::v1::LightSensor};
use embedded_hal_async::{delay::DelayNs, i2c::I2c};

async fn is_dark(bus: impl I2c, clock: impl DelayNs + Clock) -> Result<bool, Error> {
    let options = Options { address: 0x23, resolution: Resolution::OneLux };
    let mut sensor = Bh1750::new(Bind { bus }, clock, options);
    Ok(sensor.measure_light().await?.value.millilux < 10_000)
}
```

## What it says

| Resolution | It waits for each value | Ends at | Smallest step |
|---|---|---|---|
| `half-lux` | 180 ms | 27,306 lx | 0.42 lx |
| `one-lux`. ROHM recommends it | 180 ms | 54,612 lx | 0.83 lx |
| `four-lux` | 24 ms | 54,612 lx | 3.3 lx |

- A value is in thousandths of a lux, as a whole number.
- **Up to 3 counts can also be full darkness.** They are `AtMost` with the value of 3 counts, such as 2.5 lx, and
  never 0 lx.
- The end of the range is `AtLeast`.
- The sensor has no flag for a new value. So the driver waits for the longest time that the datasheet gives.
- An error says what is wrong: `NoAnswer`, `Bus`, `NotStarted`, or `Unsupported` for an address that the sensor cannot
  have.

## Good to know

- **A sensor that loses its power for a moment between two values of a continuous measurement answers 0.** The driver
  then says `AtMost` once, as in the dark, because the sensor does not tell the two apart. After each `AtMost` value the
  next call sends the command again and waits the full time, so the values come back.
- The sensor keeps its measurement time while it has power, also when the chip starts again. So the driver sets it to
  the value after power on before it measures.
- The sensor has no number that says what it is. So another device at the same address is not noticed, and this driver
  never says `WrongDevice`.
- The datasheet allows the sensor to be 20 % off at 1,000 lx. A window in front of it takes away light too, and the
  driver does not make up for that.
- It uses no heap and no buffer.

## What was tested

On a computer with the simulated sensor: the tests that every light sensor has to pass, both addresses, each
resolution, every count that the sensor can send and a failure of each transfer. For the ESP32 it was built, and
started in an emulator, which has no sensor, so no value came out of it there.

Not tested: a real sensor, real light, a real bus with its cables, and the ESP32 itself.

## Where the numbers come from

ROHM's datasheet "BH1750FVI", No. 11046EDT01, 2011.11, Rev. D. The code is written for Auris, and nothing is
copied from other drivers.

## Licence

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), as you like.
