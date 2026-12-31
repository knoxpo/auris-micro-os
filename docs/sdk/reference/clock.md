# Time of day

These are in `auris::clock`. They exist in a program for the ESP32 when `auris.toml` has `[services.clock]`. If you build with Cargo alone, turn on the feature `clock` of the `auris` package. [The time of day](/docs/sdk/clock.md) shows how to use them.

## Ask

## `clock::now`

```rust
pub fn now() -> Option<Utc>
```

The time now. `None` if nobody has set it since the power came on.

It can go back a little when it is corrected. To measure how long something takes, use `cx.now()`.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/clock/device.rs#L15)

## `clock::local`

```rust
pub fn local() -> Option<Local>
```

What a clock on the wall shows now. `None` if the time or the time zone is not known.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/clock/device.rs#L20)

## `clock::at`

```rust
pub fn at(instant: Instant) -> Option<Utc>
```

The time at another moment since this start, also one before the time was set. So a program can write down
`cx.now()` with its data, and turn that into a time later.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/clock/device.rs#L26)

## `clock::state`

```rust
pub fn state() -> Option<State>
```

Who set the time, and how far off it can be. `None` if nobody has set it.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/clock/device.rs#L31)

## `clock::changed`

```rust
pub fn changed() -> Option<Jump>
```

The last jump, if there was one since the last question. A jump is more than 2 seconds. The first setting is
none. Only one thread should ask, because the next one hears nothing any more.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/clock/device.rs#L42)

## `Utc`

```rust
pub struct Utc(/* private */);
```

A moment, in milliseconds since the start of 1970, without a time zone. Leap seconds do not count.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/clock/src/utc.rs#L9)

### `Utc::from_millis`

```rust
pub const fn from_millis(millis: u64) -> Self
```

From milliseconds since 1970, without leap seconds, as computers and phones count.

### `Utc::as_millis`

```rust
pub const fn as_millis(self) -> u64
```

Milliseconds since 1970.

## `Local`

```rust
pub struct Local {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub weekday: Weekday,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}
```

What a clock and a calendar on the wall show.

**Fields**

| Name | Type | What it is |
|---|---|---|
| `year` | `u16` | Such as 2026. |
| `month` | `u8` | From 1. |
| `day` | `u8` | From 1. |
| `weekday` | `Weekday` | The day of the week. |
| `hour` | `u8` | From 0 to 23. |
| `minute` | `u8` | From 0 to 59. |
| `second` | `u8` | From 0 to 59. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/clock/src/utc.rs#L74)

## `Weekday`

```rust
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}
```

A day of the week.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/clock/src/utc.rs#L50)

## `TimeOfDay`

```rust
pub struct TimeOfDay(/* private */);
```

A time on the clock of the wall, such as 22:00.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/clock/src/schedule.rs#L17)

### `TimeOfDay::new`

```rust
pub const fn new(hour: u8, minute: u8) -> Self
```

**Panics.** If the hour is above 23, or the minute above 59. In a constant, that is an error of the compiler.

A wrong time does not compile in a constant, and panics anywhere else.

### `TimeOfDay::parse`

```rust
pub fn parse(text: &str) -> Option<Self>
```

Reads a time such as `06:30`, with two digits each.

Takes `06:30`, and gives `None` for anything else.

### `TimeOfDay::hour`

```rust
pub const fn hour(self) -> u8
```

From 0 to 23.

From 0 to 23.

### `TimeOfDay::minute`

```rust
pub const fn minute(self) -> u8
```

From 0 to 59.

From 0 to 59.

## `clock::State`

```rust
pub struct State {
    pub source: Source,
    pub ago: Duration,
    pub within: Duration,
}
```

How good the time is now.

**Fields**

| Name | Type | What it is |
|---|---|---|
| `source` | `Source` | Who set it. |
| `ago` | `Duration` | How long ago that was. |
| `within` | `Duration` | How far off it can be by now, as far as the device can know. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/clock/mod.rs#L56)

## `Jump`

```rust
pub struct Jump {
    pub from: Utc,
    pub to: Utc,
    pub source: Source,
}
```

The time was set to another one.

**Fields**

| Name | Type | What it is |
|---|---|---|
| `from` | `Utc` | What the clock said before. |
| `to` | `Utc` | What it was set to, at the same moment. |
| `source` | `Source` | Who set it. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/clock/src/rules.rs#L79)

## Set

## `clock::over_cable`

```rust
pub fn over_cable(cx: ThreadCx) -> !
```

Takes the time from `auris` on the other end of the cable, for a program without the shell. The shell does
the same beside its commands.

**It is open to whoever has the cable,** and `auris ota sign` refuses the program. The thread takes all serial
input. If another thread has it already, this one says so and ends.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/start/src/clock.rs#L272)

## `clock::STACK`

```rust
pub const STACK: usize = 3 * 1024;
```

The stack that the thread of `over_cable` needs.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/start/src/clock.rs#L265)

## `clock::offer`

```rust
pub fn offer(reading: Reading) -> Result<Change, Refused>
```

Offers the time to the device. It takes it if it had none, or if this one is better, and says what it did.
The log shows the first setting, each jump, and a time that does not count.

Whoever calls this has checked before that the source is who it says.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/clock/device.rs#L61)

## `clock::Reading`

```rust
pub struct Reading {
    pub utc: Utc,
    pub taken: Instant,
    pub within: Duration,
    pub source: Source,
}
```

What a source says.

**Fields**

| Name | Type | What it is |
|---|---|---|
| `utc` | `Utc` | The time. |
| `taken` | `Instant` | When that was right, so that waiting in a queue does not count. |
| `within` | `Duration` | How far off it can be. |
| `source` | `Source` | Who says it. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/clock/mod.rs#L43)

## `Source`

```rust
pub enum Source {
    Computer = 1,
    Phone = 2,
    ClockPart = 3,
    Network = 4,
    Program = 5,
}
```

Who brings the time.

**Variants**

| Name | What it is |
|---|---|
| `Computer` | Over the cable. |
| `Phone` | Over Bluetooth, after its proof. |
| `ClockPart` | A chip on the board that has a cell of its own. |
| `Network` | Wi-Fi, Zigbee and the like. |
| `Program` | The program itself, from wherever it has the time. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/clock/src/rules.rs#L10)

### `Source::name`

```rust
pub fn name(self) -> &'static str
```

As it goes into a sentence.

## `Change`

```rust
pub enum Change {
    First,
    Corrected,
    Kept,
    Jumped(Jump),
}
```

What a reading changed.

**Variants**

| Name | What it is |
|---|---|
| `First` | The time was not known before. |
| `Corrected` | By 2 seconds at most. |
| `Kept` | Nothing. The clock is as exact as the reading. |
| `Jumped` | By more than 2 seconds. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/clock/src/rules.rs#L66)

## `Refused`

```rust
pub enum Refused {
    OutOfRange,
    NotYet,
    Disagrees,
}
```

Why a reading does not count. The clock stays as it was.

**Variants**

| Name | What it is |
|---|---|
| `OutOfRange` | Before 2026 or after 2099. A computer or a clock part that lost its own time says such a thing. |
| `NotYet` | It was taken later than now. |
| `Disagrees` | The clock says something else, and this source does not win against it. |

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/clock/src/rules.rs#L90)

## Time zones

## `clock::zone`

```rust
pub fn zone() -> Option<Zone>
```

The time zone, from `auris.toml` or `set_zone`.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/clock/device.rs#L47)

## `clock::set_zone`

```rust
pub fn set_zone(zone: Zone)
```

Sets another time zone, until the next start. A program that lets people choose one keeps the line in its
storage, and calls this at each start.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/clock/device.rs#L53)

## `Zone`

```rust
pub struct Zone { /* private */ }
```

How far a place is from UTC, and when its summer time begins and ends.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/clock/src/zone.rs#L9)

### `Zone::UTC`

```rust
pub const UTC: Self = Self
```

No time zone, and no summer time.

### `Zone::new`

```rust
pub const fn new(line: &str) -> Self
```

For a line that does not come from outside, best in a constant. Then a mistake in it does not compile.

**Panics.** If `parse` fails.

### `Zone::parse`

```rust
pub const fn parse(line: &str) -> Result<Self, BadZone>
```

Reads a line as POSIX has it: name and hours **behind** UTC. With summer time, then its name, and the
days on which it begins and ends. So India, which is 5 hours and 30 minutes ahead, is `IST-5:30`.

### `Zone::local`

```rust
pub fn local(&self, utc: Utc) -> Local
```

The clock on the wall at this moment.

### `Zone::offset`

```rust
pub fn offset(&self, utc: Utc) -> i32
```

Seconds to add to UTC at this moment.

## `BadZone`

```rust
pub struct BadZone(pub &'static str);
```

Why this is no time zone.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/clock/src/zone.rs#L41)
