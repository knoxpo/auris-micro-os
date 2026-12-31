# Driver reference

| Part | For |
|---|---|
| [Devices](/docs/drivers/reference/devices.md) | What a program gets from the board file, such as `board.bell` |
| [Kinds of devices](/docs/drivers/reference/device-classes.md) | The traits, values and errors that all drivers of a kind share |
| [Driver packages](/docs/drivers/reference/packages.md) | The drivers themselves, for use without Auris too |
| [The manifest](/docs/drivers/reference/manifest.md) | What a driver says about itself in `Cargo.toml` |

Each page has the signature of each call, its parameters, what it returns, and the errors. How to install, connect and configure a part is in [All drivers](/docs/drivers/catalog.md).

## All names

| Name | What it is |
|---|---|
| [`AnalogError`](/docs/drivers/reference/devices/voltage.md#analogerror) | Why there is no voltage. |
| [`AnalogPin`](/docs/drivers/reference/devices/pins.md#analogpin) | A pin that measures voltages. |
| [`Button`](/docs/drivers/reference/devices/button.md#button) | Reports when it is pressed, held for long, and let go. |
| [`ButtonEvent`](/docs/drivers/reference/devices/button.md#buttonevent) | What a button reports. |
| [`device::Clock`](/docs/drivers/reference/device-classes/for-drivers.md#deviceclock) | Says what time it is. |
| [`device::Error`](/docs/drivers/reference/device-classes.md#deviceerror) | Why a device did not do what it was told. |
| [`device::InThread`](/docs/drivers/reference/device-classes/for-drivers.md#deviceinthread) | Makes a bus or a clock that puts the thread to sleep fit a driver, which is async. |
| [`device::Quality`](/docs/drivers/reference/device-classes.md#devicequality) | How far a value can be trusted. |
| [`device::Reading`](/docs/drivers/reference/device-classes.md#devicereading) | What a sensor measured. |
| [`device::Reason`](/docs/drivers/reference/device-classes.md#devicereason) | Why a part measured and got no value. |
| [`device::Time`](/docs/drivers/reference/device-classes.md#devicetime) | Microseconds since the start of the chip. |
| [`device::wait`](/docs/drivers/reference/device-classes.md#devicewait) | Calls a device from a thread, such as `wait(lamp.turn(true))`. |
| [`Distance`](/docs/drivers/reference/devices/distance.md#distance) | What the sensor measured. |
| [`DistanceError`](/docs/drivers/reference/devices/distance.md#distanceerror) | Why there is no distance. |
| [`DistanceSensor`](/docs/drivers/reference/devices/distance.md#distancesensor) | Measures how far away something is. |
| [`I2cBus`](/docs/drivers/reference/devices/i2c.md#i2cbus) | A bus for any number of devices and threads. |
| [`I2cDevice`](/docs/drivers/reference/devices/i2c.md#i2cdevice) | A device on a bus, for a driver that the program brings. |
| [`I2cError`](/docs/drivers/reference/devices/i2c.md#i2cerror) | Why a transfer on a bus failed. |
| [`Input`](/docs/drivers/reference/devices/pins.md#input) | A pin as an input. |
| [`Light`](/docs/drivers/reference/devices/light.md#light) | A light, on or off. |
| [`light_sensor::v1::ContinuousLight`](/docs/drivers/reference/device-classes/light-sensor.md#lightsensorv1continuouslight) | `sensor.light.continuous.v1`: measures light again and again. |
| [`light_sensor::v1::Illuminance`](/docs/drivers/reference/device-classes/light-sensor.md#lightsensorv1illuminance) | How much light falls on the sensor. |
| [`light_sensor::v1::LightLimits`](/docs/drivers/reference/device-classes/light-sensor.md#lightsensorv1lightlimits) | What a light sensor can measure, with the settings that it has. |
| [`light_sensor::v1::LightSensor`](/docs/drivers/reference/device-classes/light-sensor.md#lightsensorv1lightsensor) | `sensor.light.v1`: measures light. |
| [`light::v1::AsOne`](/docs/drivers/reference/device-classes/light.md#lightv1asone) | A whole strip or bank as one light, for a program that knows only a single one. |
| [`light::v1::Brightness`](/docs/drivers/reference/device-classes/light.md#lightv1brightness) | How much light comes out, and not what the eye sees: half of it looks much brighter than half. |
| [`light::v1::Color`](/docs/drivers/reference/device-classes/light.md#lightv1color) | `light.color.v1`: a light with a colour. |
| [`light::v1::Dim`](/docs/drivers/reference/device-classes/light.md#lightv1dim) | `light.dim.v1`: a light with a brightness. |
| [`light::v1::Light`](/docs/drivers/reference/device-classes/light.md#lightv1light) | `light.v1`: a light, on or off. |
| [`light::v1::Lights`](/docs/drivers/reference/device-classes/light.md#lightv1lights) | `light.strip.v1` with the value `Rgb`, and `light.bank.v1` with `Brightness`: many lights in a row. |
| [`light::v1::LightValue`](/docs/drivers/reference/device-classes/for-drivers.md#lightv1lightvalue) | What one light of a strip or a bank can show: `Rgb` or `Brightness`. |
| [`light::v1::Rgb`](/docs/drivers/reference/device-classes/light.md#lightv1rgb) | How much of each colour, where 255 is all of it. |
| [`light::v1::Wanted`](/docs/drivers/reference/device-classes/for-drivers.md#lightv1wanted) | For a driver of one light: what the program wants, and what the light accepted. |
| [`LostInput`](/docs/drivers/reference/devices/uart.md#lostinput) | What is missing at one place of the input. |
| [`NoDistance`](/docs/drivers/reference/devices/distance.md#nodistance) | Why the sensor measured and got no distance. |
| [`OneWire`](/docs/drivers/reference/devices/one-wire.md#onewire) | A 1-Wire bus, for any number of devices and threads. |
| [`OneWireAddress`](/docs/drivers/reference/devices/one-wire.md#onewireaddress) | What the maker has burned into each device. |
| [`OneWireError`](/docs/drivers/reference/devices/one-wire.md#onewireerror) | Why something on a 1-Wire bus failed. |
| [`OneWireSearch`](/docs/drivers/reference/devices/one-wire.md#onewiresearch) | Finds the addresses of all devices, one with each `next`. |
| [`OneWireTrait`](/docs/drivers/reference/devices/one-wire.md#onewiretrait) | A 1-Wire bus on which this program is the master. |
| [`Output`](/docs/drivers/reference/devices/pins.md#output) | A pin as an output. |
| [`Parity`](/docs/drivers/reference/devices/uart.md#parity) | A bit after each byte that shows whether one of the others was damaged. |
| [`Pull`](/docs/drivers/reference/devices/pins.md#pull) | A weak resistor inside the chip, up or down, or none. |
| [`Pulse`](/docs/drivers/reference/devices/pulse.md#pulse) | How long a pin was high or low. |
| [`PulseError`](/docs/drivers/reference/devices/pulse.md#pulseerror) | Why there are no pulses. |
| [`PulseInput`](/docs/drivers/reference/devices/pulse.md#pulseinput) | Measures how long a pin is high and low. |
| [`PwmOutput`](/docs/drivers/reference/devices/pwm.md#pwmoutput) | An output that is on for a part of each period, such as for a fan, a servo or the brightness of a light. |
| [`Reading`](/docs/drivers/reference/devices.md#reading) | What a sensor measured, and when it was done. |
| [`SpiBus`](/docs/drivers/reference/devices/spi.md#spibus) | The lines that several devices share. |
| [`SpiDevice`](/docs/drivers/reference/devices/spi.md#spidevice) | A device on a bus, with its own chip select, speed and mode. |
| [`SpiError`](/docs/drivers/reference/devices/spi.md#spierror) | Why a transfer failed. |
| [`TaskBus`](/docs/drivers/reference/device-classes/for-drivers.md#taskbus) | The bus of a driver in an async task. |
| [`TaskClock`](/docs/drivers/reference/device-classes/for-drivers.md#taskclock) | The clock of a driver in an async task. |
| [`Temperature`](/docs/drivers/reference/devices/temperature.md#temperature) | What the sensor measured. |
| [`TemperatureError`](/docs/drivers/reference/devices/temperature.md#temperatureerror) | Why there is no temperature. |
| [`TemperatureSensor`](/docs/drivers/reference/devices/temperature.md#temperaturesensor) | The temperature sensor DS18B20. |
| [`ThreadBus`](/docs/drivers/reference/devices/i2c.md#threadbus) | A `I2cBus` in one thread. |
| [`ThreadClock`](/docs/drivers/reference/device-classes/for-drivers.md#threadclock) | The clock of a driver in a thread. |
| [`ThreadOneWire`](/docs/drivers/reference/devices/one-wire.md#threadonewire) | A `OneWireBus` while one thread has it. |
| [`ThreadSpi`](/docs/drivers/reference/devices/spi.md#threadspi) | A `SpiDevice` in one thread. |
| [`ThreadUart`](/docs/drivers/reference/devices/uart.md#threaduart) | A `Uart` in one thread, with the traits `Read` and `Write` of `embedded-io`. |
| [`Uart`](/docs/drivers/reference/devices/uart.md#uart) | A device on a serial line. |
| [`UartError`](/docs/drivers/reference/devices/uart.md#uarterror) | Why nothing, or not everything, was read or sent. |
| [`Voltage`](/docs/drivers/reference/devices/voltage.md#voltage) | A voltage, and not how full a battery is. |
| [`VoltageInput`](/docs/drivers/reference/devices/voltage.md#voltageinput) | A voltage, such as that of a battery, on the pin itself or behind two resistors. |
| [`Wave`](/docs/drivers/reference/devices/pulse.md#wave) | A signal that repeats, such as that of PWM. |
