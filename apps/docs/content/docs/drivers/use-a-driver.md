---
description: Step by step from a part on your desk to a value in your program, with a driver that exists already.
branch: main
code:
  - examples/esp32/page-examples/src/driver_guides.rs
  - examples/packages/opt3001/src/lib.rs
  - examples/packages/sht3x/src/lib.rs
  - crates/auris/src/wiring.rs
  - tools/board/src/check/outside.rs
---

# Use a driver

**Your part is in [All drivers](catalog/index.md)?** Then its page has everything, from the install to a whole program. This page is about which way fits any part.

Look first for a driver that exists. There are four places, and the first one that has yours is the shortest way:

| The driver is | What you do | Example |
|---|---|---|
| In Auris | [Name it in the board file](#a-driver-of-auris) | A button, a light, a VL53L0X |
| A package made for Auris | [Add it, then name it in the board file](#a-driver-from-a-package) | `auris-pwm-led`, `auris-bh1750` |
| Any Rust crate for `embedded-hal` 1.0 | [Add it, and give it the bus in your program](#a-crate-that-does-not-know-auris) | Most drivers on crates.io |
| C source | [Port it](port-c.md) | The code of the maker |

If there is none, `auris driver new` starts one. [Create a driver](create.md) shows how.

## Before you start

You need [a project](../cli/first-project.md), and from the datasheet of the part:

- its voltage. The pins of the ESP32 take 3.3 V and no more
- how it is connected: a pin, I2C, SPI, 1-Wire or a serial line
- for I2C, its address with 7 bits. Some datasheets print it with 8, which is twice as much

## A driver of Auris

**1. Describe the wiring** in the board file:

```toml
[devices.bell]
driver = "auris-gpio-button"
bind = { input = 32 }           # the button is between this pin and ground
active_low = true
pull = "up"
```

[Board files](../boards/board-files.md#drivers) lists every driver with its settings.

**2. Check it.** This needs no board, and finds a wrong pin before you solder:

```bash
auris board check
```

**3. Use the name** in the program, as `board.bell`. [Devices](../sdk/devices.md) has an example for each driver.

## A driver from a package

**1. Add the package.** Without a published version, give its folder:

```bash
auris add acme-opt3001 --path ../acme-opt3001
```

`auris add` [shows what comes along](../cli/add.md) and asks before it changes the project.

**2. Name it in the board file**, with the kind of device that your program needs:

```toml
[buses.i2c0]
type = "i2c"
bind = { sda = 21, scl = 22 }
frequency_hz = 100000
pull_up_ohms = 4700

[devices.porch]
class = "sensor.light.v1"
driver = "acme-opt3001"
bind = { bus = "i2c0" }
address = 0x44
exposure = "short"              # an option of this driver
```

**3. Write the program for the kind**, and not for the part:

```rust
use auris::device::{light_sensor::v1::LightSensor, wait};

fn show(mut porch: impl LightSensor) {
    match wait(porch.measure_light()) {
        Ok(light) => println!("{} mlx, {:?}", light.value.millilux, light.quality),
        Err(error) => println!("no light value: {error:?}"),
    }
}
```

```rust
show(board.porch.in_thread(&cx));
```

For another light sensor, change the board file and nothing else. [Kinds of devices](device-classes.md) has the details, also for async tasks.

## A crate that does not know Auris

Most drivers on crates.io take a bus with the trait `I2c` or `SpiDevice` of `embedded-hal` 1.0. They work as they are. The board file only says where the part is:

```toml
[devices.climate]
driver = "auris-i2c-device"
bind = { bus = "i2c0" }
address = 0x45
```

The program makes the driver. `in_thread` gives it the bus, and `ThreadClock` is a delay that lets other threads run:

```rust
use auris::wiring::ThreadClock;
use auris_sht3x::Sht3x;

let mut clock = ThreadClock::new(&cx);
let mut climate = Sht3x::new(board.climate.bus.in_thread(&cx), board.climate.address);
match climate.measure(&mut clock) {
    Ok(reading) => println!("{} thousandths of a degree", reading.millicelsius),
    Err(error) => println!("no reading: {error:?}"),
}
```

| The crate wants | Give it |
|---|---|
| `embedded_hal::i2c::I2c` | `board.name.bus.in_thread(&cx)`, with [`auris-i2c-device`](reference/devices/i2c.md) |
| `embedded_hal::spi::SpiDevice` | `board.name.in_thread(&cx)`, with [`auris-spi-device`](reference/devices/spi.md) |
| `embedded_hal::delay::DelayNs` | `ThreadClock::new(&cx)` |
| `embedded_hal::pwm::SetDutyCycle` | `board.name`, with [`auris-pwm`](reference/devices/pwm.md) |
| `embedded_io::Read` and `Write` | `board.uart1.in_thread(&cx, limit)`. See [serial lines](serial-lines.md#with-other-packages) |
| `InputPin` or `OutputPin` | Not possible in a program: it gets [no pins by their number](../sdk/board-module.md#no-pins-by-number). [Port the crate](port-rust.md), so that the board file gives it the pin |
| The traits of `embedded-hal` 0.2 | Does not fit. Look for a newer version of the crate |

If the board file should name such a driver, or a program should work with other parts too, [port it](port-rust.md).

## If it does not work

| What you see | Look at |
|---|---|
| `the project has no driver ...` | The package is not in `Cargo.toml`. Run `auris add` |
| `... was made for version 1 of the driver interface` | A board file cannot name it. Use it as [a crate that does not know Auris](#a-crate-that-does-not-know-auris) |
| `... cannot have the address 0x10, only: ...` | The address in the datasheet, and the pins of the part that choose it |
| `NoAnswer`, or `NoDevice` on the bus | Power, ground, SDA and SCL swapped, the address |
| `WrongDevice` | Another part has this address |
| `Bus`, `ClockStuck` or `DataStuck` | The pull-up resistors, and the length of the cables |
| Only `0xFF` or `0x00` on SPI | SPI cannot notice that a part is missing. Check the chip select and `mode` |

[Kinds of devices in detail](reference/device-classes/index.md) and [Devices in detail](reference/devices/index.md) explain every error.
