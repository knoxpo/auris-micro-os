# Proposal: power service

Status: written on 28 December 2026 with the first version, and not agreed yet. The questions are at the end.
[Power](../docs/power.md) describes what is built.

## What it is for

A program has to know whether there is enough power for something that must not be interrupted, such
as an update. It should ask the same question on a battery and on mains, and a device without the
question should not carry any code for it.

## The setting

The plan has it in `auris.toml`, because a service is on when its table is there:

```toml
[services.power]
source = "battery"      # or "mains"
monitor = "battery"     # the device in the board file that measures it
low_mv = 3500           # below this, there is not enough
enough_mv = 3700        # from this on, there is enough again
```

- No table means no power service. There is no word such as `"none"` for that.
- The wiring stays in the board file: which pin measures the voltage, and through which resistors.
- `source` and `monitor` are from the plan. The two limits are new. They have no default, because every
  battery differs and a wrong guess would look like a promise.
- `usb`, `poe`, `harvested` and `hybrid` are known words for later, and are refused.

## The rules

They are in `crates/power`, without a chip, a clock or a heap of their own, so tests on the computer give
them any voltage at any time.

- There are three answers: `Unknown`, `Low` and `Enough`. Only `Enough` lets an update start.
- One reading below `low_mv` is enough for `Low`. A mistake in this direction only costs time.
- `Enough` needs every reading for 10 seconds to be at `enough_mv` or above, also after a start. A battery
  recovers for a moment when a load goes away, or when the device has just gone off because of it.
- Between the two limits, the answer stays as it was. If there was none, it is `Low`.
- A reading that fails, or none for 30 seconds, makes it `Unknown`. So a thread that hangs cannot leave
  an old yes behind.

**The voltage can be wrong.** Without a calibration of the board it can be about 10 % off, which is more than
the two limits in the example are apart. The rules cannot see that, so `auris build` warns, and the calibration
or higher limits have to cover it.

**No percentage.** The plan allows one only from a fuel gauge or a validated model of the battery. Auris has
neither, so there is no field, no function and no setting for one. A program gets the voltage as a voltage.

## In a program

`board!` makes a field `power` if the service is on. With a battery, it takes the place of the device that
`monitor` names, so that two parts of a program never measure the same pin.

```rust
let supply = board.power.measure(&cx);      // in one thread, every few seconds
if board::enough_power() { /* ... */ }      // from anywhere, at once
```

On mains, both compile too. `measure` reads nothing, and `enough_power` is always true. Without the service,
neither name is there, so a program that needs them does not compile.

The service has no thread, because its stack would cost more than all of its code. A program that forgets
to measure gets no updates, which it notices.

## Updates

`auris::update` on `phase/4-ota-core` asks a plain function before each part and before the restart. It has
to answer at once and gets no `ThreadCx`. `enough_power` is made for that:

```rust
update::over_cable(cx, &PRODUCT, || {
    if board::enough_power() { Ok(()) } else { Err(NotReady::Power) }
})
```

Neither side knows the other, so a device can have either one alone.

## No code without it

`auris-power` is compiled for every program, like the drivers, and the linker drops it. A Cargo feature would
be a second place for the same setting. `auris build` looks for battery code in the finished program, and
refuses it if the project has no `[services.power]`, or is on mains.

## Left out

- **Wake locks and `auris inspect power`.** The plan wants locks with a name that keep the chip awake. Auris
  has no sleep that they could prevent, so today they would be a list that nothing reads. They belong to
  the work on light sleep.
- Sleep of any kind, charging, and switching a load off.

## Questions

1. Do wake locks wait for light sleep, or should the names exist before it?
2. Are 10 seconds and 30 seconds right for the first real battery? They are estimates.
