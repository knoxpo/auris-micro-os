# Power

The power service tells a program whether there is enough power for something that must not be
interrupted, such as an update. The same program works on a battery and on mains.

It is on when `auris.toml` has this table:

```toml
[services.power]
source = "battery"
monitor = "battery"             # a device in the board file with the driver auris-adc-voltage
low_mv = 3500                   # below this, there is not enough
enough_mv = 3700                # from this on, there is enough again
```

On mains, it is only `source = "mains"`. Without power service, leave the table out. The limits have no
default, because they depend on the battery and on what the device does with it. The ones here are an
example and not a recommendation.

## In a program

```rust
use auris::power::Supply;

auris::board!();

fn watch(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    loop {
        match board.power.measure(&cx) {
            Supply::Mains => println!("mains"),
            Supply::Battery { level, voltage } => println!("{level:?}, {voltage:?}"),
        }
        cx.sleep(Duration::from_millis(2000));
    }
}
```

| | On a battery | On mains |
|---|---|---|
| `board.power.measure(&cx)` | Measures. Gives the level and the voltage, or why there is none | `Supply::Mains`, and measures nothing |
| `board::enough_power()` | The last answer, at once, for any thread | Always `true` |

- The service takes over the device that `monitor` names, so the board has the field `power` and not the
  field of that device. The voltage is in the result of `measure`.
- **The program has to call `measure` every few seconds**, in a thread of its choice. The service has no
  thread of its own, because a stack would cost more memory than all the rest.
- `Supply` cannot be printed with `{:?}`, only its parts. Printing all of it would put battery code into a
  program on mains. Handle it where `measure` is called, as above, so that the compiler sees which of the
  two it is and drops the other.
- Without the table, neither name exists, and a program that uses one does not compile.

The example is [`power`](../examples/esp32/power/src/main.rs).

## When there is enough

| Level | When |
|---|---|
| `Low` | At once, after one reading below `low_mv`. Also if the first reading is below `enough_mv` |
| `Enough` | After 10 seconds in which every reading was at `enough_mv` or above. This also holds after a start |
| `Unknown` | Before that, after a reading that failed, and after 30 seconds without a reading |

Between the two limits, the level stays as it was. `board::enough_power()` is true only for `Enough`, and
goes back to false 29 to 30 seconds after the last reading. So a thread that hangs leaves no old yes behind.

The 10 and 30 seconds are estimates. No real battery was used to choose them.

## How far off the voltage can be

**Without a calibration of the board, the voltage can be about 10 % off**, which is about 370 mV at 3.7 V.
The two resistors come on top. That is more than the 200 mV between the limits above: with those,
`enough_power()` can say yes while the battery is below `low_mv`. The 10 % are for a chip on which the factory
has stored no measurement of its ADC. With one the error is smaller, but nobody has measured by how much.

So [calibrate each board](board-files.md#a-voltage), or set both limits higher by that much.
`auris build` warns if `monitor` has no calibration, and `reading.value.calibrated` tells the program.

## On a running device

If the program has the shell, [`auris inspect power`](../apps/docs/content/docs/cli/power.md#the-battery) shows the
last voltage, how old it is, and whether there is enough. `scripts/shell_test.sh emulator power` and
`board power` try it with the example, built with the feature `shell`. Both pass, without a battery.

## No percentage

The service shows a voltage as a voltage. How full a battery is also depends on its age, its temperature
and the load, so a percentage needs a fuel gauge or a tested model of that battery. Auris has neither, and
therefore no field for it.

## With an update

An update asks a function whether the device is ready, before each part and before the restart. That function
gets nothing and has to answer at once, which is what `board::enough_power()` is for. The
example `update-power` does both. `scripts/update_test.sh emulator power` passes: on mains the update goes
through, a falling voltage stops it until there is enough again, and a board without a battery refuses. It
[passes on the ESP32](../benchmarks/log-and-update-points-esp32.txt) too, with a made-up voltage and no battery.

## Checks

`auris build` and `board!` refuse these, with the line in `auris.toml`:

- A `source` that is not `battery` or `mains`. `usb`, `poe`, `harvested` and `hybrid` are planned.
- An unknown setting. On mains, that is also `monitor` and the limits, because nothing would read them.
- A `monitor` that is no device with the driver `auris-adc-voltage`.
- `enough_mv` that is not above `low_mv`.
- A limit that the ADC could never see through the two resistors. The pin has to be between 0.15 and about
  2.2 V. The calibration of a board is not taken into account.
- A device named `power`, because the service needs that name.

**A full battery has to stay in that range too**, and nothing checks it, because no setting says how high its
voltage goes. If it is above, there is no voltage and the level is `Unknown`.

`auris build` also refuses battery code in a program whose project has no `[services.power]`, or has one with
`source = "mains"`. That is
[optional code](build-report.md#optional-code).

## Not there yet

- A test on the ESP32, with a real battery and a multimeter. It also has to show how far off the voltage is.
- Any driver for a fuel gauge or a charger.
