# auris-bh1750

A driver for the light sensor BH1750 from ROHM on an I2C bus. It is made for Auris Micro OS, and works with
anything else that has the traits of `embedded-hal` 1.0.

> **No real sensor was ever connected.** The driver passes tests with a simulated sensor, which was written
> from the same datasheet. Compare its numbers with a lux meter before you rely on them.

```rust
use auris_bh1750::{ADDRESS, Bh1750, Error, Light, Resolution};
use embedded_hal::{delay::DelayNs, i2c::I2c};

/// Measures once. `delay` can put the thread to sleep meanwhile.
fn is_dark<B: I2c>(bus: B, delay: &mut impl DelayNs) -> Result<bool, Error<B::Error>> {
    let mut sensor = Bh1750::new(bus, ADDRESS);
    let Light { millilux } = sensor.measure(Resolution::OneLux, delay)?;
    Ok(millilux < 10_000)
}
```

In a project of Auris, name the sensor in the board file with the driver `auris-i2c-device`. For a device
`light`, the bus is then `board.light.bus.in_thread(&cx)` and the address `board.light.address`. `delay` is
a small type of your own that calls `cx.sleep`.

| | |
|---|---|
| Address | `ADDRESS`, `0x23`, if the pin ADDR is low. `OTHER_ADDRESS`, `0x5C`, if it is high |
| `measure` | Measures once, then the sensor sleeps |
| `start`, `read` | Measures again and again. `read` gives the newest result and does not wait |
| `sleep` | Ends that. The sensor then needs almost no current |
| Result | Thousandths of a lux as a whole number, without floating point |
| Memory | 80 bytes of stack on the ESP32, without the bus and the delay below it. No heap |
| Who may call it | Any thread. Never an interrupt handler |

| Resolution | Longest time for one measurement | Ends at about |
|---|---|---|
| `HalfLux`, 0.5 lx | 180 ms | 27,300 lx |
| `OneLux`, 1 lx. ROHM recommends it | 180 ms | 54,600 lx |
| `FourLux`, 4 lx | 24 ms | 54,600 lx |

`measure` and `start` wait this long in your `delay`. `Resolution::wait_ms` has the number, for the time
between two calls of `read`.

## Errors

| Error | Means |
|---|---|
| `Bus` | The bus failed, or nothing answered at the address. Call `start` again before the next `read` |
| `WrongAddress` | The sensor cannot have this address. Nothing was sent |
| `NotStarted` | `read` without `start` before it |
| `TooBright` | The sensor is at the end of its range |

## Good to know

- **A sensor that loses its power for a moment between two calls of `read` can answer 0, as in the dark.** It
  does not tell the two apart. `measure` starts anew each time, so use that if the power is not sure.
- The sensor has no number that says what it is. Another device at the same address is not noticed.
- The datasheet allows the sensor to be 20 % off at 1000 lx. A window in front of it takes away light too, and
  the driver does not make up for that.

## What was tested

On a computer with the simulated sensor: both addresses, each resolution, every count that the sensor can send,
a failure of each transfer, and the end of the range. For the ESP32, the driver was built in a project of
Auris, which ran in an emulator, also with a simulated sensor.

Not tested: a real sensor, real light, a real bus with its cables, and the ESP32 itself.

## Where the numbers come from

ROHM's datasheet "BH1750FVI", No. 11046EDT01, 2011.11, Rev. D. The code is written for Auris, and nothing is
copied from other drivers.

## Licence

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), as you like.
