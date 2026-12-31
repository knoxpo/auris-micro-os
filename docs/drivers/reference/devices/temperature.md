# Temperature

The sensor DS18B20 on a 1-Wire bus. [A temperature](/docs/sdk/devices.md#a-temperature) shows it in use. **No real part was tried yet.**

To install, connect and configure it, see the page of [the DS18B20](/docs/drivers/catalog/ds18b20.md).

## `TemperatureSensor`

```rust
pub struct TemperatureSensor { /* private */ }
```

The temperature sensor DS18B20. It needs its own power line.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/wiring/one_wire.rs#L41)

### `TemperatureSensor::measure`

```rust
pub fn measure(&mut self, cx: &ThreadCx) -> Result<Reading<Temperature>, TemperatureError>
```

Measures once, if this is the only device on its bus. The thread sleeps for up to 750 ms, or a
second if the sensor stops halfway, and other threads cannot use the bus meanwhile. Without a
sensor it fails at once, and one that comes back works at the next call.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `cx` | `&ThreadCx` | The context of this thread, which sleeps meanwhile. |

**Returns** `Result<Reading<Temperature>, TemperatureError>`

The temperature and when it was measured, or why there is none.

### `TemperatureSensor::measure_at`

```rust
pub fn measure_at(
    &mut self,
    cx: &ThreadCx,
    address: OneWireAddress,
) -> Result<Reading<Temperature>, TemperatureError>
```

The same for the sensor with this address, if there are several devices on the bus.

**Parameters**

| Name | Type | What it is |
|---|---|---|
| `cx` | `&ThreadCx` | The context of this thread, which sleeps meanwhile. |
| `address` | `OneWireAddress` | That of the sensor. [`OneWireSearch`](/docs/drivers/reference/devices/one-wire.md) finds it. |

**Returns** `Result<Reading<Temperature>, TemperatureError>`

As for `measure`.

```rust
fn water(cx: &ThreadCx, sensor: &mut TemperatureSensor) {
    match sensor.measure(cx) {
        Ok(reading) => println!("{} thousandths of a degree", reading.value.millicelsius),
        Err(error) => println!("no temperature: {error:?}"),
    }
}
```

## `Temperature`

```rust
pub struct Temperature {
    pub millicelsius: i32,
}
```

What the sensor measured.

**Fields**

| Name | Type | What it is |
|---|---|---|
| `millicelsius` | `i32` | Thousandths of a degree Celsius, from -55,000 to 125,000. The sensor has steps of 62.5, and its maker promises 500 between -10 and 85 degrees. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/ds18b20/src/lib.rs#L42)

## `TemperatureError`

```rust
pub enum TemperatureError {
    Bus(BusError),
    WrongDevice,
    NoPower,
    Timeout,
    Restarted,
}
```

Why there is no temperature.

**Variants**

| Name | What it is |
|---|---|
| `Bus` | The bus failed, nobody answered, or the answer arrived damaged. Two sensors that answer at once look like this too. |
| `WrongDevice` | Something answers, but not as a DS18B20 does. |
| `NoPower` | The sensor takes its power from the data line. This driver cannot give it enough. Connect its power pin. |
| `Timeout` | It did not finish within a second. |
| `Restarted` | It lost its power while it measured. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/drivers/ds18b20/src/lib.rs#L50)
