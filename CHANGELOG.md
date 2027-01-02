# Changelog

What is new in each version of Auris Micro OS. The system and the `auris` command share one version. Below 1.0, any version can change names, commands and file formats. Each change that breaks an existing project is listed under **Breaking changes**.

A version such as `0.1.0-preview.1` is a preview. It is for trying out, and comes only to those who ask for it.

## Unreleased

### Breaking changes

- The package `auris` is called `auris-os` now, because `auris` belongs to somebody else on crates.io. Programs still write `auris::`. In the `Cargo.toml` of a project, add the new name: `auris = { package = "auris-os", git = ... }`. Reports and `Cargo.lock` show the new name.

### Command line

- A release also goes to crates.io and GitHub Packages. `cargo install auris-cli` builds the command from source, and needs `--version` for a preview. `auris build` still takes Auris only from its Git tag. See [releasing](docs/releasing.md#which-crates).
- `auris setup` downloads the ESP32 compiler itself, and compares each archive with a checksum. Before, Espressif's `espup` did it without one. It is 52 MB less to download on a Mac, because Espressif's Clang is left out, which Auris does not use. Nothing changes in the settings of a Windows account any more. On Linux, it needs `xz`. See [auris setup](apps/docs/content/docs/cli/setup.md#what-to-know).

### The running device

- Files and folders, in flash or in RAM, with the same code: a table `[storage.<name>]` in `auris.toml` makes a volume, and `auris::storage!` gives it to the program. `auris build` writes the places in flash to `storage.lock`, which belongs in Git. Flash needs the profile Micro. It works in the emulator and on the ESP32. See [files](apps/docs/content/docs/sdk/storage.md).
- The shell can have commands for files: `ls`, `cat`, `write`, `cp`, `mv`, `rm`, `mkdir` and `space`. They reach the volumes that the program has mounted, and nothing else. They work in the emulator and on the ESP32. See [files](apps/docs/content/docs/sdk/storage.md#in-the-shell).
- `auris shell` has `cd` and `pwd` for the tree of names, and Tab completes the names there. The device gets whole paths, and a program needs nothing new for it. See [moving through the tree](apps/docs/content/docs/cli/shell.md#move-through-the-tree).
- The devices of the board file are in the tree of names, by their name and by their pin: `/dev/light` and `/dev/gpio/23`. `auris::tree!(board)` adds them. A board file can no longer name a device `gpio`. See [names of resources](docs/names.md).
- One tree of names in the shell, only to look at: `ls /`, `cat /sys/uptime`, `stat /boot/slot`. It has the system, the threads and the files of a program with volumes. `auris::tree!` makes it, and a program without it holds none of it. It works in the emulator and on the ESP32. See [the shell](apps/docs/content/docs/sdk/shell.md#the-tree-of-names).
- Settings with a name, a type and a default: `auris::settings!`, with the feature `settings`. Any thread reads and changes them, and the shell can have the commands `settings`, `get`, `set` and `unset`. They work in the emulator and on the ESP32, alone and beside updates. See [settings](apps/docs/content/docs/sdk/settings.md).
- `auris inspect power` shows the battery of a program with `[services.power]`: the last voltage, how old it is, and whether there is enough. It works in the emulator and on the ESP32, but no battery was connected yet. See [auris inspect power](apps/docs/content/docs/cli/power.md#the-battery).

- Kinds of devices for temperature, humidity, both at once, and distance. The sensors DS18B20 and VL53L0X of a board file have `in_thread` for a program that takes any sensor of their kind, and `measure` stays as it was. Only simulated: no real sensor was connected. See [kinds of devices](apps/docs/content/docs/drivers/device-classes.md#a-temperature-or-a-distance).
- The driver `auris-rgb-led`: a light with a colour on three PWM outputs, from the board file. Only simulated: no real light was connected. See [RGB light](apps/docs/content/docs/drivers/catalog/rgb-led.md).
- The driver `auris-ws2812`: a strip of LEDs on one wire, from the board file, each with its own colour or all as one light. A driver from a package can use the new connection `bit-output`. On the ESP32, the pulses for 300 LEDs were read back from the pin and were right, also beside the radio. No real strip was connected. See [LED strip WS2812](apps/docs/content/docs/drivers/catalog/ws2812.md).

### Documentation

- The page of [Auris OS](https://auris.knoxpo.com/os) still says that it is coming soon, and now shows the vision for its desktop, as a simulation on a laptop, a tablet or a phone. It starts on the one you have, and you can change it. Look around in it, or watch a demonstration.
- The site has a [roadmap](https://auris.knoxpo.com/roadmap): what is done, what is being built and what comes next, as a circuit that Auris travels along.
- The site has a page [about](https://auris.knoxpo.com/about) Auris: the vision, what the name means, how the plan follows from it, and how to take part.
- You can sponsor Auris through [GitHub Sponsors](https://github.com/sponsors/knoxpo), each month or once.
- On a phone, the footer of the site is a short list, and each part opens by itself. On the roadmap, Auris is clear to see on a phone and a tablet, and leads the light along the circuit.
- The footer of the site says what Auris is and who makes it. It links to the source, the email address and the accounts of Knoxpo, and has a choice of AI to ask about Auris.

## 0.1.0-preview.2

Released 1 January 2027.

### Install

macOS on Apple silicon, and Linux on x64 and arm64:

```bash
curl -fsSL https://github.com/knoxpo/auris-micro-os/releases/download/v0.1.0-preview.2/install.sh | sh
```

Windows on x64, in PowerShell:

```powershell
irm https://github.com/knoxpo/auris-micro-os/releases/download/v0.1.0-preview.2/install.ps1 | iex
```

With npm: `npm install -g @auris-os/auris@preview`. The part `@preview` is needed.

Then `auris setup` gets the compiler for the ESP32, and `auris new` creates a project. [More about installing](docs/install.md)

### Documentation

- The guides start with the install script, and need no copy of the repository. Work on Auris itself has [a page of its own](apps/docs/content/docs/contributing/setup.md).
- Each page of the documentation has a menu to copy it or view it as Markdown, and to ask Claude, ChatGPT, Grok, Gemini or Perplexity about it. "Ask AI" in the corner of the window has the same AIs.
- The parts of the system are tabs below the header of the documentation, also on a phone, where the menu of the site has a button of its own, and the header shows which page of the site is open. Cards and tables have a new form, and the logo moves when a pointer is on it. The home page opens with the logo, which draws itself and becomes the processor. A change between light and dark goes over the page as a circle from the theme button.
- Auris Drivers has guides to use, create and port a driver, in Rust or C, with a light sensor as the example. Each driver has a page on how to install, connect, configure and use it. The reference has a page for each device, kind and package, with the parameters and results of each call. See [drivers](apps/docs/content/docs/drivers/index.md).

### Command line

- `auris new` and `auris board init` no longer offer `esp32-bench`, which was only for the tests of Auris. A project that was made with it still builds, once its board file names `auris-gpio-led` in place of `auris-mock-indicator`.
- `auris driver new` starts a driver of your own from a template: a light, a light with a brightness, a light sensor, any other part on I2C or SPI, or code in C. The package has a pretended part, tests that pass, and a README that says how a project uses it. `auris driver test` runs the tests on your computer. No real part was tried with them. See [auris driver](apps/docs/content/docs/cli/driver.md).
- `auris test` runs the tests of a project, which are whole programs in `tests/`, on the board or with `--emulator` in Espressif's emulator. `auris bench` measures with those in `benches/` and stores the results in `benchmarks/`. New in the package `auris`: `test::check`, `test::skip`, `test::done`, `bench::run` and `bench::done`. A project that was made before needs `cargo:rustc-link-arg=` in `build.rs`, in place of `cargo:rustc-link-arg-bins=`. Both ran on the ESP32 from a Mac, and the tests also in the emulator. See [auris test](apps/docs/content/docs/cli/test.md).
- `auris setup emulator` installs Espressif's emulator, on a Mac with Apple silicon.
- `auris flash` waits while another `auris` has the board on that port, and says who.
- On Linux, `auris` lets go of the port when it ends, also if another program had the port open before. Until then, the port stayed locked.
- `auris build` makes the same program from the same source and `Cargo.lock`, whatever folder it is in. [How this is checked](docs/same-image.md)
- A package can say in its `Cargo.toml` what kind it is, which chips and profiles it supports, and what a driver needs. `auris build` refuses one that does not fit the project. See [packages](docs/packages.md).
- If a driver was made for another version of the driver interface, `auris build` says so first, and not that a setting is unknown.
- A program with a board file can list `board::pins` in its shell, which shows each pin by its name in the board file, how it is set up and its level. It changes none. See [the shell](apps/docs/content/docs/sdk/shell.md#the-pins-of-the-board-file).
- `auris inspect tasks` shows the threads of the running program and how deep their stacks went. With the new feature `task-times` of `auris`, also how much processor time each had. A program without it is the same to the byte. It ran in the emulator and on the ESP32. See [auris inspect tasks](apps/docs/content/docs/cli/tasks.md).
- `auris shell` types commands to the program that runs on the board, with history and Tab. `auris shell "threads"` runs one, for scripts. It says so if output got lost, or if nobody knows whether a command ran. A single command always ends, after 60 seconds or what `--timeout` says. With `--app`, it shows only one app of the program, and nobody types its name. It works on the ESP32. See [auris shell](apps/docs/content/docs/cli/shell.md).
- Marketplaces: `auris marketplace add owner/repo`, `list` and `remove` add package repositories of other people or your own, each with its own prefix of names. `auris add` takes a name from the marketplace that owns its prefix, else from crates.io, and writes its address as `registry-index`, so that plain `cargo` builds the project. **Breaking:** the registry `auris-private`, `--checkout`, `AURIS_CHECKOUT`, `~/auris-packages` and the file `prefix` are gone, and `publish` in a package names the marketplace, such as `["auris"]`. Tried only with folders on one Mac. See [auris marketplace](apps/docs/content/docs/cli/marketplace.md).
- `auris publish` puts a package into a marketplace, which is a Git repository of plain files. It checks and packs the package and makes one commit in your clone. It never pushes. See [auris publish](apps/docs/content/docs/cli/publish.md).
- `auris-device` can be published into the official marketplace, and drivers from there can depend on it. `auris new` and `auris add` write an entry in `Cargo.toml` so that a program has one copy of it, and `auris build` refuses a wrong tag or a second copy. `auris publish` compiles the call of a board file for a driver. Tried only with a registry that a test makes on one Mac. See [auris add](apps/docs/content/docs/cli/add.md#one-copy-of-auris-device).
- `auris add` adds a package to a project. Before that, it shows every package that comes along, where it is from, and which ones run code on your computer when they are built. Nothing of them runs and the project does not change before you say yes. It takes packages from a marketplace, crates.io, Git or a folder. See [auris add](apps/docs/content/docs/cli/add.md).
- `auris build` refuses a package that has a name of a marketplace and comes from anywhere else, and one crate name from two places. It does so before anything is compiled or a build script runs. See [auris build](apps/docs/content/docs/cli/build.md#packages-that-it-refuses).
- `auris build` refuses a package from Git that has a name of a marketplace or of Auris, if another package brings it and the project does not name its address.
- `build_scripts = "refuse"` in `auris.toml` lets no package run code on your computer when `auris` builds the project, except for the project itself and what Auris brings. It counts only packages that this build compiles. `cargo build` and editors do not know this setting.
- `auris monitor` and `auris flash --monitor` show the first crash of a program that crashes right at its start. Before, they threw it away, because the program had restarted by then.
- `auris build` writes the texts of log messages to `target/auris/log`, one file for each build. `auris monitor` and `auris flash --monitor` find them by the build ID, or with `--log-texts`. They never take the texts of another build, and a changed text gives a new build ID.
- The build report lists the packages with C code. `auris build` refuses a package whose metadata does not say that it contains C, and says so if the C compiler is missing.
- `auris setup` never replaces a toolchain that is there. Before, it replaced another version with the name `esp`. Now each version of the ESP32 compiler has its own folder and its own name in rustup, together with its GCC.
- Several versions of the ESP32 compiler and of espflash work side by side. A project names its version, and one computer can choose another. `auris tools list`, `auris tools use` and `auris tools remove` show, choose and delete them. Each build and its report name what was used, and warn if this Auris was not tested with it. It was tried on one Mac, with copies of one compiler. See [versions of the tools](apps/docs/content/docs/cli/tools.md).
- `auris build` builds everything for the chip again if the compiler or its GCC has changed.
- `auris ota sign` writes a file `.tools.json` beside the release, which names the tools that made it.
- The install scripts also remove the compilers that `auris setup` installed, and no others.

### Boards and drivers

- **Breaking:** `auris-mock-indicator` and its type `Indicator` are no longer in Auris, because they were only for tests. Name `auris-gpio-led` in the board file instead, which gives a `Light`. A `Light` does not go off when the program drops it, so switch it off first.
- PWM outputs, with `auris-pwm` in the board file: a frequency from 10 Hz to 40 kHz, and the duty through `SetDutyCycle` of `embedded-hal`. They are off at the start, after a drop and after a panic. See [devices](apps/docs/content/docs/sdk/devices.md#pwm).
- Pulse inputs, with `auris-pulse-input`: `capture` measures each level of one signal, and `measure` the high time, low time and period of one that repeats. Lost levels are an error.
- 1-Wire buses, with a search for the devices on them, and `auris-ds18b20` for the temperature sensor DS18B20.
- PWM, pulse inputs and 1-Wire pass their tests on the computer, and on the ESP32 with nothing connected. No real part was tried.
- The pin of a PWM output is also pulled towards off. By the chip's design, this holds pins 0, 2, 4, 12 to 15, 25 to 27, 32 and 33 while the chip restarts after a panic. It was watched during a restart on pins 4 and 12 to 15 only. Other pins need a resistor. See [PWM](apps/docs/content/docs/sdk/devices.md#pwm).
- I2C: a byte that was read could be wrong while other drivers were busy. It is read in another way now.
- I2C: a second bus on a controller that is taken gives the error `InUse`. Before, the program panicked.
- UART, SPI, pulse inputs and 1-Wire were right [beside the radio](benchmarks/io-drivers-esp32.txt), on the ESP32 with nothing connected.
- A package can bring a driver in C, with a Rust adapter. See [drivers in C](docs/c-drivers.md), with an example for the temperature and humidity sensors SHT30, SHT31 and SHT35. It is tested only with a simulated sensor.
- `[services.power]` in `auris.toml` turns on the power service, on a battery or on mains. `board.power` measures the voltage, and `board::enough_power()` says whether there is enough for something like an update. It never shows a percentage. It starts on the ESP32, but no real battery was measured yet. See [power](docs/power.md).
- Serial lines: `[buses.uart1]` and `[buses.uart2]` in the board file, and `board.uart1.read`, `write` and `flush` in the program, each with a deadline. 300 to 921,600 baud, with or without parity, and one or two stop bits. Bytes that were lost or damaged are always reported, in their place. It is tested on the ESP32 with the two ports joined inside the chip, and not with a real device yet. See [serial lines](apps/docs/content/docs/drivers/serial-lines.md).
- SPI: a bus `spi2` or `spi3` in the board file, and any number of devices with `auris-spi-device`, each with its own chip select, speed and mode. Threads can share a bus. The program gets the `SpiDevice` trait of `embedded-hal`. It [passes its test on the ESP32](benchmarks/spi-esp32.txt) with nothing connected, and no real device was tried. See [devices](apps/docs/content/docs/sdk/devices.md#a-device-on-spi).
- One interface for each kind of device, in `auris::device`. A program for a light works with a light on a pin and with one on a PWM output. The new driver `auris-pwm-led` has a brightness. The traits for colours and strips are there, without a driver. All of it is only simulated, and can still change. See [kinds of devices](apps/docs/content/docs/drivers/device-classes.md).
- Drivers for two light sensors, `auris-bh1750` and `auris-veml7700`, both version 0.1.0 and `sensor.light.v1`. A board file names one of them, and the same program works with both. They are packages of their own in [examples/packages](docs/packages.md#two-light-sensors-that-stand-alone), and are not published yet. **Both are only simulated: no real sensor was connected.**
- A board file can name the driver of a package that the project has added, with its settings and options. `class` says which kind of device the place needs. `auris build` and `auris board check` refuse what does not fit, with the file, the line and the reason. The program gets the device with `in_thread`, `in_task` or `part_in_thread`. A driver has to be made for version 2 of the driver interface, with pins, PWM or I2C. It was only simulated. See [drivers for board files](docs/packages.md#drivers-for-board-files).
- Serial lines, SPI, PWM, pulse inputs, 1-Wire and I2C also work [all at once on the ESP32](benchmarks/io-drivers-esp32.txt), with nothing connected. No real device was ever connected to any of them.

### Writing programs

- Decorators: `#[auris::main]` and `#[auris::thread]` above a function make it a thread, with its priority and its stack in the same line. `auris new` writes programs this way. `app!` stays, so programs that use it need no change. Programs with them [passed on the ESP32](benchmarks/decorators-esp32.txt). Completion in an editor was not tried yet. See [the auris package](apps/docs/content/docs/sdk/package.md#threads).
- Async tasks with the feature `async` of the `auris` package: `#[auris::task]`, an async `#[auris::main]`, `run_tasks`, and the packages of Embassy in tested versions. `async-test`, which uses the decorators, passed on the ESP32 too. See [async tasks](apps/docs/content/docs/kernel/async-tasks.md).
- Deep sleep, with `[services.sleep]` in `auris.toml`. A device wakes every so often, once after some time, or by a button with `wake = true`, and learns why. `#[auris::kept]` keeps up to 4 KiB of data meanwhile. Outputs go off, or stay with `in_sleep = "keep"`. It stays awake while a new version is on trial, during an update, while flash is written, while a wake lock is held, and for 30 seconds after something came over the cable. It works on the ESP32, with [these results](benchmarks/sleep-esp32.txt). The current is not measured. See [deep sleep](apps/docs/content/docs/sdk/sleep.md).
- Light sleep, with `mode = "light"` in `[services.sleep]`. The device sleeps by itself while all threads wait, and the program stays as it is. The next deadline wakes it, a button on any pin, or something on the cable. `sleep::stay_awake` holds a wake lock with a name, and `auris inspect power` shows how much the device sleeps and what keeps it awake. It works on the ESP32. The current is not measured. See [light sleep](apps/docs/content/docs/sdk/light-sleep.md).
- The time of day, with `[services.clock]` in `auris.toml`. Whatever connects sets it, and nobody has to set a clock. The first source is the cable: `auris flash`, `auris monitor` and `auris shell` give the device the time of the computer by themselves, and `auris time set` does it too. Bluetooth and Wi-Fi will use the same call later. The time goes on through sleep, a restart and an update. After the power was gone it is unknown, never wrong. `auris time zone` prints the line for a time zone with its summer time. Threads and their waits do not notice any of it. No release takes the time from the cable without a signature: a signed shell does not ask for it, and `auris ota sign` refuses a program that does. It works on the ESP32. See [the time of day](apps/docs/content/docs/sdk/clock.md).
- `auris time set` sets the clock of a release with a signed shell. It finds the key as `auris shell` does and sends the time as a signed command, which the device takes once. The device refuses a time before 2026 or after 2099, and says how far off the time can be, with the way of the command counted in. A release without a signed shell still takes no time from the cable. Such a release has one more built-in command, `time`, so no command of a program can have that name. This works in the emulator, and nobody has run it on the ESP32 yet. See [auris time](apps/docs/content/docs/cli/time.md#a-release).
- Sleep by itself, with `after`, `wake_at`, `off_at`, `on_at` and `off_mode` in `[services.sleep]`. The device sleeps after a time without use, wakes at times of day, and goes off at night. Buttons, the cable and updates count as use, and `sleep::used()` says so for anything else. `sleep::before` runs a function before each sleep. A clock that is moved forward or back runs nothing twice. `auris inspect power` shows the last use and what comes next. `auris build` warns if nothing in the program sets the clock, if nothing ever sends the device to sleep, and of a zone such as `UTC+2`, which is behind UTC. It works on the ESP32. See [sleep by itself](apps/docs/content/docs/sdk/sleep-schedules.md).
- `timed_wake_is_use = false` in `[services.sleep]`. After a wake-up by time the device then sleeps again within 2 seconds, and not only after the whole `after`. A wake lock, a button or `sleep::used()` keeps it awake. Without the setting, nothing changes. It has run in the emulator, not on the ESP32.
- Sleep knows the drivers. A transfer over SPI or 1-Wire and a measurement of a pulse hold a wake lock with that name, as I2C does. A UART port that receives, and a PWM output with a duty above 0, keep the device out of light sleep. `auris inspect power` names them. A command of the shell keeps the device awake until it ends. Before deep sleep, the log sends what it still holds.
- A shell on the device, with the feature `shell`: `help`, `version`, `uptime`, `threads`, `crashes`, `power`, `restart` and `priority` answer over the cable while the program runs. In a development build, it is open to whoever has the cable, and `auris build` and `auris flash` say so. It works [on the ESP32](benchmarks/shell-esp32.txt). See [the shell](apps/docs/content/docs/sdk/shell.md).
- Release builds, with `auris build --release` and `auris flash --release`. `auris ota sign` and signed start always use one. No release has an open shell: `[services.shell]` in `auris.toml` leaves it out, or keeps it for the owner of a key, and `auris` asks once which. `auris shell` signs each command by itself then. The key is made with `auris ota key <name>-shell --id 2`, and is not the one for updates. `auris ota key` prints a line for each of the two places. `shell::Access::new` takes the name of the program and these keys, and does not compile with a name of more than 32 characters or an ID that comes twice. A session has one minute, and ends when `auris shell` does. **No outside expert has reviewed the code for signing in.** It works in the emulator, and in Micro [on the ESP32](benchmarks/shell-joined-esp32.txt). See [the shell in a release](apps/docs/content/docs/sdk/shell.md#in-a-release).
- Commands of your own for the shell: `#[auris::command]` above a function makes it one, with its arguments and its help. Several apps in one program can each bring their own, such as `lights level 40` and `heater level 25`. `shell::over_cable` and `update::with_shell` take them as one more argument. This works in the emulator and [on the ESP32](benchmarks/shell-joined-esp32.txt). The example is `examples/esp32/apps`. `shell::STACK` is 6 KiB in a development build, so that such a command has room.
- `auris inspect memory` and `auris explain` leave the result of the last build as it is.

- A compact log, with the feature `log`: `auris::log::error!`, `warn!`, `info!` and `debug!` send a number and the values, and `auris monitor` shows the text, with the time, the level, the file and the line. Logging never waits. A message that has no room is dropped, and `auris monitor` shows how many. An array, or a text that was made while the program runs, does not compile as a value. This is a first version of a [proposal](proposals/compact-log.md), so names can change. It works in the emulator and [on the ESP32](benchmarks/log-and-update-points-esp32.txt). See [the log](apps/docs/content/docs/sdk/log.md).

### System

- A supervisor watches the threads of a program, and restarts the device if one hangs. `auris inspect crashes` shows what the last crashes left behind.
- The profiles `lite` and `nano`, for less flash. Nano has one slot, so it takes no updates by itself.
- Fixed: after a restart by the watchdog of the clock part, `wake_every` went on from an old count of the slow clock, which had begun again. Now it begins anew. This was found in the manual and is not tried on a chip.
- Fixed: in Espressif's emulator, a program could wait for ever if the time of a deadline passed just before the kernel set its alarm. The ESP32 itself raises such an alarm at once, so nothing changes there. [The numbers](benchmarks/clock-alarm-emulator.txt)
- Fixed: some deadlines more than about 292 years ahead stopped a program in Espressif's emulator. Everything from 142 years after the start on now means never, also on the ESP32.
- Fixed: the hardware watchdog sometimes did not restart a hanging device, if it was started again while it ran.

### Updates

- Signed updates over the USB cable: `auris ota key`, `auris ota sign` and `auris ota install`, with the feature `update` in the program. A new version runs on trial, and the device goes back if it does not work. See [updates over the cable](apps/docs/content/docs/ota/cable.md).
- A program can ask the power service before an update, so that a device with a weak battery refuses it, or waits with the rest and with the restart. The example `update-power` shows it. It works in the emulator and [on the ESP32](benchmarks/log-and-update-points-esp32.txt), with a made-up voltage and no battery. See [power](apps/docs/content/docs/sdk/power.md#before-an-update).
- `auris ota recover` writes a program to a device on which no slot holds a whole one.
- Signed start: with `auris start-key` and `auris flash --signed-start on`, the bootloader starts only programs that are signed with your key. It can be turned off again. It is not secure boot. It works on the ESP32 in the profile `micro`. See [signed start](apps/docs/content/docs/ota/signed-start.md).

### Licence

- Auris is now under the [Mozilla Public License 2.0](LICENSE), and no longer under MIT or Apache-2.0. Your own programs stay yours. Whoever changes files of Auris and gives or sells the result shares those files. The examples, and what `auris new` writes, stay under MIT or Apache-2.0. [What this means for you](LICENSING.md)

### Known limits

- What is listed at [0.1.0-preview.1](CHANGELOG.md) is part of this version too.
- Your own project cannot use Bluetooth yet. The `auris` package has none.
- There is no Wi-Fi, and no update by radio.
- Only one board has been used: an ESP32 DevKit V1 with chip revision 3.1, connected to a Mac.
- On Linux and Windows, the command was tested on GitHub's computers, without a board. Nobody has tried `auris` with a real board there.
- The kernel has not finished its 24-hour test.
- There is nothing for Intel Macs, because Espressif has no ESP32 compiler for them, and nothing yet for Windows on ARM.
- The programs are not signed by Apple or Microsoft, so macOS or Windows may warn about a file that you downloaded with a browser.

## 0.1.0-preview.1

Released 1 January 2027.

It was built on 28 December 2026, and is not on npm. Take the newest version instead.

The first preview of Auris Micro OS, a small real-time operating system in Rust for the ESP32. Names, commands and file formats may change in the next version, without a way to convert a project. The [roadmap](docs/roadmap.md) says how each part was tested.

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
