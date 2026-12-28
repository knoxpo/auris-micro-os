# Proposal: UART, SPI, PWM, pulse capture and 1-Wire

Status: written on 29 December 2026, and not agreed yet. The questions are at the end. PWM, pulse
capture and 1-Wire are built, with the temperature sensor DS18B20 as the first driver on top. Their
tests pass on the computer with simulated registers. UART and SPI have the shared ground: the tables of the
chip, the board file with its checks, and an empty file each. **Nothing here has run on the ESP32.**

Building the three changed this page. [What was wrong before](#what-building-changed) is at the end.

## What it is for

Auris can use pins, I2C and the ADC. Many parts need something else: a GPS receiver has a serial line,
a display has SPI, a fan or a servo needs PWM, a remote control sends pulses, and a common temperature
sensor has 1-Wire.

The PRD wants SPI and PWM only with the first product that needs them. The owner has asked for all five
now. To keep that small, each first version does one thing well and refuses the rest.

## Rules for all five

- The code is ours, written from the ESP32 Technical Reference Manual, version 5.9 (TRM below), and from
  the list of chip faults. Espressif's code stays the radio driver only.
- The board file names the pins and the settings. A program gets a device, and never a pin number.
- A thread that waits sleeps. It spins only where this page says so, with a limit.
- Every wait has an end, also if the hardware never answers.
- An output is at its safe level from the start, after a drop and after a panic.
- A driver takes the `embedded-hal` 1.0 traits where one exists, and `embedded-io` 0.7.1 for the serial
  line. That version is in `Cargo.lock` already. No other package is needed.
- `hello` and `buttons` stay the same to the byte.
- Pins of the flash and of the console are refused, and so are outputs on pins that are only inputs.
  A pin that decides how the chip starts gets the warning HW-101, as today.

## Which hardware, and why

| Driver | Hardware | At once | Why this one |
|---|---|---|---|
| UART | UART1 and UART2 | 2 | UART0 is the console |
| SPI | SPI2 and SPI3 | 2 buses, any number of devices | SPI0 and SPI1 belong to the flash |
| PWM | LEDC, high-speed half | 8 outputs, 4 frequencies | It is made for this, and changes take effect between two periods. The MCPWM is for motors, with dead time and fault inputs |
| Pulse capture | RMT, channels 0 to 3 | 2 inputs | It records a whole signal without the processor. The PCNT only counts edges. The MCPWM capture interrupts at each edge |
| 1-Wire | RMT, channels 4 to 7 | 2 buses | See below |

### 1-Wire: RMT or a timed pin?

A bit on 1-Wire takes about 70 us. To read one, the chip pulls the line low for a few microseconds and
has to look within 15 us of the start.

- **A timed pin** is less code. But it has to mask interrupts for up to 15 us in each bit that it reads,
  and it spins for the whole bit. Reading one DS18B20 by its address is about 200 bits, so 14 ms of spinning. An
  interrupt of the radio at the wrong moment, or a late one because of us, would damage something.
- **The RMT** makes and measures the times itself. Interrupts do not disturb it, and the thread sleeps
  for each byte.

The RMT it is. It costs a second channel for each bus, because a channel either sends or receives
(TRM 30.2.1).

## Who has what

`ports/esp32/chip/src/peripheral.rs` has one table with every bit of the clock and reset registers
(TRM registers 12.19 and 12.20) and its owner. A test makes sure that no bit has two.

| Peripheral | Bit | Interrupt | How a driver gets it |
|---|---|---|---|
| UART1, UART2 | 5, 23 | 35, 36 | `Claim::take`, which stops its clock when it is dropped |
| SPI2, SPI3 | 6, 16 | 30, 31 | `Claim::take` |
| LEDC | 11 | none used | `share`: the first user starts it, and it is never stopped |
| RMT | 9 | 47 | `share` |
| UART memory | 24 | | Belongs to the system. It holds the console's bytes too, so it is only turned on, and never reset |
| Flash, console, timers, fuses | 1, 2, 13 to 15 | | The system. No driver can name them |

The RMT has eight channels with 64 words of memory each. `rmt.rs` divides them, and a test makes sure
that nothing overlaps:

| Channels | For |
|---|---|
| 0 and 2, each with the memory of the next | The two pulse inputs, 256 levels each |
| 4 and 5, 6 and 7 | The two 1-Wire buses, one channel to send and one to receive |

### Interrupts

| Level | Lines free | Users with everything on |
|---|---|---|
| 1 | 9 | Kernel timer, I2C 0 and 1, SPI2, SPI3 and the RMT: 6 |
| 2 | 3 | The console's receiver, UART1 and UART2: 3, so it is **full** |

If a later driver needs level 2, one of the UARTs has to move. Asking for a line that is not there
panics at the first use.

### Outputs that follow a peripheral

Until now, a panic set the level of each output, but a pin that follows a peripheral does not listen to
that. A PWM output would have gone on. `Pin::output_from` in `pin.rs` now gives a pin to a peripheral
together with its level for off, and `outputs_off` takes it back after a panic. Programs without such an
output have none of that code. The PWM uses it. This was compiled and compared, but it has never switched
anything off on the ESP32. `pulse-test` checks it.

## UART

```rust
board.uart1.write(&cx, b"hello", deadline)?;
let count = board.uart1.read(&cx, &mut buffer, deadline)?;      // at least one byte
```

```toml
[buses.uart1]                   # uart1 or uart2
type = "uart"
bind = { tx = 17, rx = 16 }     # one of the two is enough
baud = 9600
parity = "none"                 # "none", "even" or "odd"
stop_bits = 1                   # 1 or 2
```

- **Limits.** 300 to 921,600 baud, 8 data bits. The divider has steps of 1/16, so the speed is less than
  0.1 % off.
- **Receiving.** The handler is in RAM, at level 2, and goes on while flash is written. It moves the bytes
  into a buffer of 512 bytes for each port. At 9600 baud that is half a second, but at 921,600 baud only
  5.5 ms, and one erase of flash took up to 24 ms on the ESP32. So a fast sender can lose bytes during an
  update.
- **Sending.** The thread fills the 128 bytes of the hardware and sleeps until there is room. `write`
  returns when the hardware has all bytes, and `flush` waits until the last one has left.
- **Errors.** `TimedOut`. `Lost`, once, after bytes were dropped or damaged, with how many of each kind,
  as the console has it. Bytes after a gap are never handed out as if there was none.
- **Traits.** `board.uart1.in_thread(&cx, limit)` has `Read` and `Write` of `embedded-io`. That trait knows
  no deadline, so the limit for each call is given here, and a call that ends by it is an error.
- **Safe level.** The line to the device is high from `Board::take` on, because low looks like a byte. An
  input gets the pull-up of its pin, so that a missing device is quiet. GPIO34 to 39 have none.
- **Chip faults to avoid.** 3.17: the number of bytes in the FIFO can be wrong, so it is worked out from
  the two addresses. 3.21: an interrupt while the FIFO is read can stop the bus, so interrupts are masked
  for each read. `serial.rs` does both already. TRM 19.3.3: resetting the FIFOs of UART1 can disturb UART2,
  and UART2 has no reset of its own. So a FIFO is emptied by reading, and that bit is not used.
- **Left out.** Flow control and RS-485, because they need more pins and a device to test with. DMA, 7 bits,
  finding out the speed, waking from sleep, and async.
- **Cost.** 512 bytes of RAM for each port that the board file names, and one line of level 2.

## SPI

```rust
use auris::embedded_hal::spi::SpiDevice;

let mut spi = board.display.in_thread(&cx);
spi.transfer(&mut answer, &[0x9F])?;
```

```toml
[buses.spi2]                    # spi2 or spi3
type = "spi"
bind = { sck = 18, mosi = 23, miso = 19 }     # mosi or miso can be left out

[devices.display]
driver = "auris-spi-device"
bind = { bus = "spi2", cs = 21 }
frequency_hz = 8000000
mode = 0                        # 0 to 3
```

- **Limits.** 100 kHz to 10 MHz, and never faster than asked. Any pin can be used, which delays the input
  by two steps of 80 MHz. TRM 20.4.2 has simple settings for that up to an eighth of 80 MHz, so 10 MHz is
  the end. Most significant bit first. A transfer can have any length, in pieces of 64 bytes, with a short
  pause of the clock in between.
- **Sharing.** Any number of devices on a bus, also in different threads, as with I2C. A transaction has the
  bus until its end. The settings change only if another device was there before.
- **Waiting.** A piece that takes at most 20 us is waited for by spinning, because going to sleep and back
  is two thread switches of about 4 us each and an interrupt. A longer one sleeps until the interrupt. Each piece has a limit of twice its time and
  1 ms. After that the driver resets the block and says `Stuck`. The clock comes from us, so only a fault
  can cause that.
- **Errors.** `Stuck`, and nothing else: SPI has no way to notice a missing device. The page has to say so.
- **Safe level.** The chip select is an ordinary output that is high for off. So it is high from
  `Board::take` on, between transactions and after a panic, and then no device listens.
- **To check first.** The block decides itself when it drives its lines (`SPID_oe` in TRM table 6.9-1). If it
  lets go of MOSI between two pieces, bit 10 of the pin's register makes the driver of the pin stay on.
- **Left out.** DMA: with it, large displays would need less of the processor. It needs buffers in one part
  of the RAM and is most of the work, so it can come when a program needs it. Being a device on somebody
  else's bus, two or four data lines, one shared data line, least significant bit first, and async.
- **Cost.** No buffer. One line of level 1 for each bus.

## PWM

```rust
use auris::embedded_hal::pwm::SetDutyCycle;

board.fan.set_duty_cycle_percent(40)?;
let real = board.fan.frequency_millihertz();     // in thousandths of 1 Hz
```

```toml
[devices.fan]
driver = "auris-pwm"
bind = { output = 25 }
frequency_hz = 25000
active_low = false
```

- **Limits.** 10 Hz to 40 kHz, 8 outputs, and 4 different frequencies on one board. The build counts both,
  and refuses more with HW-010.
- **Steps.** As many as the frequency allows, at most 32,768, because the trait counts them with 16 bits: all
  of them from 10 Hz to about 2.4 kHz, 2048 at 25 kHz and 1024 at 40 kHz. For a servo at 50 Hz that is 0.6 us.
- **Accuracy.** The frequency is at most 0.2 % beside the one in the board file, for every frequency in the
  range. `frequency_millihertz` says what it really is, as far as the crystal is right.
- **When a duty counts.** From the next period on, except for 0: that is off at once, so it can cut a pulse
  short. The driver does not wait for the change. The manual does not say what happens to a second change in
  the same period, so the test has to look.
- **Off and full.** 0 and the maximum are a steady level without a short pulse in each period. For 0, the driver
  turns the output off, because the manual does not say what two equal ends of a pulse do. For the maximum,
  the end of the pulse is never reached (TRM 28.2.3). The test has to show that both work.
- **Errors.** None. A duty above the maximum becomes the maximum.
- **Safe level.** Off from `Board::take` on, after a drop and after a panic. While the chip resets, only a
  resistor on the board can decide the level. If the program hangs, the output goes on, as an ordinary one.
- **Not for what can hurt somebody.** A heater or a motor needs its own protection. The page has to say so,
  as the one about lights does.
- **Left out.** Changing the frequency while it runs, because outputs share it. Fading by the hardware, which
  also has chip fault 3.12. Two outputs that must never be on together. The slow half of the block.
- **Cost.** No interrupt, no buffer, and no code in the kernel's port.

## Pulse capture

```rust
let pulses = board.remote.capture(&cx, &mut buffer, deadline)?;     // Pulse { high: true, ns: 9012400 }, ...
let wave = board.speed.measure(&cx, deadline)?;                     // Wave { high_ns, low_ns }
```

```toml
[devices.remote]
driver = "auris-pulse-input"
bind = { input = 27 }
pull = "up"
longest_us = 12000              # the longest level inside a signal
```

A signal starts with the first edge and ends when the level has not changed for `longest_us`. The program
gets how long each level lasted. That fits remote controls, the echo of an ultrasonic sensor, and a DHT22
if something else starts it.

`measure` is for a signal that repeats, such as PWM or the speed signal of a fan. It gives the average high and low
time of up to 127 periods, and from them the period and the frequency.

- **Limits.** `longest_us` can be 10 to 98,000, and is 20,000 if it is left out. A level has 15 bits (TRM
  30.2.2), so the step is the smallest multiple of 12.5 ns that fits: 12.5 ns up to 409 us, 0.6 us for
  20,000, and 3 us at the end. Two inputs, and 255 levels in one signal. Pulses below 1 us are taken for
  noise and ignored.
- **Accuracy.** One step, and the crystal. Interrupts and the radio change nothing, because the hardware
  measures.
- **Between two calls** nothing is recorded. A signal that has already started when `capture` is called looks
  like a shorter one, so a protocol has to check its start and its length.
- **Errors.** `TimedOut` if no signal came, or if it did not end. `TooLong` if it had more levels than the
  hardware or the buffer holds. Then there are no numbers, and not half of them. The manual does not say
  clearly what the hardware does when its memory is full. So the driver empties the memory before each signal,
  and if anything is in the last place afterwards, levels can be missing.
- **Traits.** `embedded-hal` has none for this.
- **Left out.** Every single level of an endless signal, counting, and decoding a remote control, which a package can
  do. Counting needs the PCNT, which nobody owns yet.
- **Cost.** The memory is in the hardware. One line of level 1, together with 1-Wire.

## 1-Wire

```rust
use auris::wiring::OneWireTrait;

let mut bus = board.onewire0.in_thread(&cx);
bus.reset()?;                   // Err(NoDevice) if nobody answers
bus.write(&[0xCC, 0x44])?;
bus.read(&mut answer)?;
```

```toml
[buses.onewire0]                # onewire0 or onewire1
type = "one-wire"
bind = { data = 4 }
pull_up_ohms = 4700             # the resistor from the line to 3.3 V

[devices.room]
driver = "auris-ds18b20"        # board.room.measure(&cx)?.value.millicelsius
bind = { bus = "onewire0" }
```

- **What it has.** Reset, writing and reading bytes, finding the address of each device, and the checksum of
  addresses and answers. They are in the package `auris-one-wire`, which knows no chip. The driver of a sensor
  is on top of that.
- **DS18B20.** The first such driver, in `drivers/ds18b20`. It measures with 12 bits, which takes up to 750 ms. The
  sensor gives 85 degrees after a loss of power, which looks like a measurement. So the driver writes a mark
  into the sensor first, and if that is gone, the answer is `Restarted` and not 85 degrees.
- **Limits.** The ordinary speed of about 14,000 bits a second, and two buses. Any number of devices, with
  their addresses found when the program runs. The board file has none, because nobody can read them from the
  part.
- **Waiting.** The thread sleeps for each byte, about 0.6 ms. A bit of the search needs an answer before the
  next one, but the answer and the next question fit into one step. So finding one device takes about 65 short
  sleeps and 22 ms.
- **Sharing.** A thread has the bus until it drops what `in_thread` gave it, because one exchange is several
  calls. Another thread waits in `in_thread` meanwhile. A DS18B20 keeps it for its whole measurement.
- **Errors.** `NoDevice`, `Shorted` if the line stays low, `Checksum`, `Disturbed` if the line did not do what was
  sent or if a device vanished during a search, and `Stuck` if the hardware did not finish within 5 ms.
- **The resistor.** The pull-up inside the chip is far too weak. HW-009 wants 1000 to 5100 ohm, and HW-103 warns
  if the file does not say. The upper limit follows the DS18B20, whose datasheet asks for about 5 kOhm.
- **Safe level.** The line is only ever pulled low or let go. Drop and panic let go of it.
- **Traits.** `embedded-hal` has none for this.
- **Left out.** Devices that take their power from the data line, because they need a strong pull-up at exact
  moments. The fast speed.
- **Cost.** One line of level 1, together with pulse capture.

## Tests on the ESP32 with nothing connected

The input of a pin stays on while the pin is an output. So one peripheral can listen to the pin that another
one drives, inside the chip. `bus-test` works like that already. The level really is on the pin, so **nothing
may be connected to the pins of the test**.

| Driver | The loop | What it has to show |
|---|---|---|
| UART | RX listens to the pin of TX, and UART2 to UART1 | Every byte value at 300, 9600, 115,200 and 921,600 baud, each parity and both stop bits. Wrong speed and wrong parity are noticed. No byte is lost at 115,200 baud while flash is written, and at 921,600 baud a loss is reported |
| SPI | MISO listens to the pin of MOSI | Lengths 0, 1, 63, 64, 65 and 1000, in each mode, at 100 kHz and 10 MHz. Two threads with two devices, and only one chip select is ever low. Edges of the clock are counted against its idle level |
| PWM | A pulse input listens to the pin | Period and high time at 50 Hz, 1 kHz, 25 kHz and 40 kHz. Duty 0 and full have no edge. A second output with the same frequency does not change. The pin is off after a drop and in a panic |
| Pulse capture | It listens to a pin that a timer sets, and to a PWM output | Known lengths from 10 us to 98 ms, 255 levels, one too many, no signal, and a signal that does not end |
| 1-Wire | A pretended device on the same pin, as in `bus-test`: the pulls of the pin stand for the line and for the device | Reset with and without a device, a shorted line, every byte value, and the search with several addresses |

This shows our side. It does not show that a real part understands it, nor long wires, nor the true speed,
because sender and receiver share one crystal. An error in both directions, such as a swapped bit order,
would also pass. So each driver has tests on the computer that compare the registers with numbers worked out
by hand from the TRM, and its page says that no real part was tried until one was.

`examples/esp32/pulse-test` has the last three rows, and ends with one line. In the emulator it runs to that line,
but the emulator has neither this LEDC nor this RMT: 24 of its 32 checks fail there, and the 8 that pass mostly
expect that nothing happens. So it only shows that the program ends and that each wait has an end.

## How the work is divided

This was the plan for three people at the same time. In the end one built PWM together with C, because they
need each other for their tests:

| Builder | Drivers | Files of their own |
|---|---|---|
| A | UART and PWM | `uart.rs` and `pwm.rs` |
| B | SPI | `spi.rs` |
| C | Pulse capture and 1-Wire | `rmt.rs`, `pulse.rs` and `one_wire.rs` |

Each name is there in `ports/esp32/chip/src`, `ports/esp32/kernel/src`, `ports/esp32/start/src/io` and
`crates/auris/src/wiring`, where it applies. They are listed in their `lib.rs` or `wiring.rs` already.

The build refuses UART and SPI for now, with "planned and does not work yet". To finish a driver:

1. Write it, with its types in `crates/auris/src/wiring/`. `tools/board/tests/planned.txt` shows the names and
   the order of the values that the board module uses. Name the types in `wiring.rs`.
2. Take its line out of `PLANNED` in `tools/board/src/drivers.rs`, and its lines out of the test
   `planned_buses_and_drivers_are_refused`. For UART, change the test of the package with a UART too.
3. Add it to the table in `docs/board-files.md`, to the pages of the site and to the change log. The site
   refuses a public name without a reference page.
4. Add an example with the test from the table above, and compare `hello` and `buttons` with the version before.
   Put new code at the end of a file that both use, because messages of a panic hold line numbers.

## What building changed

| This page said before | Now |
|---|---|
| A pulse is given in us, with a step of 1, 2 or 3 us | In ns, with the smallest step that fits. With 1 us, the duty at 40 kHz could be measured only to 4 % |
| An endless signal is left out | `measure` gives its average, because the test of PWM and a fan both need that |
| A full memory ends a signal with an error from the hardware | The manual is not clear about it, so the driver looks at the memory itself |
| Every duty counts from the next period on | 0 is off at once |
| Finding a device takes 200 sleeps and 15 ms | 65 sleeps and 22 ms |
| `NoDevice`, `Shorted`, `Checksum` and `Stuck` | `Disturbed` too, because the bus hears what it sends |

## Questions

1. The PRD says that SPI and PWM come with the first product driver that needs them. Is it fine to change that
   sentence? This page follows the newer wish.
2. Is a buffer of 512 bytes for each UART right? A setting `buffer_bytes` is possible later.
3. Which real parts are there to try? One for each driver would do, such as a GPS receiver, a small display, a
   servo, an infrared receiver and a DS18B20.
