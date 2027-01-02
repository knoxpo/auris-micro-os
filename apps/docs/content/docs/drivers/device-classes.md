---
description: One interface for each kind of device, such as a light, so that a program stays the same with another part.
branch: main
code:
  - crates/device/src/lib.rs
  - crates/device/src/light/v1.rs
  - crates/device/src/light_sensor/v1.rs
  - crates/device/src/temperature/v1.rs
  - crates/device/src/humidity/v1.rs
  - crates/device/src/climate/v1.rs
  - crates/device/src/distance/v1.rs
  - crates/device/src/simulated.rs
  - crates/device/src/check.rs
  - crates/auris/src/wiring.rs
  - crates/auris/src/wiring/outside.rs
  - crates/auris/tests/devices.rs
  - drivers/pwm-led/src/lib.rs
  - tools/board/src/check/outside.rs
  - tools/board/src/module.rs
  - proposals/device-classes.md
---

# Kinds of devices

A program that blinks a light does not have to know which light it is. It can ask for the **kind** of device, such as "a light". Then the same program works with a light on a pin and with one on a PWM output.

This part is new, and its first version can still change. **It was only simulated:** it passes tests on the computer and in part in an emulator, and no real light and no real sensor was used.

## One program for every light

```rust
use auris::device::{Error, light::v1::Light, wait};

fn signal(cx: &ThreadCx, mut lamp: impl Light) -> Result<(), Error> {
    for _ in 0..3 {
        wait(lamp.turn(true))?;
        cx.sleep(Duration::from_millis(200));
        wait(lamp.turn(false))?;
        cx.sleep(Duration::from_millis(200));
    }
    Ok(())
}
```

`impl Light` means: anything that can do what a light can do. The light of the [board module](../sdk/board-module.md) fits, with `in_thread`:

```rust
signal(&cx, board.light.in_thread(&cx))?;
```

The program behind `in_thread` sees only a light, and not which part it is. `board.light.set(true)` still works too.

## What there is

| Name | Trait | What it can do | Drivers |
|---|---|---|---|
| `light.v1` | `light::v1::Light` | On and off | `auris-gpio-led`, `auris-pwm-led`, `auris-rgb-led` |
| `light.dim.v1` | `light::v1::Dim` | A brightness | `auris-pwm-led`, `auris-rgb-led` |
| `light.color.v1` | `light::v1::Color` | A colour | `auris-rgb-led` |
| `light.strip.v1` | `light::v1::Lights` | Many lights in a row, with colours | `auris-ws2812` |
| `light.bank.v1` | `light::v1::Lights` | Many lights without | None yet |
| `sensor.light.v1` | `light_sensor::v1::LightSensor` | One measurement of the light | `auris-bh1750`, `auris-veml7700` |
| `sensor.light.continuous.v1` | `light_sensor::v1::ContinuousLight` | One measurement after the other | `auris-bh1750`, `auris-veml7700` |
| `sensor.temperature.v1` | `temperature::v1::TemperatureSensor` | The temperature | `auris-ds18b20`, `auris-sht3x` |
| `sensor.humidity.v1` | `humidity::v1::HumiditySensor` | The humidity of the air | `auris-sht3x` |
| `sensor.climate.v1` | `climate::v1::ClimateSensor` | Both at the same moment | `auris-sht3x` |
| `sensor.distance.v1` | `distance::v1::DistanceSensor` | How far away something is | `auris-vl53l0x` |

A program lists everything that it needs, such as `impl Light + Dim`. If the part cannot do it, the program does not compile, and the message says what is missing:

```text
error[E0277]: `Lamp` cannot be dimmed
   = note: choose a driver that provides `light.dim.v1`
```

[Kinds of devices in detail](reference/device-classes/index.md) has every method.

## A light with a brightness

The driver `auris-pwm-led` makes a light of a [PWM output](../sdk/devices.md#pwm). It is a package beside `auris`, so [the project adds it](#a-driver-from-a-package) first. The board file then names it:

```toml
[devices.lamp]
class = "light.v1"
driver = "auris-pwm-led"
bind = { output = 13 }
frequency_hz = 1000
```

```rust
use auris::device::light::v1::{Brightness, Dim};

let mut lamp = board.lamp.in_thread(&cx);
wait(lamp.set_brightness(Brightness::percent(20)))?;
signal(&cx, &mut lamp)?;
```

- `set_brightness` does not turn the light on. The light is full at the start.
- The brightness is the light that comes out. To the eye, half of it looks much brighter than half.
- Above 0 a light never becomes dark, however small the brightness is.

## A light with a colour

The driver `auris-rgb-led` makes one light of three PWM outputs. It is also a package that the project adds:

```toml
[devices.mood]
class = "light.color.v1"
driver = "auris-rgb-led"
bind = { red = 32, green = 33, blue = 27 }
frequency_hz = 1000
```

```rust
use auris::device::light::v1::{Color, Rgb};

let mut mood = board.mood.in_thread(&cx);
wait(mood.set_color(Rgb::new(255, 80, 0)))?;
signal(&cx, &mut mood)?;
```

- `set_color` does not turn the light on. The light is white at the start.
- 255 is all of a colour. The brightness makes all three darker together.

## A strip of LEDs

The driver `auris-ws2812` is for LEDs in a row on one wire. It is also a package that the project adds:

```toml
[devices.shelf]
class = "light.strip.v1"
driver = "auris-ws2812"
bind = { data = 27 }
leds = 60
```

```rust
use auris::device::light::v1::{Lights, Rgb};

let mut shelf = board.shelf.in_thread(&cx);
wait(shelf.fill(Rgb::new(40, 20, 0)))?;
wait(shelf.write(10, &[Rgb::new(0, 0, 255); 5]))?;
```

- `fill` gives all LEDs one colour, and `write` gives some of them their own, from a number on that counts from 0.
- With `class = "light.v1"`, `"light.dim.v1"` or `"light.color.v1"`, the whole strip is one light, and fits the programs above.
- [`examples/lamp.rs`](../../../../../examples/lamp.rs) blinks with any light. `examples/esp32/lamp-pin`, `lamp-pwm` and `lamp-strip` build it, and differ only in the board file and the driver.
- [Its page](catalog/ws2812.md) shows how to connect one.

## A light sensor

Two drivers can be behind a light sensor: [`auris-bh1750`](../../../../../examples/packages/bh1750/README.md) and [`auris-veml7700`](../../../../../examples/packages/veml7700/README.md). **Both are only simulated: no real sensor was connected.** The project [adds one of them](#a-driver-from-a-package), and the board file names it:

```toml
[devices.room]                      [devices.room]
class = "sensor.light.v1"           class = "sensor.light.v1"
driver = "auris-bh1750"             driver = "auris-veml7700"
bind = { bus = "i2c0" }             bind = { bus = "i2c0" }
address = 0x23                      address = 0x10
resolution = "half-lux"             gain = "quarter"
                                    exposure_ms = 200
```

The two blocks are for two board files. The program is the same for both:

```rust
use auris::device::{light_sensor::v1::LightSensor, wait};

fn show(mut room: impl LightSensor) {
    match wait(room.measure_light()) {
        Ok(light) => println!("{} mlx, {:?}", light.value.millilux, light.quality),
        Err(error) => println!("no light value: {error:?}"),
    }
}
```

A program gives it the sensor of the board file, with `show(board.room.in_thread(&cx))`.

- A value is in thousandths of a lux. `quality` says `AtLeast` at the end of the range, `AtMost` for what cannot be told from darkness, and `Uncertain` for a value in doubt.
- What a part can measure differs. `light_limits()` says where its range ends and how long a value takes.
- [`examples/light.rs`](../../../../../examples/light.rs) is this program as a whole. `examples/esp32/light-bh1750` and `light-veml7700` build it, and differ only in the board file and the driver. It ran with both in the emulator, which has no sensor, so every measurement ended in an error there.

## A temperature or a distance

The sensors [DS18B20](catalog/ds18b20.md) and [VL53L0X](catalog/vl53l0x.md) have their drivers inside Auris. `measure` still works as before. With `in_thread`, they fit a program for any sensor of their kind:

```rust
use auris::device::{distance::v1::DistanceSensor, temperature::v1::TemperatureSensor};

fn show(mut room: impl TemperatureSensor, mut door: impl DistanceSensor) {
    match wait(room.measure_temperature()) {
        Ok(found) => println!(
            "{} thousandths of a degree, {:?}",
            found.value.millicelsius, found.quality
        ),
        Err(error) => println!("no temperature: {error:?}"),
    }
    match wait(door.measure_distance()) {
        Ok(found) => println!("{} mm", found.value.millimeters),
        Err(error) => println!("no distance: {error:?}"),
    }
}

show(board.room.in_thread(&cx), board.distance.in_thread(&cx));
```

- `quality` of a temperature says `AtMost` at the cold end of the range and `AtLeast` at the warm end: it is at least as cold or as hot as that. Humidity has no such ends, and is `Good` also at 0 and 100 %. With both at once, each value has its own quality.
- If nothing is there, or it is too near or too far, that is the error `NoValue` with the reason, and never a number.
- With several DS18B20 on one line, use `measure_at`. `in_thread` is for the only one.
- To keep the result of `in_thread` in a variable and then call `measure`, `drop` it first. Passed on directly, as here, it ends by itself.
- What only one part knows, such as the `signal` of the VL53L0X, comes from `measure`.
- The [SHT3x](catalog/sht3x.md#as-a-kind-of-device) measures temperature and humidity. A board file cannot name its driver yet, so the program makes it.

## A driver from a package

A board file can name the driver of any package that the `Cargo.toml` of the project names. The driver has to be made for version 2 of the [driver interface](../../../../../docs/packages.md#drivers-for-board-files).

```bash
auris add auris-pwm-led --path ../auris-micro-os/drivers/pwm-led
```

`--path` is the folder of the package on your computer. From a [registry](../cli/publish.md), it is `auris add` with the name alone, and the board file is the same. `auris add` then also writes the entry for [`auris-device`](../cli/add.md#one-copy-of-auris-device). The drivers of Auris for kinds of devices are not published yet. The whole way was tried with a registry that a test makes on one computer.

- **`class`** says which kind of device this place needs. If the driver does not have it, the build stops and names the line. Without `class`, the program gets everything that the driver provides.
- **`bind`, `address` and the options** depend on the driver. After you put in another driver, `auris board check` lists everything that has to change, and which options the new one has.
- **A strip can be one light.** With `class = "light.v1"`, a driver for `light.strip.v1` becomes a single light. No driver for a strip exists yet.

The program gets three ways to such a device:

| | Gives |
|---|---|
| `board.lamp.in_thread(&cx)` | The traits of its kind, for a thread |
| `board.lamp.in_task()` | The same for an [async task](#in-an-async-task) |
| `board.lamp.part_in_thread(&cx)` | The driver itself, with everything that only this part has |

Each call starts with a new driver, so call it once and keep the result. A program that uses `part_in_thread` can stop to compile with another part:

```rust
let mut part: board::lamp::Part = board.lamp.part_in_thread(&cx);
signal(&cx, &mut part)?;
```

## When something fails

```rust
match wait(board.light.in_thread(&cx).turn(true)) {
    Ok(()) => println!("on"),
    Err(error) => println!("nobody knows what the light shows: {error:?}"),
}
```

- All drivers use the same short list of errors, so the program does not depend on the part.
- After an error, `is_on()` of the trait is `None`. The next call that works brings everything that the program wanted before.
- `is_on()` is also `None` before the first `turn`, because a light with a chip of its own can still be on from before a restart.
- Nothing measures the light. `Some(true)` means that the pin or the part took the order.

## In an async task

The methods are async. In a thread, `wait` calls them. The device puts the thread to sleep meanwhile. In an [async task](../kernel/async-tasks.md), write `.await`. A device with a driver from a package has `in_task` for that, with the feature `async` of `auris`:

```rust
#[auris::task]
async fn blink(mut lamp: board::lamp::Device) {
    let mut lamp = lamp.in_task();
    let done = lamp.turn(true).await;
    println!("{done:?}");
}
```

While a driver waits for its part, the other tasks go on. The I2C bus of the board module is not async yet, so during a transfer all tasks of the thread wait. The devices with a driver inside Auris, such as `auris-gpio-led`, have only `in_thread`. The DS18B20, the VL53L0X and the SHT3x block their thread while they measure.

## Tests on the computer

With the feature `simulated` of `auris`, `auris::device::simulated` has pretended devices. Use it only for tests on the computer. `SimulatedLight` keeps what it was told, and fails if the test wants that. `SimulatedLightSensor`, `SimulatedClimateSensor` and `SimulatedDistanceSensor` give the answers that the test prepared.

`auris::device::check` has the tests that every driver of a kind has to pass. A driver of your own can use them too.

## What it costs

ESP32, a release for the smallest size, measured on 30 December 2026. Each row compares two programs that do the same. No program reserves more RAM.

| | Micro | Nano |
|---|---|---|
| `Light` through its trait, instead of `set` | 0 bytes of flash | 0 bytes |
| The same with `in_thread` | 16 bytes | 16 bytes |
| `auris-pwm-led` from the board file, on and off, instead of `set_duty_cycle` | 0 bytes | 4 bytes less |
| The same with a brightness | 92 bytes | 80 bytes |
| A made-up light sensor on I2C from the board file, instead of the same transfer in the program | 92 bytes | 68 bytes |

The two light sensors, measured the same day. Each program reads one value and prints it. "By hand" is the same transfers on the bus in the program, without a driver, so without its checks and, for the VEML7700, without the correction.

| Flash of the whole program | Micro | Nano |
|---|---|---|
| BH1750 by hand | 52,140 | 47,888 |
| The first driver for it, without the class | -68 | -64 |
| `auris-bh1750` from the board file | +604 | +620 |
| VEML7700 by hand | 52,228 | 47,976 |
| `auris-veml7700` from the board file | +2,132 | +2,144 |

The first driver is smaller than the program by hand because it does not set the measurement time of the BH1750, which is two transfers. No program reserves more RAM. On the stack, one measurement takes about 128 bytes more with the BH1750 and 272 with the VEML7700, without what the bus takes below.

The [proposal](../../../../../proposals/device-classes.md) says what comes next: the packages in the registry, an RGB LED and a strip.
