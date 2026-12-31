# Sleep

These are in `auris::sleep`. They exist in a program for the ESP32 when `auris.toml` has `[services.sleep]`. If you build with Cargo alone, turn on the feature `sleep` of the `auris` package. For light sleep, that is the feature `light-sleep`, which brings `sleep` too. Times of day need the feature `schedule`. [Light sleep](/docs/sdk/light-sleep.md), [Deep sleep](/docs/sdk/sleep.md) and [Sleep by itself](/docs/sdk/sleep-schedules.md) show how to use them.

Light sleep itself needs no call.

## `stay_awake`

```rust
pub fn stay_awake(name: &'static str, limit: Duration) -> Awake
```

Keeps the device awake until the result goes away, also if the function returns early. Several locks can be
held at once, and the device sleeps after the last one.

`limit` is the time that the work should not exceed. **After it, the lock still holds,** and the device
prints a warning with the name, once. `auris inspect power` shows it too. 8 locks can have a name at a time.
More of them hold as well, without one.

```rust
let _awake = sleep::stay_awake("calibration", Duration::from_millis(120_000));
```

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/sleep/device.rs#L144)

## `Awake`

```rust
pub struct Awake(/* private */);
```

Keeps the device awake as long as it exists. `stay_awake` makes it.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/sleep/device.rs#L15)

## `now`

```rust
pub fn now(cx: &ThreadCx) -> Result<Infallible, StaysAwake>
```

The same as `deep`. With `mode = "light"`, the device sleeps by itself while all threads wait, and needs
neither of the two for it.

It does not wait for anything, so an error comes back at once.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/sleep/device.rs#L98)

## `deep`

```rust
pub fn deep(cx: &ThreadCx) -> Result<Infallible, StaysAwake>
```

Sends the device to deep sleep, until a time or a button wakes it. Then the program starts from its
top.

Outputs go to the level that switches them off, or stay as they are with `in_sleep = "keep"` in the
board file. They keep that level until the program takes the board again. After an error, nothing has
changed.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/sleep/device.rs#L108)

## `off`

```rust
pub fn off(cx: &ThreadCx) -> Result<Infallible, StaysAwake>
```

Switches the device off, for storage and transport. **No time and no button brings it back,** only the
reset pin, or the power off and on.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/sleep/device.rs#L114)

## `wake_in`

```rust
pub fn wake_in(time: Duration)
```

Wakes the device this long after it falls asleep, for the next sleep only. A step of `wake_every`
that comes earlier still counts. The longest is 30 days.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/sleep/device.rs#L151)

## `woken`

```rust
pub fn woken() -> Option<Wake>
```

Why this start of the program is a wake-up. `None` after power on, a restart, an update or a crash.

Light sleep needs no new start. If the device slept light after a time without use, or while it was off, this
says from then on what ended the last of those sleeps. The short ones in the idle time do not count.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/sleep/device.rs#L165)

## `missed`

```rust
pub fn missed() -> u32
```

How many steps of `wake_every` passed before the last sleep, because the device was still awake, and how many
times of `wake_at` ran together with another one.

A step also counts if the program restarted in it, before the device slept again.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/start/src/sleep.rs#L290)

## `used`

```rust
pub fn used()
```

Somebody uses the device, so the time of `after` begins anew. Buttons of the board file, the cable and updates
say so by themselves, as soon as a thread looks at the button. This is for everything else, such as a sensor that
sees movement.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/sleep/device.rs#L178)

## `before`

```rust
pub fn before(work: fn(&ThreadCx))
```

Calls `work` before each deep sleep, before `off`, and before the long light sleep after a time without use. It
can store data and switch parts off. Before the short sleeps in the idle time, it does not run.

**It may take one second.** After that, the device says so, and still waits for it. It runs on the thread that
asked for the sleep, or on one of the system with 4 KiB of stack. If something else keeps the device awake at the
last moment, the device does not sleep, and `work` runs again before the next try.

```rust
sleep::before(|cx| COUNT.set(cx, &TURNS.load(Relaxed)));
```

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/sleep/device.rs#L197)

## `set_after`

```rust
pub fn set_after(time: Option<Duration>) -> Result<(), WrongSetting>
```

Changes `after`: the device sleeps by itself when nothing used it for this long, from 10 seconds to 24 hours.
`None` is never. It lasts until the next start, also after deep sleep, and then `auris.toml` counts again. A program
that lets people choose keeps the value in its storage, and calls this at each start after `Board::take`.

It sleeps as `mode` says.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/sleep/device.rs#L206)

## `set_wake_at`

```rust
pub fn set_wake_at(times: &[crate::clock::TimeOfDay]) -> Result<(), WrongSetting>
```

Changes `wake_at`, until the next start, as `set_after` does. There can be 8. For a time that is new, only
what lies ahead counts. Needs the feature `schedule`, which `auris build` turns on for a project with `wake_at` or
`off_at`.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/sleep/device.rs#L214)

## `set_off`

```rust
pub fn set_off(
    off_on: Option<(crate::clock::TimeOfDay, crate::clock::TimeOfDay)>,
) -> Result<(), WrongSetting>
```

Changes `off_at` and `on_at`, until the next start, as `set_after` does. `None` is never off. Needs the feature
`schedule` too.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/sleep/device.rs#L221)

## `WrongSetting`

```rust
pub enum WrongSetting {
    OutOfRange,
    TooMany,
    Twice,
    WhileOff,
}
```

Why a setting of sleep was not taken. The old one stays.

**Variants**

| Name | What it is |
|---|---|
| `OutOfRange` | The time without use has to be from 10 seconds to 24 hours. |
| `TooMany` | There can be 8 times of day. |
| `Twice` | The same time of day is there twice. |
| `WhileOff` | The device cannot wake at a time at which it should be off. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/sleep/src/unused.rs#L55)

## `Wake`

```rust
pub enum Wake {
    Time,
    OnTime,
    Buttons(Buttons),
    Cable,
    Unknown,
}
```

Why the device woke up.

**Variants**

| Name | What it is |
|---|---|
| `Time` | `wake_every`, `wake_at` or `wake_in`. |
| `OnTime` | `on_at`: the device was off, and comes on again. |
| `Buttons` | One or several buttons, also if the time came with them. |
| `Cable` | Something came over the cable. Only from light sleep. |
| `Unknown` | A button or the cable, and the device cannot tell which. Only from light sleep. The signal was over before the chip was awake: a very short press, or a few characters. If only one of them could wake it, it says that one. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/sleep/device.rs#L34)

## `Buttons`

```rust
pub struct Buttons(/* private */);
```

Some of the buttons that can wake the device.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/sleep/device.rs#L50)

### `Buttons::has`

```rust
pub fn has(&self, button: &Button) -> bool
```

Whether it is one of them. A button without `wake = true` never is.

## `StaysAwake`

```rust
pub enum StaysAwake {
    NoWakeUp,
    NoTime,
    Trial,
    Update,
    Flash,
    Pressed(Buttons),
    Radio,
    Emulator,
    Lock(&'static str),
}
```

Why the device stays awake. Most of them pass, so try again later, for example after a second.

**Variants**

| Name | What it is |
|---|---|
| `NoWakeUp` | Nothing would ever wake it: no `wake_every`, no button with `wake = true`, and no `wake_in`. For that on purpose, there is `off`. With `mode = "light"`, no button counts here, unless `off_mode` is `"deep"`. |
| `NoTime` | Only a time of day would wake it, and nobody has told the device the time yet. |
| `Trial` | A new version has not shown yet that it works. The bootloader would take the wake-up for a failed start, and go back to the old version. |
| `Update` | An update came in during the last 30 seconds, or waits for its restart. |
| `Flash` | Another thread writes to flash at this moment. |
| `Pressed` | These buttons are pressed, and would wake it at once. |
| `Radio` | The radio is on. Sleep beside it is planned. |
| `Emulator` | The emulator cannot sleep. |
| `Lock` | This lock is held: one of `stay_awake`, or one of the system. `i2c` is a transfer, `cable` means that something came over the cable during the last 30 seconds, and `command` that a command of the shell runs. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/sleep/device.rs#L69)

## `Kept`

```rust
pub struct Kept<T: Keep>(/* private */);
```

A value that survives deep sleep and a restart, for a static with `#[auris::kept]`. It can be a number, a
`bool`, an array, or a struct of those with `#[derive(Kept)]`.

**It is not storage.** Without power it is gone, and after an update as well.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/sleep/mod.rs#L44)

### `Kept::new`

```rust
pub const fn new() -> Self
```

Only for a static with `#[auris::kept]`.

### `Kept::get`

```rust
pub fn get(&'static self, cx: &ThreadCx) -> Option<T>
```

The last value that this program has set. `None` if there is none, or if it is damaged.

**Panics.** If the static has no `#[auris::kept]`.

### `Kept::set`

```rust
pub fn set(&'static self, cx: &ThreadCx, value: &T)
```

The old value stays until the new one is complete, also if the device restarts meanwhile.

**Panics.** As `get` does.

## `#[auris::kept]`

Puts a static with the type `sleep::Kept` into the memory that deep sleep leaves on. Needs the feature
`sleep`.

```rust
use auris::sleep::Kept;

#[auris::kept]
static COUNT: Kept<u32> = Kept::new();
```

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/lib.rs#L222)

## `Keep`

```rust
pub trait Keep: Copy + 'static {
    /// Not more than the value takes in memory.
    #[doc(hidden)]
    const BYTES: usize;
    /// `to` has exactly [`BYTES`](Self::BYTES).
    #[doc(hidden)]
    fn put(&self, to: &mut [u8]);
    /// `None` if no value has these bytes.
    #[doc(hidden)]
    fn take(from: &[u8]) -> Option<Self>;
}
```

A value that means the same after a new start. So no reference and no moment on the clock of this start.

It turns into bytes, because the gaps in a struct have no fixed value, and the check sum needs one.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/sleep/src/place.rs#L12)

`#[derive(Kept)]`, or `#[derive(auris::sleep::Kept)]` without a `use`, implements it for a struct. The struct needs `Clone` and `Copy` too. Each field has to be something that can be kept. An enum cannot be: keep a number for it.
