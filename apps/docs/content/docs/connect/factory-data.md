---
description: Read the address, the Bluetooth fuse and the ADC calibration that the factory wrote into the chip.
branch: phase/2-radio-contract
code: [ports/esp32/chip/src/efuse.rs]
---

# Factory data

The factory writes some facts into the fuses of each ESP32. `auris_chip_esp32::efuse` reads them. It never burns a fuse, and it does not read the blocks that can hold keys.

| Function | Gives |
|---|---|
| `address()` | The factory address of the chip, or why it cannot be used |
| `has_bluetooth()` | Whether this chip may use Bluetooth. Some variants have it switched off |
| `adc_calibration()` | How the ADCs of this chip measure |

## The address

```rust
match efuse::address() {
    Ok(address) => println!("{address}, for Bluetooth {}", address.bluetooth()),
    Err(problem) => println!("no address: {problem:?}"),
}
```

The address has a checksum, and `address()` checks it. It returns `BadAddress::Missing` if the fuses are empty, and `BadAddress::Checksum` if a bit is wrong.

Espressif reserves four addresses for each chip, which differ in the last byte. `bluetooth()` gives the third one, which is for Bluetooth by its convention.

On the ESP32, `chip-test` printed the same factory address as espflash.

## The ADC calibration

A chip has one of two kinds of calibration, both, or none:

- `reference_mv`: the real reference voltage, which should be 1100 mV
  An empty field gives `None`, which may also mean exactly 1100 mV.
- `points`: what ADC1 and ADC2 read at 150 mV and at 850 mV

Tests on the computer cover how the Bluetooth fuse and the calibration are decoded. On the ESP32, only the address was compared with another tool.
