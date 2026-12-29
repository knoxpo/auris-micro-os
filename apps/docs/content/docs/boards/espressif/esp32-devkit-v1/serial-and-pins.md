---
description: Serial output and input at 115200 baud, and pins as inputs, outputs and edge interrupts.
branch: main
code:
  - ports/esp32/chip/src/console.rs
  - ports/esp32/chip/src/serial.rs
  - ports/esp32/chip/src/pin.rs
---

# Serial and pins

These are parts of `auris-chip-esp32`, for the port and its tests. A program with the `auris` package prints with `println!`. It gets its [devices](../../../sdk/devices.md) from the [board module](../../../sdk/board-module.md), and never a pin.

## Output

The console sends on UART0 at 115200 baud, on pin 1. It has no buffer of its own beside the 126 bytes that it fills in the hardware. When those are full, printing waits.

## Input

Input on pin 3 comes by interrupt into a buffer of 1024 bytes, which is 89 ms at full speed.

```rust
interrupt::connect(Source::SERIAL, Level::One, serial::on_interrupt);
serial::start();

while let Some(byte) = serial::read() {
    // ...
}
```

Only one thread may call `read`. The handler is in RAM, so input survives a flash write.

If something is lost, `serial::take_lost()` says so:

| Field | Counts |
|---|---|
| `buffer_full` | Bytes that the program did not take in time |
| `fifo_full` | How often the hardware ran full, because the interrupt came too late |
| `damaged` | How often a byte was damaged on the way, for example by the wrong speed |

UART1 and UART2 are for devices. A program has them as [serial lines](../../../drivers/serial-lines.md).

## Pins

```rust
let button = Pin::new(32).unwrap();
button.input(Pull::Up);
let pressed = !button.read();

let light = Pin::new(23).unwrap();
light.output(false);
light.set(true);
```

- `Pin::new` gives `None` for a pin that does not exist, or that the flash or the console needs.
- `output` takes the first level, so the pin never has a wrong one.
- Pins 34 to 39 are only inputs and have no pulls. `output` or a pull on them panics.

`pin.watch(Some(Edge::Falling))` raises `Source::PINS` at each such edge. Because of chip fault 3.14, only one pin of 0 to 31 and one of 32 to 39 can watch at a time, and a second one panics.

Not tested on hardware: a pin with something wired to it, pins 34 to 39, and the pins that decide how the chip starts.
