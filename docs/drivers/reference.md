# All driver names

A program meets a driver as a device with a name, such as `board.bell`. These are the types of such devices, and what they report. They are in `auris::wiring`.

| Name | What it is |
|---|---|
| [`AnalogError`](/docs/drivers/reference/devices.md#analogerror) | Why there is no voltage. |
| [`AnalogPin`](/docs/drivers/reference/devices.md#analogpin) | A pin that measures voltages. |
| [`Button`](/docs/drivers/reference/devices.md#button) | Reports when it is pressed, held for long, and let go. |
| [`ButtonEvent`](/docs/drivers/reference/devices.md#buttonevent) | What a button reports. |
| [`Distance`](/docs/drivers/reference/devices.md#distance) | What the sensor measured. |
| [`DistanceError`](/docs/drivers/reference/devices.md#distanceerror) | Why there is no distance. |
| [`DistanceSensor`](/docs/drivers/reference/devices.md#distancesensor) | Measures how far away something is. |
| [`I2cBus`](/docs/drivers/reference/devices.md#i2cbus) | A bus for any number of devices and threads. |
| [`I2cDevice`](/docs/drivers/reference/devices.md#i2cdevice) | A device on a bus, for a driver that the program brings. |
| [`I2cError`](/docs/drivers/reference/devices.md#i2cerror) | Why a transfer on a bus failed. |
| [`Indicator`](/docs/drivers/reference/devices.md#indicator) | A light that stands for a pump or a valve on a test bench. |
| [`Input`](/docs/drivers/reference/devices.md#input) | A pin as an input. |
| [`Light`](/docs/drivers/reference/devices.md#light) | A light, on or off. |
| [`NoDistance`](/docs/drivers/reference/devices.md#nodistance) | Why the sensor measured and got no distance. |
| [`Output`](/docs/drivers/reference/devices.md#output) | A pin as an output. |
| [`Pull`](/docs/drivers/reference/devices.md#pull) | A weak resistor inside the chip, up or down, or none. |
| [`Reading`](/docs/drivers/reference/devices.md#reading) | What a sensor measured, and when it was done. |
| [`ThreadBus`](/docs/drivers/reference/devices.md#threadbus) | A `I2cBus` in one thread. |
| [`Voltage`](/docs/drivers/reference/devices.md#voltage) | A voltage, and not how full a battery is. |
| [`VoltageInput`](/docs/drivers/reference/devices.md#voltageinput) | A voltage, such as that of a battery, on the pin itself or behind two resistors. |

The [packages behind them](/docs/drivers/reference/packages.md) are for programs and systems that use a driver without Auris.
