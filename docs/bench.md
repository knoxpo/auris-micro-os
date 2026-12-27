# The test bench

Seven devices around an ESP32 DevKit V1: two buttons, three lights, a distance sensor and a battery
voltage. The program [`bench`](../examples/esp32/bench/src/main.rs) uses all of them at once, through
[this board file](../boards/esp32-bench/board.toml).

**It tests the operating system. It is not a medical device.** The "pump" and the "valve" are two lights.
Never connect a real pump, valve, motor or relay.

**Not proven yet:** nobody has built this bench with its parts. On the ESP32 without parts, and in the
emulator, the program names all seven devices as missing.

## Parts

You can leave out any part. The program names it as missing and goes on with the others.

**One exception: always connect 100 kOhm from GPIO34 to GND, also without a battery.** An open pin can
show any voltage. The program could take that for a battery, and then stop with a fault once the
voltage goes away. With the resistor, the pin is at 0 V and the battery is reported as `TooLow`.

| Part | How many | For | Without it |
|---|---|---|---|
| ESP32 DevKit V1 and a USB cable that carries data | 1 | Everything | Nothing works |
| Breadboard and jumper wires | 1 set | Everything | |
| Push button | 2 | Power, action | Touch the pin's wire to GND for a moment. That is the same as a press |
| LED, any color | 3 | Status, pump, valve | You cannot see that light |
| Resistor 330 ohm | 3 | One for each LED. 220 to 1000 ohm is fine too | **Do not connect the LED** |
| Resistor 10 kOhm | 3 | Keeps each LED off while the chip resets | A light may flash or glow for a moment at a reset |
| VL53L0X on a small board for 3.3 V, with pins VIN, GND, SDA, SCL | 1 | Distance | No distance |
| Resistor 4.7 kOhm | 2 | Pull-ups for the sensor, only if its board has none. Most have them | |
| Resistor 100 kOhm | 2 | Halve the battery voltage | With only one, put it from GPIO34 to GND and **do not connect the battery** |
| Capacitor 100 nF, often marked 104 | 1 | Keeps the voltage steady | The voltage may be wrong |
| One lithium cell of 3.7 V, with its own protection, in a holder | 1 | Battery | Use the 3.3 V pin instead, see below |
| Multimeter and ruler | 1 | To compare the numbers | You only see that there is a number |

## Wiring

**Unplug USB and the battery before you change a wire.** The numbers are the GPIO numbers. Most boards
print them as `D32`, `D33` and so on. Pins with the same name are connected inside the board.

| Device | From | To |
|---|---|---|
| Power button | GPIO32 | One side of the button. The other side to GND |
| Action button | GPIO33 | One side of the button. The other side to GND |
| Status light | GPIO23 | 330 ohm, then the long leg of the LED. The short leg to GND |
| | GPIO23 | Also 10 kOhm to GND |
| Pump light | GPIO19 | 330 ohm, then the long leg of the LED. The short leg to GND |
| | GPIO19 | Also 10 kOhm to GND |
| Valve light | GPIO18 | 330 ohm, then the long leg of the LED. The short leg to GND |
| | GPIO18 | Also 10 kOhm to GND |
| Distance sensor | 3V3 | VIN of the sensor. Not to 5 V |
| | GND | GND of the sensor |
| | GPIO21 | SDA of the sensor |
| | GPIO22 | SCL of the sensor |
| Battery | GPIO34 | 100 kOhm to the plus of the battery |
| | GPIO34 | Also 100 kOhm to GND |
| | GPIO34 | Also 100 nF to GND |
| | GND | Minus of the battery |

- A button with four legs: use two that are diagonally opposite.
- The buttons need no resistor, because the chip has one inside for them.
- Leave the sensor's XSHUT and GPIO1 open. If the bare sensor board has no resistor on XSHUT, add
  10 kOhm from XSHUT to its supply.
- Without pull-ups on the sensor's board, add 4.7 kOhm from SDA to 3V3 and 4.7 kOhm from SCL to 3V3.
  If its pull-ups have another value, write that as `pull_up_ohms` in the board file.

**GPIO34 must never get more than 3.3 V.** So never connect the battery straight to it, and measure
it before the first use: disconnect the wire to GPIO34 and measure from the point between the two
resistors to GND. It has to be half of the battery, at most 2.1 V. The battery only gets measured. It
does not power the board, and must not touch the 3V3 or VIN pin. Connect it after USB, and take it out
before you unplug USB.

**Without a battery:** connect the upper 100 kOhm resistor to 3V3 instead. The program then has to show
about 3300 mV. That is also the safer first try.

The pins are chosen so that none decides how the chip starts (0, 2, 5, 12, 15), belongs to the flash
(6 to 11) or the serial port (1, 3), or is on the second ADC, which the radio needs (0, 2, 4, 12 to 15,
25 to 27).

## Use it

```bash
scripts/run.sh bench 120 "bench: ok"      # writes the program, and stops when everything has answered
scripts/run.sh bench 600                  # to play with it for ten minutes
```

This overwrites the first 1 MiB of the ESP32. For a project of your own with the same wiring:
`auris new device --profile micro --board esp32-bench`.

| State | Status light | Pump and valve lights |
|---|---|---|
| Idle, at the start | A short flash every 2 seconds | Off |
| Stimulation | On | Take turns quickly |
| Expression | On | Take turns slowly |
| Paused | Blinks slowly | Off |
| Fault | Blinks fast | Off |
| Maintenance | Each of the three lights for one second, one after the other, then a second of nothing | |

| Do this | And it does |
|---|---|
| Press the action button | Starts, and then changes between stimulation and expression. Ends a pause |
| Hold the action button for a second | Pauses |
| Press the power button | Stops at once, from any state |
| Hold the power button for a second | Maintenance |

A sensor counts as there after three good answers in a row, which takes about 2 seconds. If it stops
answering while the bench runs or is paused, that is a fault. Everything stays off until you press the
power button. After that it also starts without the sensor.

The pulses are made up. They only have to be easy to tell apart.

## Test it

About every 5 seconds, and when something changes, there is one line for each device:

```text
power_button: ok
action_button: missing until you press it and let it go
status_led: missing until you confirm it in maintenance
pump: missing until you confirm it in maintenance
valve: missing until you confirm it in maintenance
liquid_sensor: ok, 231 mm
battery: ok, 3950 mV
bench: 4 of 7 missing
```

Until a sensor has answered three times, its line says `missing` with a number.

1. Press the action button and let it go. Its line says `ok`.
2. Hold the power button for a second and let it go. Its line says `ok`, and maintenance starts.
3. Look at the lights for at least 3 seconds. Status, pump and valve have to come on one after the
   other. **Only if you saw all three**, press the action button. The program cannot know by itself
   whether a light is there.
4. With both sensors connected, it now prints `bench: ok`.

To test more:

- Compare the distance with a ruler, and the voltage with the multimeter. `ok` only means that there
  is an answer, not that it is exact.
- Start it, and pull the sensor's SDA wire. It has to print `state: Fault`, with both lights off. Pull
  only that wire, not the supply.
- Press the board's reset button (`EN`) while it runs. No light may flash, and it has to start in idle.

If a line stays at `missing`:

| Line | Look at |
|---|---|
| `Bus(NoDevice)` | Is VIN at 3V3? Are SDA and SCL swapped? Without a sensor, nothing shows that these two are right |
| `Bus(ClockStuck)` or another `Bus` error | Short circuits, missing pull-ups, the supply of the sensor |
| `WrongModel` | Another sensor, such as the VL53L1X, has the same address |
| `NoDistance(...)` with `ok` | The sensor works, but nothing is in reach |
| `TooLow` or `TooHigh` | The two resistors at GPIO34, and the battery |
| `battery: missing` with a number | Below 2500 mV it is not taken for a battery. Without the resistor to GND the pin can show any number, and even `ok` would mean nothing |
| A button | Is it between its pin and GND? A button that is pressed at the start counts only after it was let go |

## Size and memory

From the [build report](build-report.md) of this program as a project, on 27 December 2026: 89.5 of
704 KiB of flash, of which 29 KiB are padding, and 27.2 of 120 KiB of main data RAM, mostly the stacks
of its four threads with 4 KiB each. It has the code of the ADC, because the battery asks for it, and
none for the radio or updates.
