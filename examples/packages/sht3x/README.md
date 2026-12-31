# auris-sht3x

A driver in C, with a Rust adapter, for the temperature and humidity sensors SHT30, SHT31 and SHT35 from
Sensirion on an I2C bus. It is the example for [drivers in C](../../../docs/c-drivers.md).

> **This package contains C code.** C code shares the memory of the firmware and can corrupt it.

```rust
let mut sensor = auris_sht3x::Sht3x::new(board.climate.bus.in_thread(&cx), board.climate.address);
match sensor.measure(&mut delay) {
    Ok(reading) => println!("{} m°C, {} m%", reading.millicelsius, reading.millipercent),
    Err(error) => println!("no reading: {error:?}"),
}
```

`climate` is a device with the driver [`auris-i2c-device`](../../../docs/board-files.md#any-other-device-on-a-bus)
in the board file, at address `0x44` or `0x45`. `delay` is anything with the `DelayNs` trait of
`embedded-hal`, such as one that calls `cx.sleep`.

| | |
|---|---|
| Works on | ESP32, and in tests on your computer |
| Who may call it | Any thread. Several at once, each with its own sensor. Never an interrupt handler |
| Takes | About 17 ms and two transfers. The thread sleeps if `delay` does |
| Memory | 176 bytes of stack, without the bus below it. No heap, no variables that stay |
| Errors | The bus failed, the checksum is wrong, the address is not one of the two, or the C code broke the rules of the adapter. Never a number that stands for "nothing" |

**It has not been tried with a real sensor.** It passes tests with a simulated one, on a computer and in the
emulator. The C code is written for Auris. The address, the command, the times and the formulas are from
Sensirion's datasheet of the SHT3x-DIS, written down from memory, so compare them before a program relies
on it.
