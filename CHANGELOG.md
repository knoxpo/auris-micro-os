# Changelog

What is new in each version of Auris Micro OS. The system and the `auris` command share one version. Below 1.0, any version can change names, commands and file formats. Each change that breaks an existing project is listed under **Breaking changes**.

A version such as `0.1.0-preview.1` is a preview. It is for trying out, and comes only to those who ask for it.

## Unreleased

### Connect

- A first try of the messages between a device and an app, in `crates/protocol`, and a tool that makes them in Rust and Dart from one schema. The format can still change. [How it works](docs/connect-messages.md)
- In the same package: state that two phones can follow over breaks, telemetry that drops the oldest reading, and leases that say which phone may steer. A phone cannot renew its lease once another phone has asked for it, so two phones take turns. Tested on a computer, with a simulation of 200 disconnects.
- `Shared` in `auris::connect` gives the state and the leases to all phones of a program with pairing. It answers `Sync`, `Take` and `Release`, sends each change, and says when a program has to switch an output off. It was tested with 200 disconnects and simulated phones, on a computer, in the emulator and on the ESP32 without the radio, and never with a real phone. See [how to use it](docs/connect-messages.md#state-and-leases-over-bluetooth).
- These messages over Bluetooth, with the feature `connect` of the `auris` package, for two phones at once. A phone that stays silent is disconnected: after 30 seconds without encryption, 5 without Hello and 60 without a proof. A phone that has not subscribed to the replies gets the Bluetooth error 0xFD, and its Hello is not used up. It was tested on a computer with simulated phones. In the emulator and [on the ESP32](benchmarks/connect-test-esp32.txt), one simulated phone has used it, without the radio. See [the messages over Bluetooth](docs/connect-messages.md#over-bluetooth).
- Pairing with the code on the label, for programs with `auris::connect`: the first phone becomes the owner, others become users, and each comes back with a key of its own. After the proof every message is sealed, and a phone can do only what its role allows. The long calculation and the writes to flash run in a thread of their own, so Bluetooth and the other phone go on. `Connect::session` now needs a `Desk`, and `NoKey::Taken` has a name for the place and also the new key. It was tested with simulated phones, on a computer, in the emulator and on the ESP32 without the radio. **It has not run with a real phone, there is no app for it, and no outside expert has reviewed it, so do not rely on it.** If the connection or the power breaks just before the end of the very first pairing, the app comes back with its key. The device sends its ID one message earlier for that, which was agreed on 29 December 2026. `Pairing::open` takes the ID now, and an app has to store it with its key [before its last message](proposals/connect-pairing.md#a-first-pairing-that-breaks-off). See [how the parts work together](proposals/connect-pairing.md#step-7-all-parts-together).
- A test tool with which a Mac plays the phone for the example `connect`: `scripts/mac_phone_test.sh`. It was tested with a stand-in for the radio and the board. All seven parts passed over Bluetooth on 31 December 2026, with one Mac and one ESP32. See [a Mac plays the phone](docs/mac-as-phone.md).
- The check of the code on the label of a device, in `crates/pairing`, with SPAKE2+ of RFC 9383. The device never has the code itself, counts each try before it answers, and waits at most 5 minutes after wrong codes. **No outside expert has reviewed it, so do not rely on it.** It was tested on a computer, in the emulator and, with a simulated phone and without the radio, [on the ESP32](benchmarks/connect-test-esp32.txt). Not with a real phone. See [what it does and what is missing](proposals/connect-pairing.md#step-4-the-check-of-the-label-code).
- The proof of a phone that comes back, in `crates/pairing`: phone and device show each other that they have the key from their first pairing. With it, a phone that has forgotten the device in its Bluetooth settings can get new Bluetooth keys without the label code. Somebody who relays that pairing can get his own Bluetooth keys stored instead, and then use values with `paired` without the button, but gets no role by that. It was tested on a computer, in the emulator and, with a simulated phone and without the radio, [on the ESP32](benchmarks/connect-test-esp32.txt). Not with a real phone. If somebody relayed the pairing of the owner, he cannot take over later with the label code: only the key of the owner's phone keeps that role. So an owner whose app was installed again and lost that key needs a factory reset. That was decided on 28 December 2026, with [three more points](proposals/connect-pairing.md#what-the-owner-has-decided) about new Bluetooth keys, sealing and the label code. No outside expert has reviewed it. See [the proof of a known phone](proposals/connect-pairing.md#the-proof-of-a-known-phone). It was tested [together with the label code](proposals/connect-pairing.md#both-proofs-together) too.

### Writing programs

- Decorators: `#[auris::main]` and `#[auris::thread]` above a function make it a thread, with its priority and its stack in the same line. `auris new` writes programs this way. `app!` stays, so programs that use it need no change. Programs with them [passed on the ESP32](benchmarks/decorators-esp32.txt). Completion in an editor was not tried yet. See [the auris package](apps/docs/content/docs/sdk/package.md#threads).
- Async tasks with the feature `async` of the `auris` package: `#[auris::task]`, an async `#[auris::main]`, `run_tasks`, and the packages of Embassy in tested versions. `async-test`, which uses the decorators, passed on the ESP32 too. See [async tasks](apps/docs/content/docs/kernel/async-tasks.md).
- Bluetooth with the feature `bluetooth` of the `auris` package. `#[bluetooth::device]` and `#[bluetooth::service]` above two structs say what a phone sees, and the program waits for phones, writes and pairing. Nobody can pair until the program allows it for a time. Pairing does not prove who the phone is. With the setting `remember`, a program can keep the keys of up to four phones, which then come back without pairing again. That was tested on a computer and, with a simulated phone, without the radio and without a restart, [on the ESP32](benchmarks/connect-test-esp32.txt). The thread needs a stack of 24 KiB. Phones can notice when a new version of the program has other values: each device has Service Changed and a hash of its layout. A phone that takes no packets does not keep the others waiting, and is disconnected after 4 seconds. A program can give up `next`, `accept` and `refuse` at any time, and the phone still gets its answer. Both were tested without a radio. An iPhone [paired with the example on the ESP32](benchmarks/bluetooth-iphone-7647d94.txt), twice in one run, after a repair for the stack. See [Bluetooth in your program](apps/docs/content/docs/connect/device.md).
- After an update of the program that changes the layout of the values, a phone with a stored key that had subscribed to Service Changed is told, once its connection is encrypted with that key. A stored key has 47 bytes for that, and programs with `remember` store it again when it differs. Tested only on a computer, with simulated phones. See [when you change the values](apps/docs/content/docs/connect/device.md#when-you-change-the-values).
- A program can measure its Bluetooth connections: `Phone::signal` says how strong the signal is, with the feature `bluetooth-signal`, `Phone::timing` and `Event::Timing` when phone and device meet, and `Phone::heard` when the phone was last heard. The `bluetooth` example prints them, to find out [why connections with an iPhone were lost](docs/lost-connections.md). Tested on a computer without a radio. It has not run with a phone yet.

### System

- A supervisor watches the threads of a program, and restarts the device if one hangs. `auris inspect crashes` shows what the last crashes left behind.
- The profiles `lite` and `nano`, for less flash. Nano has one slot, so it takes no updates by itself.
- The first step of the second core of the ESP32: a program can run one function there, without the kernel. It is in the package `auris-kernel-esp32`, with the feature `second-core`, and not in the `auris` package. Core 1 stands still while flash is written, stops at a crash and a restart, and is named in the crash record. It was tested in the emulator and on one board with chip revision 3.1. **It is not finished:** the supervisor does not watch core 1, and nobody has compared the registers with the reference manual. A repair for the fault 3.15 of the chip is built in. The fault never came in the tests, so the repair is not proven. See [the second core](apps/docs/content/docs/kernel/second-core.md).
- Fixed: in Espressif's emulator, a program could wait for ever if the time of a deadline passed just before the kernel set its alarm. The ESP32 itself raises such an alarm at once, so nothing changes there. [The numbers](benchmarks/clock-alarm-emulator.txt)
- Fixed: some deadlines more than about 292 years ahead stopped a program in Espressif's emulator. Everything from 142 years after the start on now means never, also on the ESP32.
- Fixed: the hardware watchdog sometimes did not restart a hanging device, if it was started again while it ran.

### Updates

- Signed updates over the USB cable: `auris ota key`, `auris ota sign` and `auris ota install`, with the feature `update` in the program. A new version runs on trial, and the device goes back if it does not work. See [updates over the cable](apps/docs/content/docs/ota/cable.md).
- `auris ota recover` writes a program to a device on which no slot holds a whole one.
- Signed start: with `auris start-key` and `auris flash --signed-start on`, the bootloader starts only programs that are signed with your key. It can be turned off again. It is not secure boot. It works on the ESP32 in the profile `micro`. See [signed start](apps/docs/content/docs/ota/signed-start.md).

### Licence

- Auris is now under the [Mozilla Public License 2.0](LICENSE), and no longer under MIT or Apache-2.0. Your own programs stay yours. Whoever changes files of Auris and gives or sells the result shares those files. The examples, and what `auris new` writes, stay under MIT or Apache-2.0. [What this means for you](LICENSING.md)

## 0.1.0-preview.1

Not released yet, unless it is on the [releases page](https://github.com/knoxpo/auris-micro-os/releases). The commands below work once it is there.

The first preview of Auris Micro OS, a small real-time operating system in Rust for the ESP32. Names, commands and file formats may change in the next version, without a way to convert a project. The [roadmap](docs/roadmap.md) says how each part was tested.

### Install

macOS on Apple silicon, and Linux on x64 and arm64:

```bash
curl -fsSL https://github.com/knoxpo/auris-micro-os/releases/download/v0.1.0-preview.1/install.sh | sh
```

Windows on x64, in PowerShell:

```powershell
irm https://github.com/knoxpo/auris-micro-os/releases/download/v0.1.0-preview.1/install.ps1 | iex
```

With npm: `npm install -g @auris-os/auris@preview`. The part `@preview` is needed.

Then `auris setup` gets the compiler for the ESP32, and `auris new` creates a project. [More about installing](docs/install.md)

### Kernel

- Threads with 31 priorities. A more urgent thread runs at once, and equal ones take turns of 10 ms.
- Sleeping and deadlines, with a clock in microseconds.
- Semaphores, mutexes with priority inheritance, queues, event flags and notifications.
- Work that an interrupt handler may not do, such as waiting, does not compile there.
- A watchdog, and a record of the last crash that survives a restart: a panic, a stack overflow or a hang.
- Measured on the ESP32: 4.0 µs for a thread switch, 5.2 µs from an interrupt to a waiting thread, each for 99 of 100 samples, and 3.3 KiB of memory without stacks. [The result](benchmarks/esp32-5b446970b735.txt)

### Bootloader

- Written for Auris. It has two slots, and checks every byte of a program before it starts it.
- A new version has to confirm itself. If it panics, or hangs completely, before that, the last good one comes back.

### Boards and drivers

- The ESP32, revision 3.0 or newer, on one core, with start-up code and chip drivers of its own.
- The Micro profile: a program of up to 704 KiB on a board with 4 MB of flash.
- Board files name the devices on a board. They are checked before a build, and a mistake in the wiring is refused with its line and its reason.
- A board module that hands the devices to the program by name.
- Drivers for buttons, lights, the distance sensor VL53L0X and a voltage. They are tested only without the real parts.
- `auris`, the one package that a program needs.

### Command line

- `auris setup` installs the compiler and tools for the ESP32, after it has shown what is missing.
- `auris new` creates a project, and asks for whatever is missing.
- `auris build` compiles the program and its bootloader, and reports what takes flash and memory.
- `auris flash` writes both to the board, and `auris monitor` shows the output, also on a full screen with search.
- `auris doctor` finds what is wrong with the tools, the project or the board, and says how to fix it.
- `auris completion` prints the script for the Tab key.
- An install script for macOS and Linux, one for Windows, and an npm package.

### Bluetooth

- An example in the repository, and only there. An iPhone paired with it and stayed connected for an hour. It stores no keys, and anyone near can pair with it.

### Documentation

- A [documentation site](https://auris.knoxpo.com/) with a quick start, guides, and the `auris` command, emulated in the browser.

### Known limits

- Your own project cannot use Bluetooth yet. The `auris` package has none.
- This version has only the Micro profile. It has no Lite and no Nano, no updates over the cable, and no stored settings.
- There is no Wi-Fi, no update by radio, and no use of the second core.
- If only one thread hangs, a new version still confirms itself, and the last good one does not come back.
- Programs for the ESP32 are not signed. The bootloader starts any undamaged one.
- Only one board has been used: an ESP32 DevKit V1 with chip revision 3.1, connected to a Mac.
- On Linux and Windows, `setup`, `new`, `build` and `doctor` ran on GitHub's computers, without a board. On Windows, `flash`, `monitor` and the questions have never been tried.
- The kernel has not finished its 24-hour test. The longest run so far was 30 minutes.
- There is nothing for Intel Macs, because Espressif has no ESP32 compiler for them, and nothing yet for Windows on ARM.
- The programs are not signed by Apple or Microsoft, so macOS or Windows may warn about a file that you downloaded with a browser.
