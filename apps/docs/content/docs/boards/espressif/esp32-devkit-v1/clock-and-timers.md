---
description: How the processor gets to 240 MHz, how exact that is, and the two timers.
branch: main
code:
  - ports/esp32/chip/src/clock.rs
  - ports/esp32/chip/src/timer.rs
  - ports/esp32/chip/src/second_timer.rs
  - benchmarks/esp32-clock-f99c0e156719.txt
---

# Clock and timers

## The processor clock

The crystal of 40 MHz drives a PLL, and the processor runs from that. `clock::set` takes `Speed::Mhz240` or `Speed::Mhz160`. The runtime sets 240 MHz at the start. The peripheral clock is 80 MHz in both cases. Once the [radio](../../../connect/radio-copy.md) is on, it needs the clocks as they are, and `set` panics.

The clock was compared with that of a Mac, three times for 120 seconds. This is from [the result](../../../../../../../benchmarks/esp32-clock-f99c0e156719.txt):

| Run | Difference from 240 MHz | Uncertainty |
|---|---|---|
| 1 | -7.4 ppm | 31.2 ppm |
| 2 | -2.5 ppm | 35.2 ppm |
| 3 | -7.2 ppm | 31.5 ppm |

The uncertainty comes from the serial line between the two. The error of the Mac's own clock comes on top, and nobody has measured it.

## The clock of the system

Timer 0 of timer group 0 is a 64-bit counter of microseconds with one alarm. The kernel gets its [time](../../../kernel/time.md) from it, and sets its alarm for the next deadline. It goes on while flash is written.

If the time of an alarm has already passed when it is set, the chip raises it at once. Espressif's [manual](https://documentation.espressif.com/esp32_technical_reference_manual_en.pdf) says so in section 10.2.3, and `chip-test` showed it on the board, where [none of 40,000 alarms](https://github.com/knoxpo/auris-micro-os/blob/main/benchmarks/power-cuts-and-clock-esp32.txt) in the past, now or a few microseconds ahead was lost. Espressif's emulator never raises such an alarm. So in the emulator alone, both timers move it to at most 2 µs from now.

An alarm from 2^52 µs on, which is 142 years after the start, is never set. A thread with such a deadline waits as if it had none. The emulator raises some alarms from about 292 years on at once, and the kernel would then set them again without end. The chip takes an alarm more than 2^63 µs ahead as one in the past and raises it at once. `chip-test` [showed that on the board](https://github.com/knoxpo/auris-micro-os/blob/main/benchmarks/power-cuts-and-clock-esp32.txt). The manual does not say it.

## A second timer

Timer 1 of the same group is a second counter with an alarm of its own. The kernel does not use it. The tests check the kernel's clock and alarm against it.
