# All drivers

Each driver has a page with the same steps: install it, connect the part, configure it, and run a whole program.

| For | Package | Connected by | Install |
|---|---|---|---|
| [Button](/docs/drivers/catalog/gpio-button.md) | `auris-gpio-button` | A pin | Nothing to do |
| [Light](/docs/drivers/catalog/gpio-led.md) | `auris-gpio-led` | A pin | Nothing to do |
| [Light with a brightness](/docs/drivers/catalog/pwm-led.md) | `auris-pwm-led` | PWM | `auris add` |
| [Distance sensor VL53L0X](/docs/drivers/catalog/vl53l0x.md) | `auris-vl53l0x` | I2C | Nothing to do |
| [Voltage](/docs/drivers/catalog/adc-voltage.md) | `auris-adc-voltage` | The ADC | Nothing to do |
| [Temperature sensor DS18B20](/docs/drivers/catalog/ds18b20.md) | `auris-ds18b20` | 1-Wire | Nothing to do |
| [Light sensor BH1750](/docs/drivers/catalog/bh1750.md) | `auris-bh1750` | I2C | `auris add` |
| [Light sensor VEML7700](/docs/drivers/catalog/veml7700.md) | `auris-veml7700` | I2C | `auris add` |
| [Temperature and humidity sensor SHT3x](/docs/drivers/catalog/sht3x.md) | `auris-sht3x` | I2C | `auris add` |
| [PWM output](/docs/drivers/catalog/pwm.md) | `auris-pwm` | A pin | Nothing to do |
| [Pulse input](/docs/drivers/catalog/pulse-input.md) | `auris-pulse-input` | A pin | Nothing to do |
| [Any other device on I2C](/docs/drivers/catalog/i2c-device.md) | `auris-i2c-device` | I2C | Nothing to do |
| [Any other device on SPI](/docs/drivers/catalog/spi-device.md) | `auris-spi-device` | SPI | Nothing to do |

- **Nothing to do** means that the driver comes with Auris. An entry in the board file switches it on, and a program carries only the drivers that it names.
- **`auris add`** means that the project adds a package first. None of these is in a marketplace yet, so the command takes it from the repository on GitHub. Each page has the whole line.

A device on a serial line needs no driver here: see [serial lines](/docs/drivers/serial-lines.md). For a part that is not in this list, see [Use a driver](/docs/drivers/use-a-driver.md), or [create one](/docs/drivers/create.md).

**No driver was tried with a real part yet.** [Testing](/docs/drivers/testing.md) says what was tested.
