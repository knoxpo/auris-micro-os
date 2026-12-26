# Go or no-go

Roadmap item 0.6. Does Bluetooth with pairing leave enough room on the ESP32?

**Decision: go.** Decided by Nayan on 26 December 2026.

## The numbers

| | At `s` | At `z` |
|---|---|---|
| Espressif's Bluetooth example with pairing | 455.6 KiB | 462.4 KiB |
| Room below the 504 KiB limit | 48.4 KiB | 41.6 KiB |
| With bonds kept in flash as well (built, never run) | 486.0 KiB | 487.1 KiB |

| Rule from the plan | Decision |
|---|---|
| Up to 504 KiB | **Go** |
| 504 to 568 KiB | Go, with a plan for the difference |
| Over 568 KiB | Stop |

Both levels are in the first row. Settings, memory and method are in
[the full result](../benchmarks/radio-size-a2a81739bc1e.txt).

## What the numbers do not show

- **The size of Auris.** Everything around the radio library in this test is Espressif's code.
  Our own replacement is not written yet, so its size is unknown until M2.
- **A phone.** Both images start and advertise on the ESP32. Nobody has connected or paired
  with a phone yet.
- **Memory during a connection.** The heap peaked at 15.5 KiB while advertising. Use during a
  connection and pairing is not measured.

## What to watch

- Pairing and its cryptography cost about 113 KiB. The plan allows 40 KiB for cryptography.
  Bluetooth without pairing is smaller than planned, so the total still fits, but the two
  budgets in the plan need new numbers.
- `s` is smaller than `z` here, so `s` stays the default.
- Item 2.5 compares our own radio driver with these numbers. If it is over 504 KiB, the rule
  above applies again.
