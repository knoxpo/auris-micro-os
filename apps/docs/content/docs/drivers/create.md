---
description: Start a driver with one command, change it to your part, test it, and name it in a board file.
branch: main
code:
  - examples/packages/opt3001/Cargo.toml
  - examples/packages/opt3001/src/lib.rs
  - examples/packages/opt3001/src/tests.rs
  - crates/device/src/light_sensor/v1.rs
  - crates/device/src/check.rs
  - tools/board/src/package.rs
  - tools/cli/src/driver.rs
---

# Create a driver

This guide makes a driver for the light sensor OPT3001 on I2C. At the end, a board file can name it, and every program for a light sensor works with it. The finished package is [`examples/packages/opt3001`](../../../../../examples/packages/opt3001).

**It was only simulated: no real sensor was connected.** Its registers and times are written down from memory, so compare them with the datasheet before you use it for more than learning.

```steps The way to a driver
# Choose the kind of device
# Start with auris driver new
# Say in Cargo.toml what your part needs
# Talk to the part
# * Fill in the trait of the kind
# Test it with a pretended part
# Name it in a board file
```

## 1. Does it fit?

A board file can name a driver of your own only if both are true:

| | Works | Does not work yet |
|---|---|---|
| **Its kind** | A light, or a light sensor. [What there is](device-classes.md#what-there-is) | Any other, such as a temperature or a motor |
| **Its connection** | Pins, PWM, and one I2C bus | SPI, ADC, 1-Wire, a serial line, a pulse input |

For a light, use `--kind light` or `--kind dimmable-light` in the next step. For any other part, use `--kind i2c` or `--kind spi`. You then get a plain Rust crate for `embedded-hal` 1.0, and your program makes the driver, as with [a crate that does not know Auris](use-a-driver.md#a-crate-that-does-not-know-auris). For C code, see [Port a C driver](port-c.md).

## 2. Start with a template

In a folder beside your projects:

```bash
auris driver new acme-opt3001 --kind light-sensor
cd acme-opt3001
auris driver test
```

Take a prefix of your own instead of `acme`. The names with `auris-` belong to Auris.

You have a whole driver now, with tests that pass, for a part that does not exist. From here on, you change it to your part, and run the tests after each step. This finds every place:

```bash
grep -rn CHANGE Cargo.toml src
```

[auris driver](../cli/driver.md) lists the files and the other kinds.

**Begin with `Cargo.toml`.** It says what the driver is. `auris build` reads it, and no Rust code runs for that:

```toml
[package.metadata.auris]
schema = 1
kind = "driver"
adi = 2                         # board files need version 2 of the driver interface
device = "Opt3001"              # the name of your type
provides = ["sensor.light.v1"]  # the kind of device
stack_bytes = 256               # the most stack that your functions take
heap = false

[package.metadata.auris.bind.bus]
type = "i2c"
addresses = [0x44, 0x45, 0x46, 0x47]

[package.metadata.auris.options.exposure]
type = "choice"
values = ["short", "long"]
default = "long"
```

[The manifest](reference/manifest.md) explains every setting. Leave the path to `auris-device` as it is: it has to be the same Auris as in the project, because a program can hold only one.

## 3. The type and `new`

The template has them already. The board module writes the call of `new` for every driver in the same way, so these names are fixed:

| Name | Is |
|---|---|
| `Bind` | One field for each table `bind.<name>` |
| `Options` | One field for each option, and `address` for a part on I2C |
| `Exposure` | An enum for the option `exposure`, with `Short` for `"short"` |
| `Opt3001<B, T>` | The `device`. First come the bindings, then the clock |

```rust
/// What it is connected to.
#[derive(Debug)]
pub struct Bind<B> {
    pub bus: B,
}

/// How long one measurement takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exposure {
    /// 100 ms.
    Short,
    /// 800 ms, with less noise.
    Long,
}

/// What the board file chooses.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub address: u8,
    pub exposure: Exposure,
}

/// An OPT3001 on the bus `B`, with the clock `T`.
#[derive(Debug)]
pub struct Opt3001<B, T> {
    bus: B,
    clock: T,
    options: Options,
}
```

`new` keeps everything and does nothing on the bus. The part may not have power yet:

```rust
impl<B: I2c, T: DelayNs + Clock> Opt3001<B, T> {
    /// Does nothing on the bus yet.
    pub fn new(bind: Bind<B>, clock: T, options: Options) -> Self {
        Self {
            bus: bind.bus,
            clock,
            options,
        }
    }
```

`I2c` and `DelayNs` are those of `embedded-hal-async`. `Clock` is from `auris-device`, and says what time it is.

## 4. Talk to the part

This is where your part comes in. Write the numbers of the datasheet down once, with names, in place of those of the template:

```rust
const RESULT: u8 = 0x00;
const CONFIG: u8 = 0x01;
const DEVICE_ID: u8 = 0x7F;
```

Then one function reads a register and one writes it. `Error::i2c` turns any error of a bus into one that programs know:

```rust
    async fn read(&mut self, register: u8) -> Result<u16, Error> {
        let mut answer = [0; 2];
        self.bus
            .write_read(self.options.address, &[register], &mut answer)
            .await
            .map_err(Error::i2c)?;
        Ok(u16::from_be_bytes(answer))
    }

    async fn write(&mut self, register: u8, value: u16) -> Result<(), Error> {
        let [high, low] = value.to_be_bytes();
        self.bus
            .write(self.options.address, &[register, high, low])
            .await
            .map_err(Error::i2c)
    }
```

Use `write_read` where the two belong together. Between two calls, another thread can use the bus.

Keep the arithmetic in a function without a bus. It is easy to test, and whole numbers are smaller than `f32`:

```rust
/// The upper 4 bits are the range, and the others count its steps. The finest step is 0.01 lx.
const fn light_of(result: u16) -> Illuminance {
    let (range, steps) = (result >> 12, result as u32 & 0xFFF);
    Illuminance {
        millilux: (steps * 10) << range,
    }
}
```

## 5. The trait of the kind

This is what programs call. [`LightSensor`](reference/device-classes/light-sensor.md) says what each method has to do, also after an error:

```rust
impl<B: I2c, T: DelayNs + Clock> LightSensor for Opt3001<B, T> {
    fn light_limits(&self) -> LightLimits {
        LightLimits::new(FINEST, MOST, self.wait_ms())
    }

    async fn measure_light(&mut self) -> Result<Reading<Illuminance>, Error> {
        if self.read(DEVICE_ID).await? != OPT3001 {
            return Err(Error::WrongDevice);
        }
        let config = match self.options.exposure {
            Exposure::Short => MEASURE_ONCE,
            Exposure::Long => MEASURE_ONCE | LONG,
        };
        self.write(CONFIG, config).await?;
        self.clock.delay_ms(self.wait_ms()).await;

        let state = self.read(CONFIG).await?;
        if state & READY == 0 {
            return Err(Error::Timeout);
        }
        let (light, quality) = match light_of(self.read(RESULT).await?) {
            _ if state & OVERFLOW != 0 => (MOST, Quality::AtLeast),
            light if light < FINEST => (FINEST, Quality::AtMost),
            light => (light, Quality::Good),
        };
        Ok(Reading::new(light, self.clock.now(), quality))
    }
}
```

- **Ask who is there first,** if the part has a number for that. Do not write to a stranger.
- **Set it up each time.** A part that lost its power then works at the next call.
- **Wait only with the clock and the bus** that you got. Anything else panics in `wait`.
- **Never invent a value.** Too dark is `AtMost`, too bright is `AtLeast`, and everything else is an error.

[The rules](inside.md) has the whole list.

## 6. Test it without the part

Change the pretended part in `src/tests.rs` too. It is a struct that answers as the datasheet says. It is the bus and the clock at once, so that time passes for it too:

```rust
/// The bus and the clock of the driver are the same thing here, so time passes for the sensor too.
#[derive(Clone)]
struct Part(Rc<RefCell<Sensor>>);
```

[The whole one](../../../../../examples/packages/opt3001/src/tests.rs) has about 100 lines. Then `auris-device` tests the rules of the kind for you:

```rust
#[test]
fn it_passes_the_checks_of_its_class() {
    for exposure in [Exposure::Short, Exposure::Long] {
        check::light_sensor(
            || driver(exposure),
            |driver, broken| driver.bus.0.borrow_mut().broken = broken,
            |driver, light| driver.bus.0.borrow_mut().light = light,
        );
    }
}
```

The three functions make a new driver, break the part, and set the light. [Checks for drivers](testing/checks.md) has one for each kind. Add tests for what only your part does:

```rust
#[test]
fn another_part_at_the_address_is_no_light_sensor() {
    let mut driver = driver(Exposure::Short);
    driver.bus.0.borrow_mut().device_id = 0x1234;
    assert_eq!(wait(driver.measure_light()), Err(Error::WrongDevice));
}
```

```bash
auris driver test
```

## 7. Name it in a board file

In your project:

```bash
auris add acme-opt3001 --path ../acme-opt3001
```

```toml
[devices.porch]
class = "sensor.light.v1"
driver = "acme-opt3001"
bind = { bus = "i2c0" }
address = 0x44
exposure = "short"
```

```bash
auris board check
```

A wrong setting is an error with its line, and with what your `Cargo.toml` allows:

```text
error: boards/esp32-devkit-v1.toml:18: HW-008: acme-opt3001 cannot have the address 0x10, only: 0x44, 0x45, 0x46, 0x47
boards/esp32-devkit-v1.toml:19: exposure of acme-opt3001 has to be: short, long; long if it is missing
```

In the program, it is a light sensor like any other:

```rust
show(board.porch.in_thread(&cx));
```

[Use a driver](use-a-driver.md#a-driver-from-a-package) has the function `show`. `auris build` then compiles your driver for the chip.

## 8. Try the real part

A simulated part has the same mistakes as your reading of the datasheet. So connect the real one, and look at:

- values that you can compare, such as with another meter
- the part pulled off while the program runs, and connected again
- the ends of its range

Write in the README what you tried and what not. After that, [`auris publish`](../cli/publish.md) puts the package into a marketplace. A driver with `auris-device` from a folder cannot be published: that page says which address it needs, and that this address does not work yet.
