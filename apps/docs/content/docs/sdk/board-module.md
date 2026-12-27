---
description: Use devices by their name instead of pin numbers, with a module made from the board file.
branch: phase/3-boards-and-sdk
code:
  - crates/auris/src/lib.rs
  - crates/auris/src/wiring.rs
  - crates/macros/src/lib.rs
  - examples/esp32/buttons/src/main.rs
---

# The board module

`auris::board!()` turns the [board file](../boards/board-files.md) of a project into a Rust module. The program then names a device, never a pin.

```rust
use auris::embedded_hal::digital::OutputPin;

auris::board!();

fn ring(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    let _ = board.light.output.set_high();
    // ...
}
```

- Use `board!` once, at the top of the program.
- `Board::take` sets up the pins, with every output switched off. Only the first call gets the board, and later ones get `None`.
- `board::Board` has one field for each bus and device in the board file. A device that is not in the file does not compile.
- A wrong board file does not compile either. The message has the file, the line and the reason.

## The types

They are in `auris::wiring`. The pins have the traits of `embedded-hal` 1.0, which `auris` passes on as `auris::embedded_hal`.

| Type | Fields |
|---|---|
| `Button` | `input`, `active_low`, `debounce_ms`, `wake`, `edge_interrupt` |
| `Switch`, something that is on or off | `output`, `active_low` |
| `I2cBus` | `number`, `sda`, `scl`, `frequency_hz` |
| `I2cDevice` | `address` |
| `AnalogInput` | `input` |

## The program acts on the settings

There are no finished drivers yet, so the module hands out pins and settings, and the program does the rest. For a button that means reading `active_low` and waiting for the contacts to settle:

```rust
fn is_pressed(button: &mut Button) -> bool {
    let Ok(high) = button.input.is_high();
    high != button.active_low
}
```

The `buttons` example does this for two buttons. It looks at them every 50 ms, which is longer than contacts bounce, and does not use `debounce_ms`.

The pins of buses and analog inputs are not set up. A program can only ask for their number.

The test on the ESP32 ran with nothing wired to the pins.
