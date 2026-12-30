# auris-veml7700

A driver for the light sensor VEML7700 from Vishay on an I2C bus, for Auris Micro OS. It provides `sensor.light.v1`
and `sensor.light.continuous.v1`, so a program for a light sensor works with it without knowing the part.

> **Only simulated: no real sensor was ever connected.** The driver passes tests with a simulated sensor, which was
> written from the same documents. Compare its numbers with a lux meter before you rely on them.

## In the board file

```toml
[devices.room]
class = "sensor.light.v1"
driver = "auris-veml7700"
bind = { bus = "i2c0" }
address = 0x10                  # the only one that the sensor has
gain = "eighth"                 # or "quarter", "one", "two". eighth if it is missing
exposure_ms = 100               # 25, 50, 100, 200, 400 or 800. 100 if it is missing
```

```rust,ignore
use auris::device::{light_sensor::v1::LightSensor, wait};

let mut room = board.room.in_thread(&cx);
let light = wait(room.measure_light())?;
println!("{} mlx, {:?}", light.value.millilux, light.quality);
```

The package is in no registry yet. Until then, a project names its folder: `auris add auris-veml7700 --path
<the repository of Auris>/examples/packages/veml7700`.

## Without a board file

```rust
use auris_device::{Clock, Error, light_sensor::v1::LightSensor};
use auris_veml7700::{Bind, Gain, Options, Veml7700};
use embedded_hal_async::{delay::DelayNs, i2c::I2c};

async fn is_dark(bus: impl I2c, clock: impl DelayNs + Clock) -> Result<bool, Error> {
    let options = Options { address: 0x10, gain: Gain::Eighth, exposure_ms: 100 };
    let mut sensor = Veml7700::new(Bind { bus }, clock, options);
    Ok(sensor.measure_light().await?.value.millilux < 10_000)
}
```

## Gain and exposure

More gain and a longer exposure give finer steps and end earlier. Some of the settings:

| Gain, exposure | One count | Ends at | It waits for a single value |
|---|---|---|---|
| `eighth`, 25 ms | 2.15 lx | 100,000 lx | 35 ms |
| `eighth`, 100 ms | 0.54 lx | 100,000 lx | 133 ms |
| `quarter`, 200 ms | 0.13 lx | about 12,300 lx | 263 ms |
| `one`, 100 ms | 0.067 lx | 4,404 lx | 133 ms |
| `two`, 800 ms | 0.0042 lx | 275 lx | 1,043 ms |

Start with `eighth`, as the maker does. The driver does not choose by itself.

## What it says

- **With `eighth` and `quarter`, every value goes through the maker's formula,** because the sensor is not linear in
  bright light: 10,000 lx from the plain factor are 14,800 lx. The maker says that it holds up to around 100,000 lx,
  so more than that is `AtLeast` 100,000 lx.
- With `one` and `two` the maker gives no formula, so more than 1,000 lx is `Uncertain`.
- Up to 3 counts can also be full darkness. They are `AtMost` with the value of 3 counts, and never 0 lx.
- The end of the range is `AtLeast`.
- The sensor has no flag for a new value, and keeps the old one until the next is done. The maker says that an exposure
  can take 30 % longer, so the driver always waits that long.
- The sensor has a number for what it is. Another device at the address is `WrongDevice`, and nothing is written to it.
- A sensor that lost its power has forgotten its settings. The driver reads them back, says `Restarted`, and sets it up
  again at the next call.
- Other errors: `NoAnswer`, `Bus`, `NotStarted`, and `Unsupported` for a setting that the sensor cannot have.

It uses no heap and no buffer. It does not use the white channel, the limits with their interrupt bits or the power
saving modes, and it turns those modes off.

## What was tested

On a computer with the simulated sensor: the tests that every light sensor has to pass, each gain and exposure
against the table of the application note, the formula against the maker's in floating point, a sensor that is as slow
as the maker allows, another part at its address, a loss of power and a failure of each transfer. For the ESP32 it was
built, and started in an emulator, which has no sensor, so no value came out of it there.

Not tested: a real sensor, real light, a real bus with its cables, and the ESP32 itself.

## Where the numbers come from

Vishay's datasheet "VEML7700", document 84286, Rev. 1.8 of 28 November 2024, and the application note "Designing the
VEML7700 Into an Application", document 84323, of 6 March 2025. The code is written for Auris, and nothing is copied
from other drivers.

## Licence

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), as you like.
