---
description: The scripts for checks, board tests, benchmarks and the emulator.
branch: main
code:
  - README.md
  - scripts/check.sh
  - scripts/run.sh
  - scripts/stress.sh
  - scripts/emulator.sh
  - scripts/update_test.sh
  - scripts/update_line.py
  - scripts/shell_test.sh
  - scripts/sleep_test.sh
  - scripts/light_sleep_test.sh
  - scripts/clock_test.sh
  - scripts/log_test.sh
  - scripts/power_cuts.py
  - scripts/cut_points.py
  - scripts/update_power.py
  - ports/esp32/chip/src/cut_points/mod.rs
---

# Scripts and tests

## Without a board

| Command | What it does |
|---|---|
| `scripts/setup.sh` | [Installs the tools](setup.md) |
| `scripts/check.sh` | Tests on this computer, builds for every target, builds a new project, takes a package through marketplaces, compiles the `auris` command for other systems, and tests the installers. Says how long each part took. With names of parts, such as `scripts/check.sh project registry`, only those, one after the other. [The parts](#the-parts-of-checksh) |
| `scripts/registry_test.sh` | Makes marketplaces of its own, publishes a driver, adds it to a new project, builds that and runs it in the emulator. Then it yanks a version and changes a package. Downloads what is missing first, and then uses no network. Without the emulator, it says `SKIPPED` for that part. Part of `check.sh` |
| `scripts/own_code.sh` | Checks that no ESP32 program holds an Espressif package, except the closed libraries in one with the [radio driver](../connect/radio-copy.md). Part of `check.sh` |
| `examples/tested` | A project with tests for [`auris test`](../cli/test.md). `scripts/project_test.sh` runs them on a stand-in for the board and in the emulator |
| `scripts/emulator.sh <example> <seconds> [text]` | Runs an example in the emulator |
| `scripts/recovery_test.sh emulator` | Damages every slot and [recovers](../ota/recovery.md) in the emulator, also after its serial line closed and after it was ended in the middle and started again. After that end, `auris` stands still until the bootloader waits again, because a busy computer starts the emulator too slowly for it |
| `scripts/recovery_test.sh signed-start` | Sends an unsigned and then a signed program to a bootloader with [signed start](../ota/signed-start.md), in the emulator |
| `scripts/signed_start_test.sh` | [Signed start](../ota/signed-start.md) on and off, and the secure boot of an emulated chip, with programs and bootloaders that are signed, unsigned, changed or signed with another key. The fuses are a file. It has no mode for a board |
| `scripts/update_test.sh emulator signed-start` | [Sends updates](#updates-over-the-cable) to a program behind a bootloader with signed start on, in the emulator. The last one is not signed for the start and is refused there |
| `scripts/update_test.sh emulator shell` | The same updates, with a [shell](../sdk/shell.md) in the thread of the updates. The first version has an open one, and `auris ota sign` has to refuse it. The releases run only what is signed |
| `scripts/shell_test.sh emulator` | Sends commands to the [shell](../sdk/shell.md) of `shell-test` with [`auris shell`](../cli/shell.md), in frames, and as somebody types them, with cut frames and noise. Some of them belong to the program, and one takes longer than 15 seconds. It restarts the device, also while a version is on trial. Then the same with `apps`, where two apps have a `level`, and with `--app`. Then with a [release](../sdk/shell.md#in-a-release): signatures that are changed, recorded, repeated, foreign or made for an update run nothing. The emulator has no ADC, so the program only pretends to have random numbers there. And with a release without a shell. At last, [`auris time set`](../cli/time.md#a-release) with a release: the right key and a wrong one, a time that is sent twice, held back or out of range, and releases without a clock or a shell. It also prints what the shell takes |
| `scripts/shell_test.sh emulator time` | Only that last part, in about a minute |
| `scripts/sleep_test.sh emulator` | [Deep sleep](../sdk/sleep.md) as far as the emulator can show it. It cannot sleep, so a restart takes that place: wake-ups by time, kept data, a trial, an update, and a program that is damaged meanwhile. With `signed` behind it, the same with [signed start](../ota/signed-start.md), and a signature that is damaged meanwhile. About 5 minutes |
| `scripts/light_sleep_test.sh emulator` | [Light sleep](../sdk/light-sleep.md) as far as the emulator can show it. It cannot sleep, so waiting takes that place, and the clock stands still meanwhile: deadlines, the clock, wake locks, an interrupt, the supervisor, a trial, and `auris inspect power`. No pin wakes anything there. About 3 minutes |
| `scripts/clock_test.sh emulator` | [The time of day](../sdk/clock.md): unknown at first, set by `auris time set`, `auris monitor` and `auris inspect power`, a stand-in for a network, wrong sources, a restart, a crash, and sleep as far as the emulator can show it. It also checks that no other thread waits longer. The emulator never loses its power, and drift does not show there. About 4 minutes |
| `scripts/schedule_test.sh emulator` | [Sleep by itself](../sdk/sleep-schedules.md) as far as the emulator can show it, with waiting and a restart in place of sleep: the time without use, a lock, waking at noon, three nights of one minute with the clock moved forward and back, and `auris inspect power`. No pin wakes anything there. About 8 minutes |
| `scripts/shell_test.sh emulator tasks`, `board tasks` | Only the part about [`auris inspect tasks`](../cli/tasks.md): a thread that never sleeps gets nearly all the time, and a signed release shows it only to the owner of the key. The full run has it too |
| `scripts/shell_test.sh emulator power`, `board power` | Only the part about the battery in [`auris inspect power`](../cli/power.md#the-battery), in less than a minute in the emulator. It needs no battery. The emulator has no ADC, so there is no voltage there. The full run has it too |
| `scripts/shell_test.sh emulator settings`, `board settings` | Only the part about [settings](../sdk/settings.md) in the shell, alone and beside updates: right and wrong values, a restart in between, and names that are not in the list. On the board, it writes to the place of the settings and removes its own at the end. The security epoch of `shell-test` stays there. The full run has it too |
| `scripts/shell_test.sh emulator files`, `board files` | Only the part about [files](../sdk/storage.md#in-the-shell) in the shell, on a volume in RAM, and in Micro also on one in flash: each command, a full volume, missing files, names that are too long, paths outside of the volumes, and a restart. On the board, it writes to the first 64 KiB of the volumes, where the files of other tests are lost. The full run has it too |
| `scripts/shell_test.sh emulator tree`, `board tree` | Only the part about the [tree of names](../sdk/shell.md#the-tree-of-names): each value is compared with the command that shows it too, each file has both names, and wrong or secret names lead nowhere. Then the same in a signed release. On the board, it writes to the first 64 KiB of the volumes, where the files of other tests are lost. The full run has it too |
| `scripts/shell_test.sh size` | Only builds, and prints what the shell takes |
| `scripts/log_test.sh emulator` | Compares what [`auris monitor`](../cli/monitor.md#log-messages) shows of the [log](../sdk/log.md) with what `log-test` has written: from threads and an interrupt handler, too many at once, and with wrong or missing texts. Three panics are made on purpose: before anything ran, right after messages, and with a damaged log |
| `scripts/log_test.sh size` | Only builds, and compares 20 messages as a log, as text, and without them |

### The parts of check.sh

| Part | What it does |
|---|---|
| `host` | Format, lints and all tests on this computer |
| `riscv` | Builds the portable packages for RISC-V |
| `esp32` | Builds every program for the ESP32 and looks into the files |
| `lite_1m`, `lite_512k`, `nano` | Build the bootloader and the board tests for this layout, where each has to fit |
| `signing` | Builds programs with a signed shell, signed start and stops in an update, for every layout |
| `own_code` | Runs `scripts/own_code.sh` |
| `project` | Runs `scripts/project_test.sh`, which makes a project and builds it |
| `driver_pages` | Follows the page of each driver, and makes new drivers |
| `registry` | Runs `scripts/registry_test.sh` |
| `hosts` | Compiles the `auris` command for Windows and Linux |
| `crates` | Builds programs that have nothing but the crates as they go to crates.io |
| `installers` | Tests the installers and the release scripts with stand-ins |

They run side by side. Only those that share a folder for builds take turns: `esp32` to `own_code`, and `project` and `driver_pages`. The output of each is in `target/logs`.

On a pull request to `main`, GitHub gives each part a job of its own, such as `code / host`. So its page shows which part runs, how long it took and which one failed. The check `code` passes only if all of them do. A change only to `apps/docs` or `CHANGELOG.md` runs only the parts that read these files.

## On the board

`run.sh` writes the flash from its start to the end of slot A, and everything in there is lost:

| Profile | Overwritten each time | What else is in there |
|---|---|---|
| `micro` | `0x000000` to `0x100000` | The slot choice, radio calibration, factory data, and the progress of updates |
| `lite`, 1 MiB | `0x000000` to `0x080000` | The slot choice |
| `lite`, 512 KiB | `0x000000` to `0x040000` | The slot choice |
| `nano` | `0x000000` to `0x040000`, all that it has | **The settings, crash records and factory data** |

[`auris flash`](../cli/flash.md) is different: it leaves settings, crash records and factory data alone.

**The computer must stay awake during a test, with its lid open.** While it sleeps it reads nothing, and the USB adapter can go away.

| Command | What it does |
|---|---|
| `scripts/run.sh hello 10` | Runs an example and shows its output for 10 seconds |
| `scripts/run.sh kernel-test 60 "kernel tests done"` | Tests the kernel |
| `scripts/run.sh chip-test 30 "chip tests done"` | Tests timers, interrupts, pins and the watchdog |
| `HOST=chip_test.py scripts/run.sh chip-test 120` | Also serial input, and the clock against your computer's |
| `scripts/run.sh bus-test 60 "bus tests done"` | Tests I2C and the ADC, with nothing wired to the board |
| `scripts/run.sh uart-test 120 "uart tests done"` | Tests [serial lines](../drivers/serial-lines.md) on UART1 and UART2, with nothing wired to the board |
| `scripts/run.sh pulse-test 60 "pulse tests done"` | Tests PWM, pulse capture and 1-Wire, with nothing wired to the board |
| `scripts/run.sh io-test 120 "io tests done"` | Uses UART, SPI, PWM, pulse capture, 1-Wire and I2C at once, with nothing wired to the board, and prints how much stack each thread used |
| `scripts/run.sh radio-io-test 480 "radio io tests done"` | Uses UART, SPI, pulse capture and 1-Wire while the radio advertises and listens, and counts what the radio does with and without them. Nothing may be wired to the board. It writes the calibration of the radio to flash |
| `scripts/run.sh panic-test 40 "panic tests done"` | Panics four times with eight PWM outputs on, and shows how long they stayed on, and what their pins did until the next start. Nothing may be wired to the board. |
| `scripts/run.sh flash-test 180 "flash tests done"` | Tests the flash driver, and measures how long erasing and writing take |
| `scripts/run.sh files 10 "files done"` | Adds a line to a file in flash and to one in RAM at each start, with [`auris::storage`](../sdk/storage.md) |
| `scripts/run.sh volume-test 180 "volume tests done"` | Uses files in RAM and in flash with the same code, and resets the chip while it writes them |
| `scripts/run.sh ota-test 90 "ota tests done"` | Updates itself with a signed copy of its own image, and restarts five times |
| `scripts/update_test.sh board` | Signs updates and [sends them over the cable](#updates-over-the-cable) |
| `scripts/update_test.sh board load`, `scripts/update_test.sh board resets 5` | [Measures, floods and resets](#updates-under-load-and-with-resets) the board during updates |
| `scripts/update_test.sh board cuts` | [Cuts the real power](#real-power-cuts), with a person who pulls the cable |
| `scripts/shell_test.sh board`, `scripts/update_test.sh board shell` | The [shell](../sdk/shell.md), alone and beside updates. They need nobody at the board, and the last line says if all passed. The first one ends after at most 30 minutes, writes seventeen programs one after the other, sixteen in Nano, and leaves the last one on the board. That is a release of `shell-test` with the tree of names. **After a part alone, it can be a development build, whose shell is open to whoever has the cable.** `scripts/shell_test.sh board time` runs only three of them, for [the time of a release](../cli/time.md#a-release). **Nobody has run that part on a board yet.** Both write the bootloader and slot A, and the second one also erases slot B and all settings. Without that part, both [passed on the ESP32](../../../../../benchmarks/shell-joined-esp32.txt) in `micro`. Only there can the first one show that a program can read voltages while the shell takes random numbers from the ADC |
| `scripts/log_test.sh board` | The [log](../sdk/log.md) on the ESP32, with the cycles that a message takes. It needs nobody at the board, and ends after at most 3 minutes. It writes the bootloader and slot A, and leaves crash records. It [passed](../../../../../benchmarks/log-and-update-points-esp32.txt) in `micro` |
| `scripts/sleep_test.sh board`, `scripts/sleep_test.sh board night` | [Deep sleep](../sdk/sleep.md) by time by a pin and by the reset line, for about 25 minutes or 8 hours. **Nobody has run them with `night` yet.** `scripts/sleep_test.sh board signed` does the first one with signed start, and **has not run yet** either. They need nobody at the board and no wires, and the last line says if all passed. They write the bootloader, both slots and the slot choice, and one step can write the security epoch into the settings |
| `scripts/light_sleep_test.sh board`, `scripts/light_sleep_test.sh board night` | [Light sleep](../sdk/light-sleep.md) for about 15 minutes or 8 hours: deadlines, the clock against that of the computer, a button that a resistor inside the chip plays, waking over the cable, a version on trial, and the watchdogs. **Nobody has run them with `night` yet.** They need nobody at the board and no wires, and the last line says if all passed. They write the bootloader, slot A and the slot choice |
| `scripts/clock_test.sh board`, `scripts/clock_test.sh board night` | [The time of day](../sdk/clock.md) for about 5 minutes or 8 hours, compared with the clock of the computer. **Nobody has run them with `night` yet.** They need nobody at the board and no wires, and the last line says if all passed. They write the bootloader, slot A and the slot choice, and erase the crash records |
| `scripts/schedule_test.sh emulator timed-wake`, `scripts/schedule_test.sh board timed-wake` | A [wake-up by time](../sdk/sleep-schedules.md#a-wake-up-by-time) that is not use, for about 2 minutes. **It has not run on the board yet** |
| `scripts/schedule_test.sh board`, `scripts/schedule_test.sh board night` | [Sleep by itself](../sdk/sleep-schedules.md) for about 12 minutes, or with a night of 8 hours after that, compared with the clock of the computer. **Nobody has run them with `night` yet.** They need nobody at the board and no wires, and the last line says if all passed. They write the bootloader, slot A and the slot choice |
| `scripts/recovery_test.sh board` | Damages every slot and [recovers](../ota/recovery.md) with `auris ota recover`. It prints how long the bootloader needs until it waits |
| `scripts/signed_start_board.sh` | [Signed start](../ota/signed-start.md) on and off, and four programs that it takes or refuses. Erases slot A, changes no fuse, and ends with signed start off |
| `scripts/run.sh supervisor-test 60 "supervisor tests done"` | Stops checking in, loops and hangs on purpose, and restarts three times |
| `scripts/run.sh trial-test 180 "trial tests done"` | The self-test after an update, and the security epoch. Restarts four times |
| `scripts/run.sh board-test 20 "board tests done"` | Tests the pins, bus and ADC of a [board module](../sdk/board-module.md), with nothing wired to the board |
| `scripts/run.sh spi-test 30 "spi tests done"` | Tests [SPI](../sdk/devices.md#a-device-on-spi) with nothing wired to its pins |
| `scripts/run.sh strip-test 120 "strip tests done"` | Sends frames for a [strip](../drivers/catalog/ws2812.md) of 300 LEDs and reads each bit back from the pin, also while flash is erased and while the radio works. Nothing may be wired to the board. It erases the test sector and writes the calibration of the radio |
| `scripts/run.sh lamp-strip 20 "lamp done"` | One program for any light, here with a strip as one light. `lamp-pin` and `lamp-pwm` are the same program with an LED |
| `scripts/run.sh onboard 120 "onboard: button ok"` | Tests the button and the light on the board. You press BOOT |
| `scripts/run.sh bench 120 "bench: ok"` | Runs the [test bench](../../../../../docs/bench.md), which needs its parts |
| `scripts/run.sh callback-test 30 "callback-test: ok"` | Tests what the radio driver does for the closed library |
| `scripts/run.sh async-test 60 "async-test: ok"` | Tests [async tasks](../kernel/async-tasks.md), and the Bluetooth host without the radio |
| `scripts/run.sh radio-start 60 "radio-start: ok"` | Starts the Bluetooth controller |
| `scripts/run.sh bluetooth 7200 "bluetooth: ok"` | A device for [a phone](../connect/first-connection.md). Ends after an hour of one connection |
| `scripts/benchmark.sh` | [Measures the kernel](../kernel/performance.md) and stores the result |
| `scripts/stress.sh minute` | Stresses the kernel for a minute, then makes faults on purpose to test the test |

The test commands fail if the board reports a failure, or skips a test. They also fail if the program panics or restarts when it did not plan to, even if all tests pass after that. `crash-test`, `start-test` and `panic-test` crash on purpose, and check each crash themselves.

Some tests also erase flash behind slot A. In `micro`:

| Test | Erases |
|---|---|
| `storage-test` | The settings and pairing keys, 64 KiB from `0x1E0000` |
| `files` | The 64 KiB of its volume, from `0x200000` |
| `volume-test` | The 2 MiB for volumes from `0x200000`, and 4 KiB at `0x019000`, which is reserved |
| `kernel-test`, `bus-test`, `chip-test`, `uart-test` | 4 KiB at `0x019000`, which is reserved |
| `crash-test` | The crash records from `0x1F0000` |
| `flash-test` | All of slot B |
| `ota-test` | All of slot B. Below 1 MiB, it also writes slot A, the slot choice, the progress of updates and the reserved 4 KiB at `0x019000` |
| `trial-test` | The same without the reserved 4 KiB, and all settings |
| `supervisor-test` | Adds up to three crash records |

`recovery_test.sh board` erases and writes from the start of flash to the end of the last slot: to `0x1E0000` in `micro`, `0x0F0000` and `0x070000` in the two sizes of `lite`, and `0x040000` in `nano`.

`ota-test` leaves the board with slot B selected and confirmed. The next `run.sh` or `auris flash` starts from slot A again. After its end, it runs again only when it is written again.

`AURIS_PROFILE=lite-1m`, `lite-512k` or `nano` before a command uses the flash layout of [Lite](../boards/profiles.md#lite) or [Nano](../boards/profiles.md#nano), and nothing behind it:

```bash
AURIS_PROFILE=lite-512k scripts/run.sh kernel-test 60 "kernel tests done"
```

| Test | Erases in Lite | In Nano |
|---|---|---|
| `kernel-test`, `bus-test`, `chip-test`, `uart-test` | The first 4 KiB of the settings | The same, but `run.sh` has emptied all of them already |
| `crash-test` | The crash records | The same |
| `flash-test` | All of slot B | Erases the settings, and leaves out what needs more than two sectors |
| `storage-test` | The settings and pairing keys, 32 KiB | The settings, 8 KiB. There are no pairing keys, and it checks that they are refused |
| `volume-test` | Nothing: there is no place for volumes in flash, so it only uses RAM | The same |
| `ota-test` | Both slots, the slot choice, the progress of updates, and the first 4 KiB of the settings | Does not build, because there is one slot |
| `trial-test` | Slot B, the slot choice, the progress of updates, and all settings | Does not build, because there is one slot |

The [layouts](../boards/profiles.md#lite) say where each part is.

A result of `stress.sh` is pass, fail or inconclusive. If the board lost power or its output did not reach the computer, the result is inconclusive, and the run has to be repeated.

## Updates over the cable

```bash
scripts/update_test.sh emulator
scripts/update_test.sh board
```

This makes two keys for the run, builds five versions of `update-test`, signs them, and sends them with the real `auris ota install`. It takes about 3 minutes in the emulator, and longer on the board.

It ends with `update tests done, all passed` and exit code 0, or with `update tests done, FAILED` and 1. In between, it prints one line for each check:

- A release with the wrong key is refused, and so is one for another product.
- The program says that it is busy at the first offer after each start, and the release is refused.
- Ctrl-C stops the transfer after 64 KiB. After a restart, it goes on there, and version 0.0.2 is installed.
- The program says no during the transfer, which waits, and for ten seconds before the restart, which waits too.
- Version 0.0.2 again and version 0.0.1 are refused.
- Version 0.0.3 panics after two seconds, and the device goes back to 0.0.2.
- Version 0.0.4 never passes its self-test. After 60 seconds, the device goes back to 0.0.2.
- Version 0.0.5 has a lower security epoch and is refused. Then version 0.0.1 is written over the cable once more, and it refuses 0.0.5 too, because the settings keep the higher epoch.
- Nothing behind the profile was written. Only the emulator can show that, so on the board the line says `skip`.

On the board, it first writes the bootloader, the slot choice and slot A as `run.sh` does, and all in there is lost. The updates erase slot A, slot B, the slot choice and the progress of updates, in each profile. It also writes zeros over all settings, so the first start has to prepare them. Crash records stay, and the versions 0.0.3 and 0.0.4 add one each. The security epoch in the settings ends at 2. The board is left with 0.0.1 in slot A.

Nano has one slot, so there the script stops.

The emulator needs about [ten times as long as the ESP32](../../../../../benchmarks/update-test-emulator.txt) for the check of a signature, and more on a busy computer. After four seconds, `auris` sends the release again, and that costs the device another check. So before each command, the script waits until the device has answered everything. It also measures how fast the device runs, and waits if the computer is too busy. It says so, and waits for ten minutes at most in one run. After that it goes on, and a check can fail although nothing is wrong. The tests [with resets and cuts](#updates-under-load-and-with-resets) do not wait like this.

### Updates under load and with resets

```bash
scripts/update_test.sh board load
scripts/update_test.sh board resets 5
```

Here `scripts/update_line.py` stands between `auris` and the device, and sees each message. Both also run with `emulator` in place of `board`. All text of the device goes to `line.log` in `target/update-test/<profile>`.

`load` takes about 3 minutes. It measures the transfer, counts requests that were sent twice, and shows the stack of the update thread. Then it updates a program that prints without a pause. At last it sends offers with a wrong signature, and then hellos, for 15 seconds each and without waiting for replies. A less urgent thread has to keep more than 50% of its usual time during the offers and 30% during the hellos, and must print at least every 2 seconds. An update after that has to work.

`resets` installs one version after another and resets the device once during each, 15 times without a number. The moments are random, in turn during the transfer, the finish, the selection of the slot, the wait for the restart, and the trial. After each reset, the version that fits the moment has to start: the old one until the new one is selected, then the new one on trial, and the old one again if that trial was cut short. The new one has to be installed in the end, with the same command once more at most. It takes about 25 seconds for each reset. `SEED` repeats the moments of an earlier run. The reset line stops the chip and not its power. In the emulator, a reset ends the emulator and starts it again with the same flash. The emulator prints nothing for a few seconds after a restart, so there the script cannot tell whether a trial was cut short. Only the board tests that.

### Real power cuts

```bash
scripts/update_test.sh board cuts
```

[It passed on the ESP32](../../../../../benchmarks/power-cuts-and-clock-esp32.txt) in `micro`, with no cut in the check and selection. It needs a person beside the board, and about a minute for each of 6 cuts. Another number can follow. Nothing else may give the board power.

1. Hold the USB cable at the board. Lines for you start with `>>>`.
2. An update starts. The script counts 3, 2, 1, and says `PULL THE CABLE NOW`.
3. It notices that the port is gone, and waits 5 seconds. Then it says `PLUG IT IN AGAIN`. Any USB socket will do.
4. It finds the board again and says so. Leave the cable in until the next countdown.

The cuts are planned for five stages, in turn, and the script says which stage each one really met:

| Stage | How long it takes | Writes that a cut can meet |
|---|---|---|
| Transfer | 13 s | The free slot and the progress |
| Check and selection | **0.2 s** | The record of the image, and the slot choice |
| Wait for the restart | 1.5 s | None |
| Trial | 5 s | The mark that the trial was used, at its start |
| Confirmation | 2.5 s, from 5 s after the start | The confirmation, and then the security epoch in the settings |

A person meets the check and selection only by chance. If no cut did, the script says so, and the run shows nothing about that stage. The script cannot aim at a single write either. So of the 11 points of a cut in the plan, it shows only that a whole update survives cuts at these moments. The tests on the computer cover each write, and [another test](#a-stop-at-each-of-the-11-points) aims at each point.

Each version has a higher security epoch than the one before, so each confirmation changes the settings. After each cut, the script asks which version runs, and whether it is on trial. That has to fit the moment of the cut. Then it reads this version from flash and compares it with its release byte by byte, brings the update to its end with the same command, and looks that the device did not find its settings empty or damaged. At the end, it writes the first version again, which has to refuse the epoch before the last one.

A cut that comes later than 7.5 seconds after the start of the new version does not count and is repeated, three times at most. The last line says `all passed` with exit code 0, `FAILED` with 1, or `INCONCLUSIVE` with 3 if too few cuts came at the right moment, a stage other than the check was missed, or nobody was there for 5 minutes.

`scripts/update_test.sh emulator cuts` runs the same with a stand-in for the person, who once pulls much too late. It ends the emulator and starts it again. `NO_PERSON=1 scripts/update_test.sh board cuts` needs no person either: the reset line holds the chip still for as long as the cable would be out. Both test the script and not the power.

### A stop at each of the 11 points

```bash
scripts/update_test.sh board points
scripts/update_test.sh board pull
```

These are the points of an update where the power may go:

| Point | What happens there |
|---|---|
| 1 | A sector of the free slot is erased |
| 2 | A part of the image is written |
| 3 | All of the image is there, and its check begins |
| 4 | The record of the image is written, after the check |
| 5 | The sector for the slot choice is erased |
| 6 | The slot choice is written |
| 7 | The device restarts |
| 8 | The new version is on trial |
| 9 | The confirmation is written |
| 10 | The settings are written after the confirmation. Here that is a higher security epoch |
| 11 | The bootloader marks the new version as tried |

Here the device runs a test build that knows these points. The script asks for one with a line of text, and the chip waits there for its end. So nobody has to meet a moment of a few milliseconds. **No normal program or bootloader has this code.** Only the feature `cut-points` of `auris-chip-esp32` brings it, only `update_test.sh` asks for that, and `check.sh` looks that nothing else has it. Afterwards, `scripts/run.sh hello 5` puts a normal bootloader back.

`points` needs nobody, and no wires. It ends the device in up to three ways at each point:

| Way | What ends it | What it cannot show |
|---|---|---|
| Before | The chip stands still right before the write or the erase. Then the reset line | **A write or an erase that is under way.** Nothing is written at that moment |
| During | A watchdog in the chip resets it in the middle of the write, the erase or the check | A loss of power. The flash chip keeps its power, and may finish an erase that it has begun |
| Over and over | The chip goes on with the write or the erase until the reset line ends it | See the next table |

Points 7 and 8 have only the first way, because nothing is written there. Point 3 only reads, so it has the first two.

An erase takes 20 ms, and a write less than 1 ms. So the test makes a write longer: it splits it into small ones that store one bit more each time. The end then leaves a write that is half done. What it meets in "over and over" depends on the point:

| Points | What the chip does | What the end meets |
|---|---|---|
| 1, 5 | It erases, writes a few old bytes back, and erases again | The erase, almost always |
| 4, 6, and 2 at the start of a sector | It erases the sector and then writes for 0.2 s, again and again | The half-done write, about nine times in ten. **Else the erase before it, which a real update does not have there** |
| 9, 10, 11, and 2 elsewhere | It writes once, and slowly, because the rest of the sector is in use | The half-done write. **But most of the small writes store what is there already, so a bit seldom changes at that very moment** |
| 3, only in `pull` | It reads the start of the image again and again | A read. Nothing is written |

"Nine times in ten" is worked out from the times above. At points 4 and 6, the chip measures its own round, and the script prints it and fails if the erase takes more than a quarter.

In all of these, a small write is not the whole write of a real update, which stores all its bytes at once. After each end, the version that fits the point has to start, in the right state, and the settings must not be damaged. Then the same update has to go through, and the new version is read from flash and compared with its release. If the write was over before the watchdog came, the script says `missed`, checks what is left all the same, and tries again with half the time.

`pull` does the same with real power, at the points that no real cut has met for sure: 3, 4, 5, 6, 9, 10 and 11. That is **7 pulls**, about a minute each. A list such as `4,5,6` after the command takes others. At the end, it says what each cut meets. **At 3 that is no write, and at 9, 10 and 11 seldom a bit that changes.** So these 7 pulls do not show a cut in the middle of each real write. They [passed on the ESP32](../../../../../benchmarks/power-pulls-at-points-esp32.txt) in `micro`.

1. Hold the USB cable at the board. Nothing else may give it power. Lines for you start with `>>>`.
2. Wait for `PULL THE CABLE NOW`. There is no countdown. The device waits, or goes on until you pull.
3. Pull within 50 seconds. After a minute, the device stops, to spare the flash. A later pull does not count, and is asked for again.
4. Plug it in again when the script says so, and leave it in until the next message.

At point 5, one minute is about 3,000 erases of one sector, which lasts for about 100,000. At 4 and 6 it is about 300. The script ends as `cuts` does, with exit code 0, 1, or 3 if a point was not met.

`points` prints a `SEED`. The same one gives the same waits and places again, also for a list of points. Which operation the reset meets in the flash chip still differs from run to run.

Both run with `emulator` too, and `NO_PERSON=1` works for `pull` on the board. That tests only the scripts. In the emulator, an erase takes no time, so it skips the resets in the middle of one.

### Updates and the power service

```bash
scripts/update_test.sh board power
```

`examples/esp32/update-power` takes updates and asks the [power service](../sdk/power.md) first. The script needs nobody and no wires. No battery may be connected. Each update makes another kind of device out of the board:

1. On mains, it takes the update.
2. On a battery with a made-up voltage, the voltage falls in the middle. The device takes no more parts, and goes on after 10 seconds of enough voltage. It falls again after the last part, and the restart waits in the same way.
3. On a battery that is not there, asked only before the restart: the new version is there, and the device does not restart by itself. A reset starts it.
4. The same, asked from the start on: the device refuses with "too little power", no part is sent, and the other slot stays as it is.

It takes about 3 minutes on a quiet computer with `emulator` in place of `board`.

## In the emulator

```bash
scripts/setup.sh emulator
scripts/emulator.sh kernel-test 60 "kernel tests done"
```

`kernel-test` has a list of its checks. It fails if one of them does not come, or comes twice.

A test that cannot work there prints `skip` with the reason, and never counts as passed. The script also fails if a program writes behind the flash of its profile, or crashes as described above. A result from the emulator says nothing about the hardware.

## These pages

The documentation is in `apps/docs`. Its [README](../../../README.md) says how to run it and how to write a page.
