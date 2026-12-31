---
description: The pins that the devices are made of.
branch: main
code:
  - ports/esp32/chip/src/pin.rs
  - ports/esp32/kernel/src/adc.rs
---

# Pins

The other devices are made of these. They are public so that the board module can name them. A program has [no way to a pin by its number](../../../sdk/board-module.md#no-pins-by-number).

::api ports/esp32/chip/src/pin.rs Input
- new: `pull` says what the pin reads while nothing drives it.
- new.pin: The pin of the chip.
- new.pull: Its weak resistor.
- number.returns: Such as 32 for GPIO32.

::api ports/esp32/chip/src/pin.rs Output
- new.pin: The pin of the chip.
- new.high: The level that means off.

::api ports/esp32/chip/src/pin.rs Pull
- Pull: A weak resistor inside the chip, up or down, or none.
- Pull.None: The pin reads anything while nothing drives it.
- Pull.Up: It reads high then.
- Pull.Down: It reads low then.

::api ports/esp32/kernel/src/adc.rs AnalogPin
- new.pin: A pin of ADC1.
- millivolts.cx: The context of this thread.
- millivolts.returns: The voltage in thousandths of a volt, or why there is none.
