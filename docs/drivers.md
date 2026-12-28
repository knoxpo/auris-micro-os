# Drivers

A driver knows one kind of part: a button, a light, a sensor. It does not know which pin the part is on, which chip runs it, or that there is a kernel.

Three things meet in a program, and each knows only its own side:

| | Knows |
|---|---|
| The [board file](/docs/boards/board-files.md) | Which part is on which pin or bus, and which driver it needs |
| The driver | How to talk to the part |
| Your program | The name of the device |

The [board module](/docs/sdk/board-module.md) puts them together. So the wiring can change without a change in the program, and a driver can serve any chip that has the common traits of `embedded-hal` 1.0.

## The drivers that come with Auris

| Package | For | Reaches the part through |
|---|---|---|
| `auris-gpio-button` | A button | A pin |
| `auris-gpio-led` | A light, on or off | A pin |
| `auris-mock-indicator` | A light that stands for a pump or a valve on a test bench | A pin |
| `auris-vl53l0x` | The distance sensor VL53L0X | I2C |
| `auris-adc-voltage` | A voltage, also behind two resistors | Readings of the ADC |

**No driver has been tried with a real part yet.** All of them pass tests on the computer with simulated parts, and `board-test` passes on the ESP32 with nothing connected.

[Devices](/docs/sdk/devices.md) shows how to use each of them.

## A part without a driver here

The board file accepts only the drivers in this list, and `auris-i2c-device`. That one stands for any other part on an I2C bus, and gives your program the bus and the address. A driver that takes the `I2c` trait of `embedded-hal` 1.0 can use it. See [any other device on a bus](/docs/sdk/devices.md#any-other-device-on-a-bus).

There is no such way for other pins yet: `auris` gives a program [no pins by their number](/docs/sdk/board-module.md#no-pins-by-number).

[How a driver is made](/docs/drivers/inside.md) has the rules for a driver of your own.
