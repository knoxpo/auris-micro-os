# Proposal: sleep, schedules and the time of day

Status: written on 29 December 2026. **Deep sleep, off, light sleep in the idle time, wake locks,
`auris inspect power`, the time of day, schedules and sleep after a time without use are built, and [run on the ESP32](../benchmarks/sleep-esp32.txt).** What Bluetooth, a clock part and a meter bring is not built. That Auris gets it was agreed the same day:
light and deep sleep, waking by time and by a button, schedules, sleep after a time without use, all of it
configurable, and a clock that is set by whatever connects. The owner agreed to all recommendations [at the
end](#decisions-for-the-owner) on 2 January 2027, with two changes.

Nothing here says how much current a device needs or how long a battery lasts, because nobody has measured that.

**What is built:** `mode = "deep"`, `wake_every`, `wake`, `in_sleep`, `sleep::now`, `deep`, `off`, `wake_in`,
`woken`, `missed` and `Kept`. Then `mode = "light"`, `stay_awake` and `auris inspect power`. Then
`[services.clock]`, everything in `auris::clock`, `auris time set` and `auris time zone`. The pages [Deep
sleep](../apps/docs/content/docs/sdk/sleep.md), [Light sleep](../apps/docs/content/docs/sdk/light-sleep.md) and [The
time of day](../apps/docs/content/docs/sdk/clock.md) describe them as they are. Then `after`, `wake_at`, `off_at`, `on_at`, `off_mode`,
`timed_wake_is_use`,
`used`, `before`, `set_after`, `set_wake_at` and `set_off`, on the page [Sleep by
itself](../apps/docs/content/docs/sdk/sleep-schedules.md). Every other name in this document does not exist yet, neither in a program nor in a file. [What building it
changed](#what-building-it-changed) has the places where the first design was wrong.

| Part | In short |
|---|---|
| [Four devices](#four-devices) | What a program and its files look like |
| [Light, deep, off](#light-deep-off) | What stays, and how it comes back |
| [Waking up](#waking-up) | Time and pins, and how a program learns why |
| [Data that survives](#data-that-survives-deep-sleep) | How much, and how damage is noticed |
| [Schedules](#schedules) | Every so often, or at a time of day |
| [The time of day](#the-time-of-day) | Where it comes from, who may set it, how good it is |
| [Without use](#sleep-after-a-time-without-use), [staying awake](#staying-awake) | What counts as use, and wake locks |
| [Settings](#settings) | `auris.toml`, the board file, and what a program may change |
| [What sleep touches](#what-sleep-touches) | The rest of the system, and [Bluetooth](#bluetooth) |
| [Steps](#steps), [tests](#tests), [sizes](#sizes) | How it is built, and how it is proved |

## Four devices

### 1. A sensor that wakes every 15 minutes

```toml
# auris.toml
[services.sleep]
mode = "deep"
wake_every = "15min"
```

```rust
use auris::{Duration, ThreadCx, println, sleep::{self, Kept}};

auris::board!();

/// Survives deep sleep, but not an empty battery.
#[auris::kept]
static READINGS: Kept<[u16; 96]> = Kept::new();
#[auris::kept]
static COUNT: Kept<u32> = Kept::new();

#[auris::main(priority = 5, stack = 4096)]
fn sensor(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    // Nothing there after the first start, an empty battery or an update: begin again.
    let mut readings = READINGS.get(&cx).unwrap_or([0; 96]);
    let count = COUNT.get(&cx).unwrap_or(0);
    if let Ok(reading) = board.battery.measure(&cx) {
        readings[count as usize % 96] = reading.value.millivolts as u16;
    }
    READINGS.set(&cx, &readings);
    COUNT.set(&cx, &(count + 1));

    // Goes off here, and starts again at its top.
    loop {
        let Err(why) = sleep::now(&cx);
        println!("still awake: {why:?}");
        cx.sleep(Duration::from_millis(1000));
    }
}
```

`now` comes back only if [something keeps the device awake](#staying-awake). With `mode = "light"`, a program does
not call it: the device sleeps in every pause by itself.

### 2. A device that sleeps after 5 minutes without use

```toml
# auris.toml
[services.sleep]
mode = "light"
after = "5min"
```

```toml
# board.toml. In light sleep, every button wakes the device, also without `wake`
[devices.power_button]
driver = "auris-gpio-button"
bind = { input = 32 }
active_low = true
pull = "up"
wake = true
```

Without `after`, the device sleeps in each pause, however short. What `after` adds is that the
device also stops the waits of its threads after some time, and sleeps through.

**The program needs no line for it.** Every button of the board counts as use by itself. After light sleep the
program goes on where it was. The press that wakes the device is an ordinary press for the program too. After
deep sleep it is not: a button that is held at the start does nothing until it was let go, as today. There, [the
reason](#why-it-woke) names the button.

### 3. A device that goes off at 22:00 and comes on at 7:00

```toml
# auris.toml
[services.clock]
time_zone = "CET-1CEST,M3.5.0,M10.5.0/3"   # with its summer time

[services.sleep]
mode = "deep"
off_at = "22:00"
on_at = "07:00"
```

```rust
use auris::{clock, sleep};

if let Some(now) = clock::local() {
    println!("{:02}:{:02}", now.hour, now.minute);
} else {
    println!("--:--");          // nobody has told the device the time yet
}
sleep::before(save);            // `save` runs before each sleep, for at most a second
```

If somebody wakes it at night, it goes off again after a minute without use. The first design had `after = "10min"`
here for that. But `after` counts by day too, so the device would have gone off then as well.

As long as the device does not know the time, it stays on and works. It learns the time as soon as a connection
that it trusts brings it, such as the cable with `auris`.

### 4. A device that must not sleep while it works

```rust
use auris::{Duration, sleep};

{
    let _awake = sleep::stay_awake("calibration", Duration::from_millis(120_000));
    calibrate(&cx);
}   // from here on it may sleep again
```

Neither the time without use nor `off_at` cuts into this work. If it takes longer than the 120 seconds, the
device says so, with the name.

## Light, deep, off

| | Light | Deep | Off |
|---|---|---|---|
| Kept | Everything in RAM, and where each thread was | [`Kept` data](#data-that-survives-deep-sleep), the crash records, and the slow clock | Nothing that a program can count on |
| Lost | Nothing of the program. The start of a character on the cable can be lost | RAM, threads, and the state of all drivers | The same, and the time of day |
| Comes back by | Any deadline of a thread, buttons, the cable | Time, buttons | The reset pin, or power off and on |
| Comes back as | The program goes on where it was | **A new start**: ROM, bootloader, then the program from its top | A new start |
| Takes | 1.9 ms on the ESP32, with the 1 ms that the crystal gets. The device wakes that much before a deadline | The chip as before, then ROM, the check of the program, and its start: 72 ms for a program of 68 KB, and 445 ms for 718 KB | As after power on |
| A program does | Nothing | Keeps what it needs, and asks at the start why it runs | Stores what it needs in settings |

- **Off** is `sleep::off(&cx)`. It is deep sleep without anything that wakes the device. It is for storage and
  transport. It is never chosen by a setting, because a device without a reset button looks broken then.
- **The bootloader decides how long deep sleep takes to come back.** It checks the whole program at every start,
  and the signature with [signed start](../apps/docs/content/docs/ota/signed-start.md). There is one number near
  it: in Micro, with every slot damaged and the largest programs, it reached the wait for recovery [4.2
  seconds](../benchmarks/device-health-and-recovery-esp32.txt) after the reset. A small program has much less to
  check, and after a wake-up the bootloader runs faster.
- So light sleep suits a device that has to answer a button at once, and deep sleep one that is off for minutes
  or more. From which length on deep sleep needs less can only be told [with a meter](#with-a-meter).

`sleep::now(&cx)` and `sleep::deep(&cx)` are deep sleep, in both modes. Light sleep has no call of its own: it
comes in the idle time. With `mode = "light"`, only `wake_in` ends a deep sleep, because the build does not check
the pins for it. Neither of them waits. If something [holds the device awake](#staying-awake), or if it could never come
back, they return an error at once that says why. The program then tries again when it likes, and its threads go
on checking in with the supervisor meanwhile.

## Waking up

### By time

`wake_every`, `wake_at`, `on_at`, or in the program `sleep::wake_in(Duration)` for the next sleep only. The
clock for it runs through both kinds of sleep and through every restart that does not reset the whole chip.

### By a pin

A button wakes the device if the board file says `wake = true`. The chip has several ways, and each has gaps
(manual, chapter 9). `auris build` chooses one, or says why there is none.

| | Light | Deep |
|---|---|---|
| Pins | Every input | Only 0, 2, 4, 12 to 15, 25 to 27, 32 to 36 and 39 |
| Several buttons to 3.3 V (`active_low = false`) | Yes | Yes, all of them. Any one wakes it |
| Several buttons to ground (`active_low = true`) | Yes | **Two at most.** The chip can wake on "all of these are low", but not on "one of these is low" |
| Both kinds | Yes | Any number to 3.3 V, and one to ground |

- **A device with more than two wake-up buttons for deep sleep wires them to 3.3 V.** This has to be known
  before a board is made, so the page about boards will say it.
- Pins 34 to 39 have no resistor inside. There the board needs one, and `auris build` already knows which pins
  those are.
- A wake-up needs a level, not an edge. A very short pulse can be missed: the manual asks for more than three
  cycles of the slow clock for one of the ways. A finger is far slower.
- Pins 0, 2, 5, 12 and 15 also say how the chip starts. Step 1 finds out whether they are read again after deep
  sleep. Until then `auris build` refuses 0, 2, 12 and 15 as a wake-up pin for deep sleep: a held button on 0
  could start the download mode instead of the program.
- Pins 36 and 39 can see a short false pulse when the ADC goes on (errata GPIO-3.11). Such a wake-up is reported
  as what it looks like, a button that was already let go.

**A button that is still held** would wake the device again at once. So `now` refuses with `Pressed`, which names
it. A button that is stuck keeps the device awake. `auris inspect power` does not say which one yet. Sleeping with a stuck button is [left out](#not-in-the-first-version).

### Why it woke

```rust
match sleep::woken() {
    Some(Wake::Time) => { /* wake_every, wake_at or wake_in */ }
    Some(Wake::OnTime) => { /* on_at */ }
    Some(Wake::Buttons(which)) if which.has(&board.power_button) => { /* one or several */ }
    Some(_) => {}
    None => { /* power on, a restart, an update or a crash */ }
}
```

- It says the last reason until the next sleep, also after a long light sleep. The short ones of the idle time do
  not count: there, the thread that waited goes on, and that says it.
- If several come at once, all buttons are named, and buttons come before the time.
- For two buttons in deep sleep the chip says which one it was. That needs no reading of the pin, so a short
  press is named too. With two buttons to ground, the register for the second one stays empty on the ESP32. Auris then
  takes the pin that was chosen, because there is only one.
- A wake-up is not a crash. The crash records must not count it as one.

### Other ways of the chip, which wait

| Way | Why not now |
|---|---|
| Cable (UART) | **Built in another way, for light sleep:** the input of the cable is GPIO3, and a low level there wakes the chip as a button does. So it does not matter that the manual names other UARTs in two places. The first characters are lost |
| Touch pins | Auris has no touch driver. On this chip it does not go together with one of the two ways for buttons (errata ULP-3.19) |
| The small second processor (ULP) | It needs programs of its own kind |
| Bluetooth and Wi-Fi | [Below](#bluetooth) |
| SDIO | Auris has none |

## Data that survives deep sleep

`Kept<T>` is a value in the slow memory of the clock part, which stays on in deep sleep.

| | Bytes |
|---|---|
| The memory | 8,192 |
| Crash records today | 716 |
| Sleep, measured. A goal of 256 together with the clock | 96 |
| **For the program, proposed limit** | **4,096** |
| Free for later | the rest |

- `auris build` adds it up, shows it in the build report, and refuses more than the limit.
- `#[auris::kept]` above the static puts it into that memory. A type alone cannot do that in Rust. Without it,
  the first use stops the program and says so.
- `T` is a number, a `bool`, an array, or a struct of those with `#[derive(auris::sleep::Kept)]`. References do not compile,
  because after a new start they point at nothing. Neither do `Instant`s: they count from the last start.
- `get` gives `None` if there is nothing to trust. That is so after power on, after an update, and if the memory
  is damaged. Each value has a check sum (CRC-32), its length, and a mark of the program that wrote it: the
  first 8 bytes of the SHA-256 of the image, as crash records have it already.
- `set` writes a second copy first and then switches over. A restart in the middle leaves the old value. This
  doubles the room that a value needs, and the limit counts both. Each copy takes 16 bytes more.
- **It is not storage.** An empty battery takes all of it. What must stay goes to
  [settings](../docs/storage.md), with few writes, because flash wears out.

## Schedules

| Setting | What it does | Needs the time of day |
|---|---|---|
| `wake_every = "15min"` | Sleeps until the next step of 15 minutes | No |
| `wake_at = ["06:00", "18:00"]` | Wakes at these times | Yes |
| `off_at` and `on_at` | Goes off by itself, and comes on again | Yes |

**`wake_every` does not add up the time of the work.** The steps count from the first start. If the work took 2
of the 15 minutes, the device sleeps 13. If it took longer than a step, that step is left out and counted
(`sleep::missed()`). Setting the time of day changes nothing here.

**`off_at` happens once a day.** Whoever wakes the device at night with a button can use it. It goes off again
after the time in `after`, or after a minute without use if that is not set. At
`on_at` it stays on. A device can sleep light during the day and deep at night, with `off_mode`.

### How exact the clock is in sleep

While the chip is awake, its crystal counts. In sleep only a slow clock inside the chip counts, at about 150
kHz. It changes with temperature and from chip to chip. On our board it had 153 to 156 kHz. **In deep sleep it was
0.3 to 0.6 % faster than when it was counted right before,** so the device woke too early. In light sleep, where it is
counted every 10 seconds, it was less than 0.02 % off over 10 minutes.

| If the slow clock is off by | After 15 minutes | After 9 hours |
|---|---|---|
| 0.1 % | 0.9 s | 32 s |
| 1 % | 9 s | 5 min 24 s |
| 5 % | 45 s | 27 min |

This table is only arithmetic. Our board lies between the first two lines, over 10 to 17 minutes. No night was
measured.

- Before each sleep, Auris counts the slow clock against the crystal for some milliseconds, and works with the
  result. That removes the difference between chips, but not a change of temperature while it sleeps.
- For a sleep of more than an hour, the device can wake for a moment in between to count again. Step 1 shows
  whether that helps. It costs a start each time in deep sleep.
- A crystal of 32 kHz on the board is much better. It needs pins 32 and 33, and [Bluetooth](#bluetooth) wants it
  as well. It is left out until a board has one.

### While the time is not known

| Setting | Without the time |
|---|---|
| `wake_every`, `after` | Work as always |
| `off_at`, `on_at` | The device stays on. It never goes off on a guess |
| `wake_at`, `on_at` | They wake nothing. If a button or `wake_every` can wake the device, it sleeps until then. If nothing else can, `now` does not sleep, and returns the error `NoTime` |

The last line matters on a battery: a sensor with only `wake_at` would stay awake until somebody connects. So
`auris build` warns, and proposes `wake_every` beside it. It also warns if nothing in the program sets the clock.

## The time of day

Today Auris knows only how long it has been running. That does not change: **threads, waits and time limits go
on counting from the start, and setting the time never moves them.** The time of day is a second clock beside
it: a start value and the time that has passed since.

It stays through deep sleep, a restart and an update, because the slow clock runs on and the start value is kept
beside it. It is lost when the battery is empty, when the reset pin is used, and after the few kinds of restart
that reset the whole chip, such as the last stage of the watchdog in the clock part. Then it is unknown, and nobody gets an old time that looks right.

### One way in for every connection

```rust
/// What a source of time says. In `auris::clock`.
pub struct Reading {
    pub utc: Utc,              // milliseconds since 1970, without a time zone
    pub taken: Instant,        // when it was right, so that waiting in a queue does not count
    pub within: Duration,      // how far off it can be
    pub source: Source,        // Computer, Phone, ClockPart, Network, Program
}

pub fn offer(reading: Reading) -> Result<Change, Refused>;
```

**That is all a connection has to do: call `offer` once when it is up, and once a day while it stays up.** It
knows nothing of schedules or sleep, and the clock knows nothing of radios. The rules are in a crate of their
own, `crates/clock`, without a chip, so tests on the computer give them any time.

| Source | When it offers | Taken as right within | Comes |
|---|---|---|---|
| The cable with `auris` | By itself at `auris flash`, `auris monitor`, `auris shell` and `auris inspect power`, or with `auris time set` | 1 s | First |
| A phone over Bluetooth | By itself after each connection and its proof | 1 s | Phase 6 |
| A clock part on I2C with its own cell | At each start of the device, before anything else | What its driver says | With its first driver |
| Wi-Fi, from a time server | When it is up | What the answer says | With Wi-Fi |
| Zigbee, Thread and others | When they are up | What the network says | Another chip, or a module. The ESP32 has no such radio |
| The program | When it likes | What it says | First |

The numbers of seconds are chosen, not measured. A clock part is the only one of them that helps without any
connection after an empty battery. In the other direction, when the time was set, its driver writes it into the
part.

Without any source, the device goes on as before.

### Who may set it

A wrong time can switch a device off or keep it from coming on. So **a connection may offer a time only after it
has proved who it is**, and the check is in the connection, before `offer`.

| Connection | Trusted when |
|---|---|
| Cable, development build | Always, as with the shell. Whoever has the cable can also write another program. `auris ota sign` finds this way in and refuses the program |
| Cable, release | Never without a signature. **Built:** if the release has a signed shell, its commands include `time`, and `auris time set` signs it. A release without a shell takes no time from the cable |
| Phone | After the proof of the label code, in the protocol of phase 6 |
| Clock part | It is soldered in |
| Wi-Fi | Only from a server that proves who it is. A plain time server can be faked by anybody in between, so this needs its own design |

A time before 2026 is refused from everybody. That catches a computer or a clock part that lost its own time.

A trusted source can still be wrong: a phone whose owner set it by hand. The device cannot know that. It can
only [report the jump](#when-the-time-jumps).

**How old a signed time can be.** Signing and the cable take a moment, and somebody could hold the command back. Nobody
can sign it before the device has made the random bytes of the session. So the device adds the time since then to the
1 second of a computer, and 5 % of it for its slow clock. After a minute the session is over, and the command does
nothing. The source is still "a computer".

### Which source wins

There is no list of ranks. Each reading says how far off it can be, and the device works out how far off its own
time can be by now: the value at the last setting, plus what the clocks may have drifted since.

1. If the time is unknown, take the reading.
2. If both agree within what they allow, keep the more exact one. After a long sleep that is the reading. For a
   phone that connects every minute, it is ours, and nothing changes. Ours stays until it can be off by more than
   twice what the reading can. Otherwise the clock would follow every small mistake.
3. If they do **not** agree, one of them is wrong. A computer, a phone or a network then wins, and it is
   reported as a jump. A clock part or the program does not win, and the disagreement is reported.

### Drift

- Two settings from a computer, phone or network, at least a day apart, show how fast the device's own clock
  runs. Auris corrects by that, and keeps the value with the time.
- It keeps two values: one for the time awake, one for the slow clock. Only a stretch that was mostly one of
  them counts for it.
- Only a reading that agrees counts. So a wrong source is never taken for drift, and no other limit is needed.
- Before anything is measured, the device assumes a wide drift, so that its "within" is honest: 100 millionths
  awake and 5 % on the slow clock, and 0.2 seconds for each start. After it has learnt, it still allows for 10
  millionths and 0.5 %, because clocks change with the temperature. **All of these are chosen.** Step 1 gives the
  numbers.

### When the time jumps

A difference of up to 2 seconds is a correction. More is a **jump**. It is written to the log with the old time,
the new time and the source, and `auris inspect power` shows the last one.

| Case | What happens |
|---|---|
| Forward over a `wake_at` | It runs once, at the next sleep, which then ends at once, and `sleep::missed()` says how many were passed |
| Back before a `wake_at` that already ran today | It does not run again. Each entry remembers its last day |
| Into the time between `off_at` and `on_at` | The device goes off after `after`, or after a minute if that is not set, and not at once |
| Out of that time, while it is off | It cannot notice. A device in deep sleep has no connection |
| The first setting after an empty battery | Only what lies ahead counts. Nothing is caught up. If it is night, the device goes off after `after` or a minute |
| Back by less than an hour, after it came on at `on_at` | It stays on, and does not come on twice |
| Summer time begins, and 02:30 does not exist | It runs at 03:00 |
| Summer time ends, and 02:30 comes twice | It runs the first time only |

So nothing runs twice, and nothing is left out without a number that says so.

### What a program sees

```rust
clock::now()       // Option<Utc>. None if nobody has set it
clock::local()     // Option<Local>: year, month, day, weekday, hour, minute, second
clock::state()     // source, how long ago it was set, how far off it can be now
clock::changed()   // the last jump, if there was one since the last question
```

A program that writes readings before the time is known keeps the running time with them. After the first
setting, `clock::at(instant)` turns it into a time of day, within the same start.

### Time zones

Inside, everything is UTC. A zone is used only for `wake_at`, `off_at`, `on_at` and `clock::local()`.

- The setting is one line in the POSIX form, such as `"CET-1CEST,M3.5.0,M10.5.0/3"`, or `"IST-5:30"` for India.
  It has the summer time rule in it, and our reader for it is small. A database of all zones would be larger
  than many programs, and a new crate.
- `auris time zone Europe/Berlin` prints the line, from the database of the computer. `auris build` does not
  look it up itself, because two computers could then build two different programs.
- A few places have no fixed rule. In Casablanca, El Aaiun, Gaza and Hebron, summer time follows the moon. No line
  can say that, and `auris time zone` warns there. All others of the 598 places in one database gave the same time
  as the database at every moment that was compared.
- If a country changes its rule, the device needs a new line: through an update, the program, or a phone.
- Without a zone, `auris build` refuses `wake_at` and `off_at`. UTC has to be written as `"UTC0"`. A silent UTC
  would switch a device off at the wrong hour.

### The message for phase 6

This is a proposal for the protocol in `proposals/connect-protocol.md`, which is on the branch of phase 6. This
work does not change it. A new message means a higher minor version there. All of them come after the proof, so they are encrypted.

| Group | Kind | Name | Fields | Role |
|---|---|---|---|---|
| `01` | 5 | SetTime | Seconds since 1 January 2020 UTC `u32`, milliseconds `u16` | user |
| `01` | 6 | SetZone | Minutes from UTC now `i16`, seconds since 2020 of the next change `u32` or 0, minutes from UTC after it `i16` | owner |

- The reply to both is the existing `Done`. A wrong value is `OutOfRange`.
- The app sends `SetTime` right after each `Proved`. The person does nothing for it.
- `u32` seconds from 2020 last until 2156. The protocol has no 64-bit numbers.
- A phone can tell the next change of its zone easily, but not the whole rule. So a zone from a phone is right
  until the change after next, and each connection renews it. With no phone for that long, the line in
  `auris.toml` counts again.
- Bluetooth's own Current Time Service is not used. The device would have to ask the phone, with Bluetooth's own
  pairing, and our proof would not cover it.

On the cable there are two new frames beside those of the update and the shell: `Time`, kind 48, and its answer,
kind 176. **The device asks first.** It sends the answer `Wants` when it starts, twice more within 4 seconds, once a
day, and when somebody opens its shell. A command that listens then sends `Time`. So a program without the clock
never gets a frame that it did not ask for. Only `auris time set` and `auris flash` send it unasked. In another
serial terminal, the question shows as a few odd characters.

| Frame | Fields |
|---|---|
| `Time`, 48 | Milliseconds since 1970 `u64` |
| Its answer, 176 | What the device did `u8`: wants it, first, corrected, kept, jumped or refused. The time before and the time now `u64` each, 0 for none. How far off it can be in milliseconds `u32` |

## Sleep after a time without use

**This is built.** A thread of the system with the lowest priority does it.

With `after = "5min"`, the device sleeps when nothing was used for that long. There is no default for it, and
`mode` has to be written: light and deep differ too much for a guess.

| Counts as use | |
|---|---|
| A button of the board file, pressed or held | By itself |
| Something typed on the cable, a session of `auris shell`, an update | By itself. What the program prints does not count |
| `sleep::used()` | The program says so, for example when a sensor sees movement |
| A phone that is connected | By itself, in phase 6 |
| The start and each wake-up | The time begins anew. For a wake-up by time, `timed_wake_is_use = false` switches that off |

A [wake lock](#staying-awake) is not use. If the time runs out while one is held, the device sleeps as soon as
it is let go.

Sleep begins like this:

1. No lock is held, and no wake-up button is pressed.
2. The function given to `sleep::before` runs, for at most 1 second. It can store data and switch off parts.
3. Auris does not cut a transfer: flash writes and I2C hold a lock, and a long light sleep begins only while no
   other thread wants to run. Otherwise it tries again a second later. The first design took the flash, the buses
   and the ADC one by one, which this makes needless.
4. It looks at locks and buttons once more. Then the outputs are switched, and the device sleeps.

After light sleep, all other threads go on where they were. During this long sleep, their own waits do not wake
the device. A thread with a wait of 10 seconds goes on when something else wakes it. If it has to run in time,
that belongs in a schedule or under a lock. This is only for `after`: **in the short sleeps of the idle time,
which are built, every wait ends in time.**

## Staying awake

A wake lock has a name and a time that it should not exceed.

- It ends when the variable goes away, also if the function returns early.
- Several can be held at once. The device sleeps when the last one ends.
- **After its time it still holds, and the device warns,** in the log and in `auris inspect power`. To end it by
  force would cut into the very work that it protects. It is still to come [before v0.1](#decisions-for-the-owner). A thread that hangs is the job of the supervisor, which
  restarts the device.
- There is room for 8 at a time, plus those of the system. If none is free, `stay_awake` still keeps the device
  awake, but without its name in the list.

Auris holds locks of its own: `update` while one is received, `storage` during a write, `trial` for a version on
trial, `shell` during a session, and `bluetooth` in phase 6.

**Built** are `update`, `storage` and `trial`, as the errors `Update`, `Flash` and `Trial` of `sleep::now`, and
`stay_awake` with room for 8. The system has room for 8 more, which `i2c`, `spi`, `1-wire` and `pulse` use. In place of `shell`
there are `command`, while a command runs, and `cable`, for 30 seconds after anything came over the cable, also for `auris inspect power` itself. Light
sleep takes no notice of `trial`, because it needs no new start. An update holds for
30 seconds after its last message, and until its restart. `storage` covers one write or erase, and not a change
that takes several. For the data, sleep between two of them is the same as a power cut, which settings and
updates survive. While the radio is on, there is no sleep of either kind.

`auris inspect power` asks the device over the cable:

```text
power       battery, 3.91 V, enough
sleep       light, after 5min without use
last use    2min 10s ago, power_button
awake for   calibration, 14 s of 120 s
next wake   in 13min, wake_every
woken by    power_button, 41 times since the first start
time        2026-12-29 14:02:11 UTC, set by a computer 3 h ago, within 2 s
zone        CET-1CEST,M3.5.0,M10.5.0/3
```

All values here are made up. **Built are all but `power` and `zone`,** in slightly other words, and two lines more for light sleep: how
long it slept, and how late a deadline was at most. The [page](../apps/docs/content/docs/cli/power.md) shows them. The
others come with what they show. Without an answer, it says that the device may be asleep, how to wake it, and ends
with exit code 3. In a release it needs a signature, by the rules of [the
shell](device-shell.md).

## Settings

As with other services, no table means no code. The table `services.sleep` brings sleep, and `services.clock`
the time of day. Each works without the other.

| In `auris.toml` | Values | Default |
|---|---|---|
| `[services.sleep] mode` | `"light"`, `"deep"` | None. It has to be there |
| `after` | From `"10s"` to `"24h"` | Never by itself |
| `wake_every` | From `"1s"` to `"30d"` | None |
| `wake_at` | Up to 8 times of day | None |
| `off_at`, `on_at` | A time of day each, always both | None |
| `off_mode` | `"light"`, `"deep"`: how it sleeps between `off_at` and `on_at` | As `mode` |
| `[services.clock] time_zone` | A POSIX line | None |

| In the board file | Values | Default |
|---|---|---|
| `wake`, of a button | `true`, `false`. Exists already | `false` |
| `in_sleep`, of an output | `"off"`, `"keep"` | `"off"` |

The behaviour of a product is in `auris.toml`. What is wired where, and what a part needs, is in the board file.
The same program can so sleep differently on two boards.

Mistakes are found by `auris build`, before anything is compiled:

```text
auris.toml:7: [services.sleep] needs mode, which is "light" or "deep". After light sleep the program goes on, and after deep sleep it starts from its top
auris.toml:9: off_at needs on_at, or the device never comes back by itself
auris.toml:9: off_at needs a time zone. Add time_zone to [services.clock], or "UTC0"
auris.toml:8: nothing wakes this device: add wake_every, or wake = true to a button in boards/lamp/board.toml
boards/lamp/board.toml:14: power_button cannot wake the chip from deep sleep on pin 23. Use one of 4, 13, 14, 25 to 27, 32 to 36 or 39
boards/lamp/board.toml:22: bell is one too many: only two buttons to ground can wake the chip from deep sleep. Wire it to 3.3 V, with active_low = false. There is no limit for those
```

All of them are built. A device that only ever uses `wake_in` or `off` needs `wake_every` or a button too, or the
build refuses it.

A program may change `after`, the schedules and the zone while it runs, such as
`sleep::set_after(Some(Duration::from_millis(600_000)))`. The same limits hold, and a wrong value is an error. The
change lasts until the next start, also after deep sleep. A program that lets people choose stores
the choice in its settings and sets it at each start. `mode` cannot be changed, because the build checks the pins for it. Pins and outputs cannot be changed: they are wiring.

## What sleep touches

| Part | Light sleep | Deep sleep |
|---|---|---|
| Kernel clock | Its timer stands still. After waking it is moved forward by the time slept, before any thread runs. So waits are due at the right moment, and time never goes back | Starts at 0, as at every start |
| Supervisor | Nothing changes. Its thread waits for at most a second, and that deadline wakes the device like any other. The time slept counts for the check-ins, because the threads wake in time too | Starts anew |
| Its watchdog | Goes on. It runs on the slow clock, and the supervisor feeds it in time | Off. After waking, the bootloader starts it |
| A version on trial | Sleeps too. The bootloader has no part in light sleep | Waits for the end of the trial, and this is the important one: **the bootloader takes a wake-up during the trial for a failed start and goes back to the old version.** So the lock `trial` holds until the version has proved itself. A sensor that is awake for 2 seconds stays awake longer once, after an update |
| Update, flash write | A lock holds during both. Pauses between two parts of an update are part of it | The same |
| Outputs | Stay as they are. In the short sleeps of the idle time, a light that went off would flicker | Go to off, unless `in_sleep = "keep"`, and the pin is held at that level. It stays held through the start, until the board module takes it |
| Other pins | Buttons keep their pull | Pull and level are held for wake-up pins, the others are let go |
| SPI, 1-Wire, pulse capture | Their clock stops. A transfer or a measurement holds the lock `spi`, `1-wire` or `pulse` | The same locks hold. Afterwards they start anew |
| UART | A port that receives keeps the device awake, because a byte that comes meanwhile would be lost. [Decided](#decisions-for-the-owner). A port that only sends does so until its last byte is out | Waits only until the last byte is out. Starts anew |
| PWM | An output with a duty above 0 keeps the device awake. With 0, its pin stays at off | The pin goes to off and is held there, until the program makes the output again |
| I2C, ADC | A transfer holds the lock `i2c`. A measurement of the ADC does not wait, so there is no idle time in it | Start anew |
| Crash records | Stay | Stay. They are in the same memory, which has to stay on. A wake-up is a planned start |
| Random numbers | The registers of their noise source stay as they were. **Whether the source is right after waking has to be tested on the chip** | The same, as at each start |
| Cable, log and shell | Everything is sent before sleep. The first bit on the cable wakes the device. What is sent until it is awake gets lost, and `auris` sends it again | The device does not listen, and `auris` says so after its usual time limit. A session ends |
| Signed start | Nothing | **Every wake-up checks the signature,** as every start does. No way around it is proposed |
| Power service | Goes on. An old reading counts as old, so `Enough` takes 10 seconds again | Starts anew. A sensor that is awake for 2 seconds never sees `Enough`. It uses `measure` |
| `auris flash` | Works as before, because it resets the chip through the adapter | The same, seen on the ESP32 with a program that sleeps right after its start. Its first try sometimes failed, and it tries again by itself |

Two things are not known yet and come first in step 1:

- **Whether the slow clock keeps its speed over a wake-up.** After a reset it can run more than twice as fast
  until Auris trims it. If that happens after deep sleep as well, each wake-up would add an error that has to be
  taken out.
- **Whether an output can stay on through deep sleep** on a pin that also says how the chip starts. Pin 12
  chooses the voltage of the flash. `auris build` refuses `"keep"` for 0, 2, 5, 12 and 15.

## Bluetooth

It comes in phase 6. Sleep does not wait for it.

**What the chip needs.** Between two moments of a connection, both sides switch off and have to meet again. For
that, Bluetooth allows a clock that is off by at most 500 millionths. The slow clock inside the chip is not good
enough. Espressif's guide for this chip asks for **a crystal of 32 kHz on the board** for light sleep with a
connection. Whether the main crystal can do instead is answered differently on two of its pages. The PRD says
the same: without that crystal, a connected device can idle but not sleep. Our test board has none, as far as
its board file says.

**Until then:**

| State | What happens |
|---|---|
| A phone is connected | The lock `bluetooth` holds. No sleep |
| The radio is on, nobody is connected | This is no reason to stay awake. When `after` runs out, the radio is stopped, and started again after waking. **While the device sleeps, no phone can find it** |
| `off_at` comes while a phone is connected | The device waits until the phone is gone |
| Deep sleep | The radio is off, and starts with the program. A phone has to connect and prove itself again |

A product that must be found at any time cannot use this sleep. It can wake every so often, be there for some
seconds, and sleep again, with `wake_every`.

## Steps

| Step | Work | Done when |
|---|---|---|
| 1, **partly done on the ESP32** | Facts. A test program sleeps light and deep, on the ESP32, without any of the names above | These are written down: time from wake-up to the program for a small, a middle and the largest program. How far off the slow clock is over 15 minutes and over a night, and whether it changes its speed at waking. What survives. Whether the pins of the start are read again. Whether UART0 wakes it. Whether held pins keep their level |
| 2, **works on the ESP32** | The time of day: `crates/clock`, `[services.clock]`, the cable, `auris time` | Tests on the computer have every line of [the jumps](#when-the-time-jumps), a year with both changes of summer time, and two sources that disagree. On the ESP32, the time is set by `auris monitor` alone, is right after a restart, and is unknown after power was off. No thread that waits notices the setting |
| 3, **works on the ESP32, but not for a night** | `sleep::now`, `light`, `deep` and `off`, `Kept`, the reason, `wake_every`, locks, the supervisor and the trial | The first of the [four devices](#four-devices) runs for a night on the ESP32 in both modes, and every wake-up is counted. An update to a version that wants to sleep at once is confirmed, and does not go back. Every damaged byte of a `Kept` value is noticed |
| 4, **works on the ESP32, but without a finger** | Buttons, outputs in sleep, the rules in `auris build` | The second and the fourth device work on the ESP32. Each line of the table of pins has an example that builds and one that is refused with file, line and reason |
| 5, **works on the ESP32, with nights of one minute** | `after`, `wake_at`, `off_at`, `on_at`, and the rest of `auris inspect power` | The third device goes off and comes on over three nights. The clock is moved forward and back meanwhile, and nothing runs twice |
| 6 | In phase 6: `SetTime`, `SetZone`, the lock `bluetooth` | A phone that connects sets the time without a tap, and a phone without the proof cannot. The device sleeps after it has gone |
| 7 | A driver for a clock part on I2C | After power was off, the device knows the time without a connection |
| 8 | Current | [A person with a meter](#with-a-meter) has measured it |

Deep sleep was written before step 1 has run, because no board was free for it. What step 1 has to find out is in
the test programs of the other steps instead. [The results](../benchmarks/sleep-esp32.txt) have the times, the slow
clock over minutes, what survives, the cable, and a pin that still had its level after waking. Its level during sleep was not looked at. The night is still open, and so is whether the pins of the start are read again. The code takes the careful
side: pins of the start are refused, and the clock is counted anew before each sleep.

Step 2 needs no sleep, and it gives every program the time of day. Light
sleep after `after` would work after step 5 for everything but Bluetooth.

Each step brings the reference pages of its names, and two pages for builders: one about sleep, one about time.

## Tests

### On the computer

The rules of the clock, the schedules, the locks and the time without use have no chip in them. Tests make up
the time, set it to anything at any moment, and compare with a slow and simple second version of the same rules.
The rules of `auris build` are tested like those of the power service. `Kept` is tested with every single byte
damaged and a stop at every write.

### In the emulator

It was tried for this proposal with a small program, which is not part of the repository.

| | In the emulator |
|---|---|
| Slow clock | Runs at exactly 150,000 Hz, so nothing about drift can be seen |
| Counting it against the crystal | Answers, with the matching number, but at once instead of after 7 ms |
| A software restart | The slow clock goes on, and the kept memory and register stay |
| **Sleep** | **Nothing happens.** The request is ignored, the program goes on, and the registers for the wake-up read as 0 |

So the emulator cannot show sleep, a wake-up by time or by a pin, held outputs, or the time that anything takes.
For step 3, the test build can use a software restart in place of deep sleep. This shows the way through the
bootloader, `Kept`, the reason, the trial and the time of day over a restart. Such a result is always reported
as "pretended sleep".

For light sleep, the test build waits in place of sleep, until the slow clock says so or an interrupt comes. The
clock of the system stands still meanwhile and raises no alarm, as on a chip. This shows the deadlines, the
correction of the clock, the locks, the supervisor, a trial and `auris inspect power`. It does not show pins, the
pause of the watchdog in a long light sleep, because the emulator does not have that watchdog, the
cable as a way to wake, or how long waking takes. `scripts/light_sleep_test.sh emulator` does it.

### On the ESP32, without wires

Four programs do it, `sleep-test`, `light-sleep-test`, `clock-test` and `schedule-test`, each with a script. All of them have run on the ESP32, except those with `night`:

```bash
scripts/sleep_test.sh emulator       # pretended sleep
scripts/sleep_test.sh emulator signed    # the same with signed start
scripts/sleep_test.sh board          # about 25 minutes
scripts/sleep_test.sh board signed   # the same with signed start, has not run yet
scripts/sleep_test.sh board night    # one night
scripts/light_sleep_test.sh emulator
scripts/light_sleep_test.sh board          # about 15 minutes
scripts/light_sleep_test.sh board night    # one night
scripts/clock_test.sh emulator       # the time of day
scripts/clock_test.sh board          # about 5 minutes
scripts/clock_test.sh board night    # one night
scripts/schedule_test.sh emulator       # after, wake_at, and three nights of a minute
scripts/schedule_test.sh emulator timed-wake   # a wake-up by time that is not use
scripts/schedule_test.sh board          # about 12 minutes
scripts/schedule_test.sh board timed-wake      # has not run yet
scripts/schedule_test.sh board night    # the same, and one night
```

- **By time:** the computer writes down when each line arrives, and compares that with the time the device
  believes. So the clock of the computer checks ours.
- **By a pin that the chip holds itself:** a free pin gets its inner pull. With the level that wakes, the chip
  has to wake at once, and name that pin. With the other level, it has to sleep until the time comes. This shows
  the choice of pins and levels, but not a change during sleep. This is in the script. The next one is not.
- **By a real change, for light sleep:** the computer sends something over the cable, which is a low level on
  GPIO3. This is in the script for light sleep.
- **By a real change, still without a wire:** on common ESP32 boards, the USB adapter can pull pin 0 low,
  because `auris flash` needs it. The computer can so press a "button" while the chip sleeps. This has to be
  tried, also because pin 0 is one of the pins of the start.
- **Outputs:** the chip can read its own pin after waking, before it lets go of it. That it stayed on **during**
  sleep needs a light and a person.
- **Mistakes:** a lock that is held too long, a button that is held, an update that wants to sleep, a power cut.

Tests with a time limit can fail on a busy computer. The script reports the first and the second run.

### With a meter

Current in light sleep, deep sleep and off, each on the bare module and on a DevKit. A DevKit has a USB chip, a
regulator and often a light, which go on using power. So its number says little about a product. The meter has
to follow fast changes, because a wake-up is short. Only then can a page say from which length on deep sleep is
better.

## Sizes

These are goals, and each step corrects them. What deep sleep takes is [below](#what-deep-sleep-takes).

| | Goal |
|---|---|
| Flash, sleep with everything | At most 8 KiB. Deep sleep alone is above that, light sleep alone is below |
| Flash, clock with zones | At most 6 KiB. **It takes more,** see [below](#what-the-time-of-day-takes) |
| RAM | At most 512 bytes, and no stack |
| Memory that survives deep sleep | 256 bytes for the system, up to 4 KiB for the program |
| A program without both tables | **The same to the byte as before.** `hello` and `buttons` are compared for it |

It has to work in Micro, Lite and Nano. The code that runs while the chip goes to sleep cannot be in flash, so
some of it takes instruction memory, and the build report shows how much.

### What deep sleep takes

Two small programs in Micro, which differ in that one sleeps and the other waits, by the build report:

| Bytes | Waits | Sleeps | More |
|---|---|---|---|
| Program in flash | 41,024 | 52,960 | 11,936 |
| Of that, copied to instruction memory | 11,008 | 14,764 | 3,756 |
| Main data RAM | 15,184 | 15,196 | 12 |
| Memory that survives | 732 | 868 | 136, of which 40 are the program's own number |

**That is more flash than the goal of 8 KiB.** About 4 KiB of it is text output of Rust for the reasons, and about
2 KiB are the locks of the kernel. A program that already uses both pays less.

The bootloader is larger for every program, also for one that never sleeps:

| Bytes | Before | Now | Limit |
|---|---|---|---|
| Micro | 30,816 | 31,936 | 32,768 |
| Micro with signed start | 32,800 | 33,952 | 36,864 |
| Nano | 27,712 | 28,848 | 32,768 |
| Nano with signed start | 29,760 | 30,912 | 32,768 |

Programs without sleep are the same to the byte: `hello`, `buttons` and `power` were compared with those built
before. No extra stack is needed, because the thread that calls `now` does the work.


### What light sleep takes

Two small programs in Micro, which differ only in `[services.sleep]` with `mode = "light"`, by the build report:

| Bytes | Without | With | More |
|---|---|---|---|
| Program in flash | 41,264 | 46,208 | 4,944 |
| Of that, copied to instruction memory | 11,008 | 11,160 | 152 |
| Main data RAM | 15,184 | 15,444 | 260 |
| Memory that survives | 732 | 732 | 0 |

It needs no stack of its own. In the emulator, the idle thread used 564 of its 2,048 bytes, with a warning printed
from there. The bootloader and every program without the table are the same to the byte.

### What the time of day takes

Small programs in Micro, which differ only in the clock, by the build report:

| More bytes | With `clock::local()` printed | With the thread for the cable too | Beside the shell | Beside the shell of a signed release, with the command `time` |
|---|---|---|---|---|
| Program in flash | 9,840 | 17,136 | 14,816 | 14,704 |
| Of that, copied to instruction memory | 96 | 480 | 0 | 0 |
| Main data RAM | 196 | 4,292, of which 3,072 are a stack | 192 | 196 |
| Memory that survives | 160 | 160 | 160 | 160 |

**That is more flash than the goal of 6 KiB.** About 1.5 KiB are the zones and the calendar. Most of the rest is
the rules for sources and drift, writing and reading what survives, the log lines, and the frames on the cable. All
of it is 64-bit arithmetic, which this processor does in several steps. The other goals are met: with sleep, 256
bytes of the system survive.

`hello`, `buttons`, `power` and `shell-test` are the same to the byte as before.

The code is written from the manual, the datasheet and the errata. The manual does not give the order of the
registers for going to sleep. That order is taken as a fact from ESP-IDF v5.5
(`components/esp_hw_support/port/esp32/rtc_sleep.c` and `sleep_modes.c`), named in our source, and no code is
copied. No permanent fuse of the chip is written.

### What sleep by itself takes

Small programs in Micro, which differ only in the settings, by the build report:

| More bytes | `after`, beside light sleep | `after`, beside deep sleep | `wake_at`, beside deep sleep and the clock | `off_at`, beside deep sleep and the clock |
|---|---|---|---|---|
| Program in flash | 14,240 | 1,760 | 6,704 | 9,344 |
| Of that, copied to instruction memory | 3,452 | 0 | 0 | 0 |
| Main data RAM | 4,160 | 4,100 | 192 | 4,304 |
| Memory that survives | 96 | 0 | 168 | 168 |

**That is above the goals.** 4,096 bytes of the RAM are the stack of the thread, on which `sleep::before` runs too. The
first number is large because it brings most of deep sleep along. With everything, 424 bytes of the system survive,
and not 256.

`hello`, `buttons`, `power` and every bootloader are the same to the byte. Programs that slept before get 404 to
1,036 bytes more.

## What building it changed

| The first design | Now | Why |
|---|---|---|
| `now` waits until nothing holds the device awake | It returns an error at once | A thread that waits inside cannot check in with the supervisor, which then restarts the device. The program also has to know why |
| `static COUNT: Kept<u32>` is enough | It needs `#[auris::kept]` above it | Only an attribute can choose the memory of a static |
| `get()` and `set(value)` | `get(&cx)` and `set(&cx, &value)` | Two threads may use one value, so a lock is needed, and that needs the thread. A large value is not copied for it |
| The bootloader starts as it does after power on | After a wake-up it runs its clock faster and prints nothing | It leaves out no check. How much time that saves is not measured. All of it takes [72 to 445 ms](#light-deep-off) |
| A sleep of more than an hour wakes in between to count its clock | Not built | Whether it helps is a question for the board |
| `mode = "light"` sleeps when `now` is called or `after` runs out, and the waits of threads do not wake the device | It sleeps in every idle time, and each deadline wakes it. No call is needed | A program does not have to be written for it, and no wait is late. The short sleeps were left out because a button was looked at every 5 ms. Now the button wakes the device instead |
| `sleep::light(&cx)` | Not built | The idle time does it |
| `wake_every` in both modes | Only in deep sleep | In light sleep, a thread that waits does the same |
| Outputs go off in light sleep | They stay | In short pauses, they would flicker |
| No light sleep during a trial | Allowed | It needs no new start, so nothing can go back |
| The supervisor begins anew after light sleep | It goes on | Its own deadline wakes the device, at most a second later |
| UART0 wakes the chip | The pin of the cable does | It needs no fact that the manual leaves open |
| A lock `shell` during a session | `cable`, for 30 seconds after the last input | A session has no end that the device can see |
| `auris time` alone sets the time | `auris time set` | Two words need a group, as in `auris ota sign`, and `auris time zone` was there already |
| `auris ota install` brings the time | It does not | It sends releases, and a release takes no time from the cable without the key of the shell |
| A correction above 1 % is no drift | No such rule | A reading that disagrees teaches nothing in any case |
| The computer sends the time when it connects | The device asks for it | A program that does not know the frame would never see it, but a program of somebody else on this line could |
| `after = "10min"` in the third device | It is not there. At night, a minute without use is enough | `after` counts by day too |
| `auris build` asks for `after` if there is a button and a schedule | It does not | The same |
| `wake_every` and `wake_at` in light sleep | Only together with `after` | In the short sleeps, a thread that waits does the same |
| A change by the program survives deep sleep | It lasts until the next start | Otherwise two places say what counts, and a program that sets it at each start needs only one |
| `sleep::before(save)` runs once | It can run again before the next try | A button can be pressed while it runs, and then the device does not sleep |
| Auris takes the flash, the buses and the ADC before a long light sleep | It sleeps only while no other thread wants to run | One rule for everything that can be in the middle of something |
| Whatever is no button was the cable | The device says that it does not know, if both can have been it | A contact bounces, and a short press is over before the chip is awake. The cable then kept the device awake for 30 seconds, also in a program that never reads it |
| With `wake_at` and no time, `now` always returns `NoTime` | Only if no button and no `wake_every` can wake it | After an empty battery, a device with a button and `after` would otherwise stay awake for ever |
| The supervisor counts the time slept | Not in the long light sleep. All threads get their whole limit again, and its watchdog stands still | No thread runs in it |
| `auris inspect power` shows the time zone | It shows the local time with its distance from UTC | The line of a zone says little to a person |

## Not in the first version

- Longer light sleep in the idle time beside a supervisor, which wakes each second. The sleep of `after` is long
- Light sleep with a Bluetooth connection, and waking by radio, touch or ULP. Waking from deep sleep by the cable
- Weekdays and dates in schedules. A program can do it with `clock::local()`
- A slower processor clock while awake
- Sleep by itself when the battery is low. It fits well now, with the levels of the power service
- Sleeping with a stuck button
- A 32 kHz crystal, and time from Wi-Fi

## Decisions for the owner

**All are decided.** Questions 4 and 17 on 30 December 2026, and the other 15 on 2 January 2027: the owner agreed to each
recommendation, with two changes.

- **Question 2:** for now Auris only warns. Before v0.1, a wake lock gets a time limit that ends it by force. Its length
  is not decided yet. It is an [item of the roadmap](../docs/roadmap.md#m8-release-v01).
- **Question 15:** whether a wake-up by time is use is a setting of each device, `timed_wake_is_use`. Without it, it is.
  Built on the same day.

| | Question | Recommended | Why, and what else |
|---|---|---|---|
| 1 | Is the full check of the program done at every wake-up from deep sleep? | **Yes, always, and measure it in step 1** | A shorter check would wake faster, but could start a damaged program. If the measured time is too long for a product, a shorter check can be proposed with numbers. With signed start it stays in any case |
| 2 | A wake lock is held longer than its time. Warn, or let the device sleep anyway? | **Warn.** Built this way | Sleep would cut into work that asked not to be cut. The price: a mistake in a program can empty a battery, and only the warning shows it. **Changed by the owner: a time limit that ends it comes before v0.1** |
| 3 | Which phone may set the time? | **Every phone that proved the label code. The time zone only the owner** | Otherwise a device whose owner is away can keep a wrong time. The other way, owner only, is stricter: a second person could not move the time of `off_at` |
| 4 | May the cable set the time in a release? | **Only with a signed command, if the release has a shell.** Decided by the owner on 30 December 2026, and built this way | Without a signature, whoever has the cable could switch the device off by its schedule. The price: a release without shell and phone never learns the time from the cable |
| 5 | A sensor has only `wake_at`, and the time is unknown. Stay awake, or sleep? | **Stay awake, and warn at the build** | Sleep without a known end would look like a dead device. `wake_every` beside it solves it |
| 6 | Outputs during sleep: off, or as they were? | **In deep sleep off, unless the board file says `keep`. In light sleep as they were.** Built this way | Off is the safe side for anything that moves or heats. In the short pauses of light sleep, a light would flicker, and a program that runs would find its outputs off |
| 7 | How many deep sleep wake-up buttons to ground are enough? | **Two, as the chip allows** | More need other wiring, to 3.3 V. This matters if a board is being designed now |
| 8 | Does a board for later get the 32 kHz crystal? | **Yes, if it has to stay connected over Bluetooth and sleep, or needs exact times at night** | It takes pins 32 and 33. The bench uses both for its buttons, so they would have to move |
| 9 | Does `mode = "light"` sleep in every pause, or only after a time without use? | **In every pause.** Built this way | It needs no change in a program. A sleep through all waits can still come with `after` |
| 10 | How long does the device stay awake after something came over the cable? | **30 seconds, as after an update.** Built this way | Shorter, and somebody who types slowly loses the first letters again. It is one number in `ports/esp32/start/src/sleep.rs` |
| 11 | The clock takes more flash than its goal. Is that all right? | **Yes, for now** | It is only in programs that ask for it. Without the rules for drift it would be smaller, and worse after a week without a connection |
| 12 | From which difference on is a change of the time a jump? | **More than 2 seconds.** Built this way | A smaller number reports corrections that nobody notices. It is one number in `crates/clock/src/rules.rs` |
| 13 | Does `after` count by day in a device that goes off at night? | **Yes, `after` always counts.** Built this way. Without `after`, a minute is enough at night | A setting of its own for the night, such as `off_after`, would be one more name. A program can call `sleep::set_after` by the time of day |
| 14 | How long does the device stay on at night without use, if `after` is not set? | **1 minute.** Built this way | It is one number in `crates/sleep/src/unused.rs` |
| 15 | Is a wake-up by time use? | **Yes.** After it, the device is awake for the whole `after`. Built this way | Work in a thread can then finish without a lock. The price: a device with `wake_every` and a long `after` is awake long each time. **Changed by the owner: a setting for each device, and yes without it** |
| 16 | Sleep by itself takes more flash than its goal. Is that all right? | **Yes, for now** | It is only in programs that ask for it. The way to deep sleep could be left out of a program that never uses it |
| 17 | Does an open UART that receives keep the device out of light sleep? | **Yes.** Decided by the owner on 30 December 2026, and built this way | A byte that comes while the chip sleeps would be lost. The price: a program that listens all the time never saves power in its pauses |
