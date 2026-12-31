# Proposal: UART, SPI, PWM, pulse capture and 1-Wire

Status: written on 29 December 2026, and not agreed yet. The questions are at the end. All five are
built, with the temperature sensor DS18B20 as the first driver on top. Their tests pass on the computer with
simulated registers. All five also pass their tests on an ESP32 of chip revision 3.1, with nothing connected.
The first run there failed. What was wrong is in the part [about UART](#what-the-esp32-showed-about-uart),
in [the one about SPI](#spi), and [at the end](#what-the-first-run-on-the-esp32-showed) for the other three.
After the repairs, all tests passed twice in a row, with [these results](../benchmarks/io-drivers-esp32.txt).
**No real device was ever connected.**

Building them changed this page. [What was wrong before](#what-building-changed) is at the end.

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
| 4 and 5 | What the two 1-Wire buses receive |
| 6 and 7 | What they send |

The senders have to be the highest channels. See [what two 1-Wire buses did to each other](#what-the-esp32-showed-about-1-wire).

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
output have none of that code. The PWM uses it. `pulse-test` calls it on the ESP32, and the PWM went off.

Once a driver in the same crate called `output_from`, the compiler inlined `outputs_off` in another way, and
`hello` and `buttons` changed by a few bytes. So `outputs_off` is split into two functions now, and both
programs are the same to the byte again. UART and SPI do without `output_from`, and a panic there works in
another way: see their safe levels below.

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
- **Who has it.** A port belongs to one thread, which reads and writes. A port that two threads share, one
  for each direction, is left out.
- **Two stop bits.** The chip's own setting for them is said not to work: a search result says that the maker confirmed
  it in its forum (esp32.com, "UART2 reception issue using 2 stop bits"). That page could not be read, and the
  list of chip faults does not have it. So the driver takes one stop bit, and for the second the delay that
  belongs to RS-485 (TRM register 19.18, DL1). `uart-test` measured how long a frame
  really is: with this delay it has the right length at 300, 9600 and 115,200 baud. At 921,600 baud the
  measurement is too coarse to see one bit.
- **Receiving.** The handler is in RAM, at level 2, and goes on while flash is written. It moves the bytes
  into a buffer of 512 bytes for each port. At 9600 baud that is half a second, but at 921,600 baud only
  5.5 ms, and one erase of flash took up to 24 ms on the ESP32. So a fast sender can lose bytes during an
  update.
- **Sending.** The thread fills the 128 bytes of the hardware and sleeps until there is room. `write`
  returns when the hardware has all bytes, and `flush` waits until the last one has left.
- **Errors.** `TimedOut`. `Lost`, once for each place where bytes were dropped or damaged, with how many of
  each kind. A reader first gets the bytes before that place, then the error, and only then those behind it.
  The buffer can remember eight such places. After one more, it drops new bytes and counts them, until the
  program has seen the first. `NoPin`, if the board file names no pin for that direction.
- **Damaged bytes.** The hardware only says that there was one, and not which. So everything that is in its
  FIFO then is dropped and counted, up to 128 bytes. That can cost good bytes, but no damaged one is handed
  out as good. If the error were reported a moment before its byte gets into the FIFO, that byte would come
  through. `uart-test` looks for that with 16 bytes of the wrong parity at 9600 baud: none came through.
- **Traits.** `board.uart1.in_thread(&cx, limit)` has `Read` and `Write` of `embedded-io`. That trait knows
  no deadline, so the limit is given here, for each single `read`, `write` and `flush`. `read_exact` and
  `write_all` make several of them. If `read_exact` fails, the bytes that it had already are gone.
- **A slow line.** The driver waits for room for 94 bytes, so that a long text needs few turns. That takes
  0.3 s at 2400 baud. So at the deadline it takes whatever fits, and says `TimedOut` only if nothing does.
- **The end of the last byte.** The manual does not say if the hardware reports it before or after the second stop
  bit. So `flush` looks again after the time of one bit if the sender is not idle yet. `uart-test` prints
  what the ESP32 does: at 300 baud with two stop bits, the sender was idle each time when the end was reported.
- **Safe level.** The line to the device is high from `Board::take` on, because low looks like a byte. After
  a panic, the hardware finishes the bytes that it has, up to 126, and then the line stays high. So this driver
  does not use `Pin::output_from`: taking the pin back in the middle would make a wrong byte. An input gets
  the pull-up of its pin, so that a missing device is quiet. GPIO34 to 39 have none.
- **Chip faults to avoid.** 3.17: the number of bytes in the FIFO can be wrong, so it is worked out from
  the two addresses. For the sender these are the other way round than for the receiver.
  3.21: an interrupt while the FIFO is read can stop the bus, so interrupts are masked
  for each read. `serial.rs` does both already. TRM 19.3.3: resetting the FIFOs of UART1 can disturb UART2,
  and UART2 has no reset of its own. So a FIFO is emptied by reading, and that bit is not used. That was
  measured too: this bit of UART1 also moved the address where UART2 reads what it sends.
- **After a drop.** A reset of a UART keeps the two addresses of its sender. So the driver makes them the same
  before a port starts again. Otherwise the next user would send old bytes.
- **Left out.** Flow control and RS-485, because they need more pins and a device to test with. DMA, 7 bits,
  finding out the speed, waking from sleep, and async.
- **Cost.** For each port that the board file names, 656 bytes of RAM, most of it the buffer, and one line
  of level 2. The handler takes 0.6 KiB of the RAM for code, and with both ports 1.1 KiB. See
  [the measurement](#what-each-driver-costs).

### What the ESP32 showed about UART

The first run on the board failed: from 9600 baud on, 136 of 256 bytes arrived. Small programs that print
the registers found the reasons.

- **The addresses of the sender are the other way round.** After 126 bytes were written, the register
  `UART_MEM_TX_STATUS` had 254 in its low part and 131 in its high part, and the count was 123. So the low one
  is where the next byte goes. In `UART_MEM_RX_STATUS` it is where the next byte is read. For the sender, the TRM 5.9 shows it the
  other way round: register 19.24 has the write address in the high part. The measurement says that this is wrong,
  and the driver had it as the TRM shows it. So it read 123 waiting bytes as 5 and wrote on, and the
  chip drops what it has no room for. Texts of up to 126 bytes were right, and so was one byte at a time in the
  flash window.
- **A reset does not empty the sender completely.** A port was dropped with 80 bytes left. After the reset the count was
  0, but the addresses were still 80 apart. The next user sent 80 old bytes first, and the driver never knew
  again how much room there was. Now a start puts in as many bytes as are missing, at the slowest speed and
  with no pin, and resets again. In the measurement, putting them in took 40 us at most. Without this step, 7 checks of `uart-test` fail.
- **`io-test` was wrong itself.** Its board file gave parity to UART2 only, and the test joins the two ports.
  From even parity to none, the chip reported frame errors. The other way, 77 of 100 bytes arrived, with errors.
  With the same parity on both sides there were none. Now both ports have it.

The simulated UART of the tests on the computer had the same wrong order as the driver, so it could not
notice. It now has the order, the reset and the dropped bytes of the ESP32.

After that, `uart-test` passed three times in a row, 69 of 69 checks each, and the serial lines in `io-test`
were right in all 2787 rounds of each of three runs. See [the results](../benchmarks/serial-lines-esp32.txt).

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
  is two thread switches and an interrupt, together about 10 us. A longer one sleeps until the interrupt. Each piece has a limit of twice its time and
  1 ms. After that the driver switches the chip select off, resets the block and says `Stuck`. The clock comes
  from us, so only a fault can cause that. A pause inside a transaction spins up to 20 us and sleeps above.
- **Processor time.** Measured on the ESP32, with 1000 bytes in both directions, in
  [this result](../benchmarks/spi-esp32.txt). At 100 kHz, 0.33 of 81.4 ms are missing for other threads, or
  0.4 %. At 10 MHz it is 0.27 of 1.0 ms, or 27 %. One piece costs about 16 us: 10 for the kernel and the
  interrupt, and the rest to move 64 bytes in and out. The limit is 20 us for each piece, and 20 us for the
  start and the end. That follows from the design: the driver spins for up to 20 us, so sleeping has to cost
  less, or spinning would be better.
- **The limit of the hardware without DMA.** The block holds 64 bytes, so there is one interrupt for each 64.
  Moving them in and out takes at least 2.6 us, because a register takes 15 cycles to write and 24 to read.
  At 10 MHz that is 5 % of the time. Filling the buffer in the interrupt handler would save the two thread switches.
  That is not built.
- **Errors.** `Stuck`, and nothing else: SPI has no way to notice a missing device. The page has to say so.
- **Safe level.** The chip select is an ordinary output that is high for off. So it is high from
  `Board::take` on, between transactions and after a panic, and then no device listens. Clock and data stay
  with the controller in a panic, and it stops by itself after at most 64 bytes.
- **Who drives the lines.** The block decides itself when it drives them (`SPID_oe` in TRM table 6.9-1). With
  bit 10 of the pin's register the pin decides, and always drives (TRM 6.9). The driver sets it, so it does not
  matter whether the block would let go of MOSI between two pieces.
- **Another mode.** The TRM does not say when the clock line takes a new idle level. If that is only at the next
  transfer, the first edge would come after the chip select, and the device would count one clock too many. So
  a change of the idle level first sends one byte while no device is selected.
- **Time around the chip select.** It is low for half a clock before the first edge, and for half a clock after
  the last one.
- **Reading.** The device gets 0xFF while a program only reads, because memory cards need a high line. The input
  has the pull-up of its pin, so that a missing device reads as 0xFF too. GPIO34 to 39 have none.
- **Chip faults.** None in Espressif's list is about SPI without DMA.
- **Left out.** The pins that are wired straight to a block and can go faster than 10 MHz: they need other
  settings of the input for each speed, and only a real device can show that those are right. DMA: with it, large displays would need less of the processor. It needs buffers in one part
  of the RAM and is most of the work, so it can come when a program needs it. Being a device on somebody
  else's bus, two or four data lines, one shared data line, least significant bit first, and async.
- **Cost.** No buffer. One line of level 1 for each bus. None of its own code is in RAM. See
  [the measurement](#what-each-driver-costs).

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
  short. The driver does not wait for the change.
- **Beyond the manual.** A new duty is a fade of one step for the hardware, and the manual does not support a second
  one before the first has ended (TRM 28.2.3, Notes). That happens at the first duty of an output, and with two
  changes in one period, which is up to 100 ms. `SetDutyCycle` has no way to wait. On the ESP32, a duty that came
  in the period after another one was lost for good. So the driver ends the old fade first, with a 0 in its
  register, and then writes the new duty. After that, the last duty always counted: 24,220 pulses at 40 kHz
  and 861 at 1 kHz were watched while it changed, and none was wrong.
- **Off and full.** 0 and the maximum are a steady level without a short pulse in each period. For 0, the driver
  turns the output off, because the manual does not say what two equal ends of a pulse do. For the maximum,
  the end of the pulse is never reached (TRM 28.2.3). Neither had an edge on the ESP32.
- **Errors.** None. A duty above the maximum becomes the maximum.
- **Safe level.** Off from `Board::take` on, after a drop and after a panic. The pin is also pulled to that
  level, because no output drives it while the chip restarts. On pins 0, 2, 4, 12 to 15, 25 to 27, 32 and 33 the
  pull stays through a restart by software, such as after a panic. That is the chip's design, and it was watched
  on 4 and 12 to 15 only. All other pins need a resistor on the board,
  and every pin does after power comes on or a reset by the watchdog. If the program hangs, the output goes on, as
  an ordinary one. See [what a panic showed](#what-a-panic-showed).
- **Not for what can hurt somebody.** A heater or a motor needs its own protection. The page has to say so,
  as the one about lights does.
- **Left out.** Changing the frequency while it runs, because outputs share it. Fading by the hardware, which
  also has chip fault 3.12. Two outputs that must never be on together. The slow half of the block.
- **Cost.** No interrupt, no buffer, and nothing in the kernel's port. See [the measurement](#what-each-driver-costs).

### What a panic showed

`panic-test` switches eight outputs on, marks the moment on a ninth pin and panics. The coprocessor of the chip,
which a restart by software leaves alone, looks at the pins every 3.6 us until the next start. It can see pins 4
and 12 to 15 all the way. Pins 25 to 27 read low during the restart, whatever they are, so the next start looks at
them before it sets them up.

| End | All outputs off after |
|---|---|
| A panic in a program with crash records | 46 us |
| A panic in a program without them | 28 us |
| A panic with all interrupts masked | 46 us |
| An exception | 39 us |

No output that can be watched went on again before the next start had it, which was 0.16 to 0.19 s later. That
includes the active low outputs on pins 4, 12 and 14. The chip itself pulls 4 and 12 towards on after a reset, and
the pull of the driver held them. A reset by the watchdog stops the coprocessor too, so nothing was measured there.
Pins 0, 2, 32 and 33 were not tried. For 25 and 27, a low level at the next start says little, because a pin with
nothing connected reads low without the pull too.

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
  30.2.2), so the step is the smallest multiple of 12.5 ns that fits: 12.5 ns up to 384 us, 0.6 us for
  20,000, and 3 us at the end. It leaves 25 us of room above `longest_us`, for the reason below. Two inputs, and 255 levels in one signal. Pulses below 1 us are taken for
  noise and ignored.
- **Accuracy.** One step, and the crystal. Interrupts and the radio change nothing, because the hardware
  measures.
- **Between two calls** nothing is recorded. A signal that has already started when `capture` is called looks
  like a shorter one, so a protocol has to check its start and its length.
- **Ending a signal early.** The hardware goes on with a signal that has begun, although it is told to stop. So the
  driver sets the shortest idle time, and the signal is over after 4.2 us at most.
- **Reading while another receiver runs.** A read of the RMT's memory destroys the word that it reads, if any receiver
  writes at that moment. The manual and the list of chip faults do not have this. A receiver writes about 1 us after
  an edge, because of its filter. So the driver looks at the pins of the others, reads only after 1.4 us without an
  edge, and puts the end of their signals off meanwhile. It masks interrupts for that. That took up to 7 us at a
  time, and 11 us with nothing in the cache of the flash.
- **Levels a little over `longest_us`.** So while the other input or a 1-Wire bus is read, a signal can end later.
  A level got up to 11.7 us longer that way on the ESP32. It then counts with its true length, or it ends the
  signal, as it should. But a length has only 15 bits, and the step once left no room. With `longest_us` = 409, levels
  of 410 us came out as pulses of 363 ns, in 240 of 400 tries. Now there is room for 25 us.
- **Errors.** `TimedOut` if no signal came, or if it did not end. `TooLong` if it had more levels than the
  hardware or the buffer holds. Then there are no numbers, and not half of them. The manual does not say
  clearly what the hardware does when its memory is full. On the ESP32 it stores nothing more. It also reports an
  error for a signal of 254 or 255 levels, which is whole. So the driver empties the memory before each signal,
  and looks for the end in it.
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

### What the ESP32 showed about 1-Wire

**Two threads with a bus each disturbed each other.** `io-test` had one thread for both buses, so they took turns,
and nobody noticed. With two threads, bus 0 was wrong in 4 of 3920 rounds. The reason is
in the memory of the RMT. If a receiver stores the end of its signal at the moment at which a sender takes a word, the word
turns to 0, which means the end. The chapter of the manual about the RMT does not say so.

It depends on the numbers of the channels. Each pair was tried 24,000 times, with the end of the received signal at each moment around the
start of the other:

| Sender | Receiver | Times that a word was destroyed |
|---|---|---|
| 4 | 5 or 7 | 128 and 131 |
| 5 | 6 | 143 |
| 6 | 7 | 126 |
| 5 | 4 | 0 |
| 6 or 7 | 0, 2, 4 or 5 | 0 |

So only a receiver with a higher number does harm. The buses used to send on 4 and 6. Now they send on 6 and 7, above
every receiver. After that, no round was wrong in 20 seconds with a thread for each bus. A
test in `pulse-test` starts one bus just when the other ends: 12 of 12,000 tries were wrong before, and none now.

## Beside the radio

The drivers and the radio both mask interrupts for a moment now and then. `radio-io-test` runs UART, SPI, pulse
capture and both 1-Wire buses while the radio advertises and then listens. In four runs, no byte and no length was
wrong.

While advertising, the radio asked for air time about as often with the drivers at work as without: within 0.3 % in
three runs, and 1.1 % more often in one, which failed the check of 1 %. The test checks only these requests for
air time, also while the radio listens, and not how many packets were heard. While listening, it handed on 17 %, 10 % and
1 % fewer reports of others with the drivers at work, and 1 % more. The number of packets in the air changes by
itself, by more than that from one turn to the next. **So a loss while listening is neither shown nor ruled out.**
See [the runs](../benchmarks/io-drivers-esp32.txt).

## Tests on the ESP32 with nothing connected

The input of a pin stays on while the pin is an output. So one peripheral can listen to the pin that another
one drives, inside the chip. `bus-test` works like that already. The level really is on the pin, so **nothing
may be connected to the pins of the test**.

| Driver | The loop | What it has to show |
|---|---|---|
| UART | RX listens to the pin of TX, and UART2 to UART1 | Every byte value at 300, 9600, 115,200 and 921,600 baud, each parity and both stop bits. Wrong speed and wrong parity are noticed. No byte is lost at 115,200 baud while flash is written, and at 921,600 baud a loss is reported |
| SPI | MISO listens to the pin of MOSI | Lengths 0, 1, 63, 64, 65 and 1000, in each mode, at 100 kHz and 10 MHz. Two threads with two devices, and only one chip select is ever low. Another thread reads the pins, and decodes the slow transfers as a device in that mode would. A controller that is held in reset is an error in time, and the next transfer works. `spi-test` does this, and passes on the ESP32 |
| PWM | A pulse input listens to the pin | Period and high time at 50 Hz, 1 kHz, 25 kHz and 40 kHz. Duty 0 and full have no edge. Many duties within a few periods, at 10 Hz and 1 kHz: no pulse is wrong, and the last one counts. A second output with the same frequency does not change. Eight outputs at once with four frequencies are right. The pin is off after a drop and in a panic |
| Pulse capture | It listens to a pin that a timer sets, and to a PWM output | Known lengths from 10 us to 98 ms, 255 levels, one too many, no signal, and a signal that does not end. A level a little over the longest is never a short pulse, also while the other input is read |
| 1-Wire | A pretended device on the same pin, as in `bus-test`: the pulls of the pin stand for the line and for the device | Reset with and without a device, a shorted line, every byte value, and the search with several addresses. One bus begins just when the other ends |

This shows our side. It does not show that a real part understands it, nor long wires, nor the true speed,
because sender and receiver share one crystal. `pulse-test` also measures its pulses with the cycle counter of
the processor, so that a wrong sender does not look like a wrong receiver. A pulse that the test itself makes more than 3 us too
long is an error too. An error in both directions, such as a swapped bit order,
would also pass. So each driver has tests on the computer that compare the registers with numbers worked out
by hand from the TRM, and its page says that no real part was tried until one was.

The emulator has UART1 and UART2, but no way from one pin to another, no speed and no parity. With
both ports joined outside of it, bytes went through the driver in both directions, also in a flash window.
Most checks of `uart-test` fail there. A test there is worth little for timing, and does not count for the
roadmap. SPI2 and SPI3 move no bytes there: 2 checks of `spi-test` pass and 22 fail.

`examples/esp32/pulse-test` has the last three rows, and ends with one line. All of its 53 checks pass on the
ESP32, with the search and the sensor driver on each of the two 1-Wire buses. The emulator has neither this LEDC nor this RMT: when the test had 34 checks, 26 of them failed there, and
the 8 that passed mostly expect that nothing happens. So the emulator only shows that the program ends and that
each wait has an end.

### All at once

`examples/esp32/io-test` uses UART1, UART2, SPI2, SPI3, two PWM outputs, two pulse inputs, two 1-Wire buses
and I2C at the same time, in seven threads, also with nothing connected. Each 1-Wire bus has a thread of its own. Each output is heard by an input
inside the chip, and every byte and every length is compared. On I2C, the chip pretends a device with a memory at
10 kHz, and eight bytes go there and come back in each round. Meanwhile

- others ask for each block again and again, and have to be refused,
- all threads stand still for 5 ms at a time, as when flash is written,
- SPI2 is held in its reset five times, which only its own driver may notice,
- UART1 is started and stopped more than a hundred times, which UART2 may not notice.

At the end it prints how much of each stack was used, and how much of the processor was left. The emulator has
too little of this hardware, so nearly all of it fails there. It did show that the program ends, and that
each second user was refused, 300 of 300 times.

Until 29 December 2026, one thread had both 1-Wire buses, and they took turns. So what this page said about all at
once was not shown for them. With a thread for each, [the test found a fault](#what-the-esp32-showed-about-1-wire).

On the ESP32, `io-test` passes with all repairs together, with
[these results](../benchmarks/io-drivers-esp32.txt). With everything at work, 41 % of the processor were left. No
round was wrong, and every second user was refused. It does not show everything: only SPI2 and UART1 are reset,
and the panic there is only the function that a panic calls first. `panic-test` makes real ones.

The I2C bytes found two faults. While other drivers were busy, about 1 of 1500 reads of the FIFO register took two
bytes out and gave the second one. The driver now reads the memory of the FIFO, which gives the same byte however
often it is read. And a second shared bus on one controller panicked. It now gets the error `InUse`.

On the computer, a test starts, resets and stops each block, and compares both shared registers bit by bit:
nobody else's clock or reset changes.

## What each driver costs

Each number is what a program with this driver has more than the same program without it. The program prints
and sleeps, and calls each function of the driver once. It was built and not run, in bytes:

| Driver | Flash | Of that, copied to RAM as code | RAM for data | Stack of the thread |
|---|---|---|---|---|
| UART, one port | 8436 | 1720 | 660 | 304 |
| SPI, one bus and one device | 8700 | 3652 | 104 | 368 |
| PWM, one output | 3016 | 84 | 8 | 192 |
| Pulse capture, one input | 4632 | 1396 | 32 | 336 |
| 1-Wire, one bus | 10,380 | 4364 | 96 | 352 |
| All five | 25,156 | 5348 | 868 | 528 |

- Measured on 30 December 2026 with commit df3c7a3 in the layout of Micro. Flash is larger than before for every
  driver, among other things because drivers now tell sleep when they work.
- Most of the code in RAM belongs to the kernel: semaphores, and for SPI and 1-Wire also the mutex that lets
  threads share a bus. The empty program does not need them, but most programs have them already. So all
  five together cost much less than their sum.
- The handler of UART is in RAM. So is the careful read of the RMT's memory, 476 bytes for pulse capture and
  1-Wire together.
- The stack is the deepest chain of calls in the built program, from the thread's function on. The empty
  program has 192. Calls through a pointer and a panic are not in it, so it is a lower limit. `io-test` prints what
  is really used on the ESP32.
- The threads of `io-test` also hold their own buffers, 200 to 600 bytes. On the ESP32, the most that one used
  was 1552 bytes with SPI and 1088 with any other, which is I2C.
- A program with one serial line has the buffer of that port only. That was measured too with
  `page-examples`, which uses the port in several functions.
- `hello`, `buttons` and the bootloader are the same to the byte as before the drivers.

Measuring this the first time found 3.6 KB of code of SPI and 1-Wire in RAM for no reason: the kernel's linker
script puts everything there that has a type of the kernel in its name. It is in flash now.

## What building changed

| This page said before | Now |
|---|---|
| A pulse is given in us, with a step of 1, 2 or 3 us | In ns, with the smallest step that fits. With 1 us, the duty at 40 kHz could be measured only to 4 % |
| An endless signal is left out | `measure` gives its average, because the test of PWM and a fan both need that |
| A full memory ends a signal with an error from the hardware | The error also comes for a whole signal, so the driver looks at the memory itself |
| Every duty counts from the next period on | 0 is off at once |
| Finding a device takes 200 sleeps and 15 ms | 65 sleeps and 22 ms |
| A long SPI transfer leaves others nine tenths of the looks at the pins that they have without one | Looking takes longer while a device is selected, also without a transfer. Now the test measures how long the processor is away. The driver took more than its 20 us for a piece too, and that is repaired |
| `NoDevice`, `Shorted`, `Checksum` and `Stuck` | `Disturbed` too, because the bus hears what it sends |

## What the first run on the ESP32 showed

PWM, pulse capture and 1-Wire failed 11 checks. Each cause was measured on the board, with the cycle counter of
the processor as a second way. The first five were faults of the drivers, and the last two of the test.

| What was seen | Cause | Now |
|---|---|---|
| 1 kHz read 245 us and not 250, and 25 and 40 kHz timed out. The PWM was right | A receiver goes on after a stop, and mixes the old signal into the next one. With a full memory it never records again | The driver ends the signal |
| Whole signals of 254 and 255 levels were `TooLong` | The hardware reports a full memory for them too | The driver looks for the end |
| The last of many duties did not count | A duty in the period after another one is lost | The driver ends the old fade first |
| With all drivers at work, about 1 of 500 rounds was wrong | A read of the RMT's memory while another receiver writes destroys the word | The driver reads when no other can write |
| A pulse of the last signal came again | Started within a level and with one edge before the end, the hardware hands out an old length | The driver knows it by its level, and drops it |
| A pulse of 10 us read 24 us | It was that long. The code that made it waited for the flash | That code is in RAM |
| Found later by a review: a level a little over the longest came out as a pulse of 363 ns | Its end was put off while the other input was read, and the length began from 0 again | The scale leaves room for 25 us |
| Found later by a review: with a thread for each 1-Wire bus, about 1 of 1000 rounds of bus 0 was wrong | A receiver with a higher channel destroys a word that a sender takes, when its signal ends | The senders have the highest channels |
| The pretended 1-Wire device got nothing | Its handler was called twice for some edges, because the first call had not cleared them in time | It ignores a call without an edge |

## Questions

1. The PRD says that SPI and PWM come with the first product driver that needs them. Is it fine to change that
   sentence? This page follows the newer wish.
2. Is a buffer of 512 bytes for each UART right? A setting `buffer_bytes` is possible later.
3. Which real parts are there to try? One for each driver would do, such as a GPS receiver, a small display, a
   servo, an infrared receiver and a DS18B20.
