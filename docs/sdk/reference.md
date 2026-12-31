# All names

A program starts with a line such as `use auris::{Duration, ThreadCx, println};`. This is what each of these names is, and all others. Choose one for its calls and an example.

New to them? [Hello, line by line](/docs/sdk/hello.md) explains these, and the decorator `#[auris::main]`, with pictures.

## Decorators, macros and constants

| Name | What it is |
|---|---|
| [`#[auris::command]`](/docs/sdk/reference/decorators.md#auriscommand) | Makes a function a command, which somebody can run on the device with `auris shell` or in a serial terminal. |
| [`#[auris::kept]`](/docs/sdk/reference/sleep.md#auriskept) | Puts a static with the type `sleep::Kept` into the memory that deep sleep leaves on. |
| [`#[auris::main]`](/docs/sdk/reference/decorators.md#aurismain) | Makes a function the first thread of the program. |
| [`#[auris::task]`](/docs/sdk/reference/decorators.md#auristask) | Makes an `async fn` a task, which an async `main` or `run_tasks` spawns. |
| [`#[auris::thread]`](/docs/sdk/reference/decorators.md#auristhread) | Makes a function a thread, with the name of the function. |
| [`app!`](/docs/sdk/reference/macros.md#app) | Names the threads of a program that does not use `#[auris::main]`. |
| [`Awake`](/docs/sdk/reference/sleep.md#awake) | Keeps the device awake as long as it exists. |
| [`BadZone`](/docs/sdk/reference/clock.md#badzone) | Why this is no time zone. |
| [`before`](/docs/sdk/reference/sleep.md#before) | Calls `work` before each deep sleep, before `off`, and before the long light sleep after a time without use. |
| [`bench::done`](/docs/sdk/reference/test.md#benchdone) | Ends the measurement: switches the outputs off, says so and waits. |
| [`bench::run`](/docs/sdk/reference/test.md#benchrun) | Calls `sample` this many times, and prints one line with the median, the time that 99% stay below, and the longest. |
| [`board!`](/docs/sdk/reference/macros.md#board) | Makes the module `board` from the board file of the project. |
| [`Buttons`](/docs/sdk/reference/sleep.md#buttons) | Some of the buttons that can wake the device. |
| [`Change`](/docs/sdk/reference/clock.md#change) | What a reading changed. |
| [`Check`](/docs/sdk/reference/device-health.md#check) | A name for the record, and whether that part of the program works. |
| [`CheckIn`](/docs/sdk/reference/device-health.md#checkin) | The sign of life of one thread. |
| [`clock::at`](/docs/sdk/reference/clock.md#clockat) | The time at another moment since this start, also one before the time was set. |
| [`clock::changed`](/docs/sdk/reference/clock.md#clockchanged) | The last jump, if there was one since the last question. |
| [`clock::local`](/docs/sdk/reference/clock.md#clocklocal) | What a clock on the wall shows now. |
| [`clock::now`](/docs/sdk/reference/clock.md#clocknow) | The time now. |
| [`clock::offer`](/docs/sdk/reference/clock.md#clockoffer) | Offers the time to the device. |
| [`clock::over_cable`](/docs/sdk/reference/clock.md#clockovercable) | Takes the time from `auris` on the other end of the cable, for a program without the shell. |
| [`clock::Reading`](/docs/sdk/reference/clock.md#clockreading) | What a source says. |
| [`clock::set_zone`](/docs/sdk/reference/clock.md#clocksetzone) | Sets another time zone, until the next start. |
| [`clock::STACK`](/docs/sdk/reference/clock.md#clockstack) | The stack that the thread of `over_cable` needs. |
| [`clock::state`](/docs/sdk/reference/clock.md#clockstate) | Who set the time, and how far off it can be. |
| [`clock::State`](/docs/sdk/reference/clock.md#clockstate-1) | How good the time is now. |
| [`clock::zone`](/docs/sdk/reference/clock.md#clockzone) | The time zone, from `auris.toml` or `set_zone`. |
| [`crash_record`](/docs/sdk/reference/device-health.md#crashrecord-1) | Reads a crash record from flash. |
| [`CrashKind`](/docs/sdk/reference/device-health.md#crashkind) | Why the device was reset. |
| [`CrashRecord`](/docs/sdk/reference/device-health.md#crashrecord) | What is known about one crash. |
| [`debug!`](/docs/sdk/reference/log.md#debug) | Logs details for whoever looks for a mistake. |
| [`deep`](/docs/sdk/reference/sleep.md#deep) | Sends the device to deep sleep, until a time or a button wakes it. |
| [`error!`](/docs/sdk/reference/log.md#error) | Logs that something does not work. |
| [`info!`](/docs/sdk/reference/log.md#info) | Logs what the program does. |
| [`Jump`](/docs/sdk/reference/clock.md#jump) | The time was set to another one. |
| [`Keep`](/docs/sdk/reference/sleep.md#keep) | A value that means the same after a new start. |
| [`Kept`](/docs/sdk/reference/sleep.md#kept) | A value that survives deep sleep and a restart, for a static with `#[auris::kept]`. |
| [`Level`](/docs/sdk/reference/power.md#level) | Whether a battery has enough, from the limits in `auris.toml`. |
| [`Local`](/docs/sdk/reference/clock.md#local) | What a clock and a calendar on the wall show. |
| [`log::Level`](/docs/sdk/reference/log.md#loglevel) | How important a message is. |
| [`log::over_cable`](/docs/sdk/reference/log.md#logovercable) | Sends the messages of the whole program over the cable, for `auris monitor`. |
| [`log::STACK`](/docs/sdk/reference/log.md#logstack) | The stack that the thread of `over_cable` needs. |
| [`Loggable`](/docs/sdk/reference/log.md#loggable) | What can be a value of a log message. |
| [`MAX_APP_THREADS`](/docs/sdk/reference/macros.md#maxappthreads) | The most threads that `app!` takes. |
| [`missed`](/docs/sdk/reference/sleep.md#missed) | How many steps of `wake_every` passed before the last sleep, because the device was still awake, and how many times of `wake_at` ran together with another one. |
| [`now`](/docs/sdk/reference/sleep.md#now) | The same as `deep`. |
| [`off`](/docs/sdk/reference/sleep.md#off) | Switches the device off, for storage and transport. |
| [`Out`](/docs/sdk/reference/shell.md#out) | Takes what a command prints, with `write!` and `writeln!`. |
| [`over_cable`](/docs/sdk/reference/shell.md#overcable) | Answers commands that come over the cable, from a program on the computer or from a person at a serial terminal, who presses Enter first. |
| [`PowerBattery`](/docs/sdk/reference/power.md#powerbattery) | The service for `source = "battery"`. |
| [`println!`](/docs/sdk/reference/macros.md#println) | Prints one line on the serial port, at 115200 baud. |
| [`Refused`](/docs/sdk/reference/clock.md#refused) | Why a reading does not count. |
| [`run_tasks`](/docs/sdk/reference/decorators.md#runtasks) | Runs async tasks in this thread for good. |
| [`set_after`](/docs/sdk/reference/sleep.md#setafter) | Changes `after`: the device sleeps by itself when nothing used it for this long, from 10 seconds to 24 hours. |
| [`set_level`](/docs/sdk/reference/log.md#setlevel) | Chooses the least important messages that are sent. |
| [`set_off`](/docs/sdk/reference/sleep.md#setoff) | Changes `off_at` and `on_at`, until the next start, as `set_after` does. |
| [`set_wake_at`](/docs/sdk/reference/sleep.md#setwakeat) | Changes `wake_at`, until the next start, as `set_after` does. |
| [`shell::Access`](/docs/sdk/reference/shell.md#shellaccess) | Who the shell belongs to. |
| [`shell::App`](/docs/sdk/reference/shell.md#shellapp-1) | The commands of one app. |
| [`shell::app!`](/docs/sdk/reference/shell.md#shellapp) | Makes the `App` of one app, with its name and its commands. |
| [`shell::apps!`](/docs/sdk/reference/shell.md#shellapps) | Names the apps of a program, each with its `App`: `shell::apps![lights::SHELL, heater::SHELL]`. |
| [`shell::Commands`](/docs/sdk/reference/shell.md#shellcommands-1) | All commands that a program brings. |
| [`shell::commands!`](/docs/sdk/reference/shell.md#shellcommands) | Names the commands of a program that is a single app: `shell::commands![level, scene]`. |
| [`shell::Error`](/docs/sdk/reference/shell.md#shellerror) | Why a command did not work. |
| [`shell::println!`](/docs/sdk/reference/shell.md#shellprintln) | Prints one line on the serial port with the name of the app in front, such as `lights: it is dark`. |
| [`shell::Result`](/docs/sdk/reference/shell.md#shellresult) | What a command returns. |
| [`Source`](/docs/sdk/reference/clock.md#source) | Who brings the time. |
| [`Spawner`](/docs/sdk/reference/decorators.md#spawner) | Starts async tasks. |
| [`STACK`](/docs/sdk/reference/shell.md#stack) | The stack that the thread of `over_cable` needs: 6 KiB in a development build. |
| [`StackUse`](/docs/sdk/reference/device-health.md#stackuse) | The most that a stack ever held, in bytes. |
| [`stay_awake`](/docs/sdk/reference/sleep.md#stayawake) | Keeps the device awake until the result goes away, also if the function returns early. |
| [`StaysAwake`](/docs/sdk/reference/sleep.md#staysawake) | Why the device stays awake. |
| [`Supervisor`](/docs/sdk/reference/device-health.md#supervisor) | What to watch. |
| [`Supply`](/docs/sdk/reference/power.md#supply) | Where the power comes from, and what is known about it. |
| [`test::check`](/docs/sdk/reference/test.md#testcheck) | One check, which passes if `good` is true. |
| [`test::done`](/docs/sdk/reference/test.md#testdone) | Ends the test: switches the outputs off, prints the counts and waits. |
| [`test::skip`](/docs/sdk/reference/test.md#testskip) | A check that cannot run here. |
| [`TimeOfDay`](/docs/sdk/reference/clock.md#timeofday) | A time on the clock of the wall, such as 22:00. |
| [`used`](/docs/sdk/reference/sleep.md#used) | Somebody uses the device, so the time of `after` begins anew. |
| [`Utc`](/docs/sdk/reference/clock.md#utc) | A moment, in milliseconds since the start of 1970, without a time zone. |
| [`Wake`](/docs/sdk/reference/sleep.md#wake) | Why the device woke up. |
| [`wake_in`](/docs/sdk/reference/sleep.md#wakein) | Wakes the device this long after it falls asleep, for the next sleep only. |
| [`warn!`](/docs/sdk/reference/log.md#warn) | Logs that something may stop working. |
| [`Weekday`](/docs/sdk/reference/clock.md#weekday) | A day of the week. |
| [`woken`](/docs/sdk/reference/sleep.md#woken) | Why this start of the program is a wake-up. |
| [`WrongSetting`](/docs/sdk/reference/sleep.md#wrongsetting) | Why a setting of sleep was not taken. |
| [`Zone`](/docs/sdk/reference/clock.md#zone) | How far a place is from UTC, and when its summer time begins and ends. |

## Threads, time and working together

| Name | What it is |
|---|---|
| [`Deadline`](/docs/kernel/reference/time.md#deadline) | How long a call may block. |
| [`Duration`](/docs/kernel/reference/time.md#duration) | A length of time, counted in whole microseconds. |
| [`EventFlags`](/docs/kernel/reference/messages.md#eventflags) | 32 flags that threads can wait for. |
| [`find`](/docs/kernel/reference/threads.md#find) | The thread with this number, as for `info`, if it is one of `threads`. |
| [`Full`](/docs/kernel/reference/messages.md#full) | The queue was full. |
| [`info`](/docs/kernel/reference/context.md#info) | Describes the thread in slot `index`, or `None` if the slot is free. |
| [`Instant`](/docs/kernel/reference/time.md#instant) | A point in time, counted in microseconds since the start of the chip. |
| [`is_alone`](/docs/kernel/reference/threads.md#isalone) | Whether every other thread waits for something. |
| [`IsrCx`](/docs/kernel/reference/context.md#isrcx) | Proof of running in an interrupt handler. |
| [`MAX_THREADS`](/docs/kernel/reference/threads.md#maxthreads) | The most threads that can exist at a time, the idle thread included. |
| [`Mutex`](/docs/kernel/reference/locks.md#mutex) | Protects data that threads share. |
| [`MutexGuard`](/docs/kernel/reference/locks.md#mutexguard) | Unlocks the mutex when dropped. |
| [`NoRoom`](/docs/kernel/reference/threads.md#noroom) | All thread slots are in use. |
| [`Priority`](/docs/kernel/reference/threads.md#priority) | How urgent a thread is: 1 to 31, and a higher number wins. |
| [`Queue`](/docs/kernel/reference/messages.md#queue) | A first-in, first-out queue with room for `N` items. |
| [`RecursiveMutex`](/docs/kernel/reference/locks.md#recursivemutex) | A mutex that its holder may lock again. |
| [`Semaphore`](/docs/kernel/reference/locks.md#semaphore) | A number of permits that threads can take, give back and wait for. |
| [`SLICE`](/docs/kernel/reference/threads.md#slice) | How long threads of equal priority run before taking turns. |
| [`spawn_raw`](/docs/kernel/reference/threads.md#spawnraw) | Adds a thread from raw parts. |
| [`Stack`](/docs/kernel/reference/threads.md#stack) | Memory for one thread's stack. |
| [`Thread`](/docs/kernel/reference/threads.md#thread) | A thread declared at build time. |
| [`ThreadCx`](/docs/kernel/reference/context.md#threadcx) | Proof of running in a thread. |
| [`ThreadId`](/docs/kernel/reference/context.md#threadid) | Names a thread. |
| [`ThreadInfo`](/docs/kernel/reference/context.md#threadinfo) | What a debugger or a report wants to know about a thread. |
| [`TimedOut`](/docs/kernel/reference/time.md#timedout) | The deadline passed first. |
| [`Wait`](/docs/kernel/reference/messages.md#wait) | Which bits a thread waits for. |

A few more names are [only in the kernel package](/docs/kernel/reference/system.md). Programs rarely need them.

## Devices

These are in `auris::wiring`.

| Name | What it is |
|---|---|
| [`AnalogError`](/docs/drivers/reference/devices/voltage.md#analogerror) | Why there is no voltage. |
| [`AnalogPin`](/docs/drivers/reference/devices/pins.md#analogpin) | A pin that measures voltages. |
| [`Button`](/docs/drivers/reference/devices/button.md#button) | Reports when it is pressed, held for long, and let go. |
| [`ButtonEvent`](/docs/drivers/reference/devices/button.md#buttonevent) | What a button reports. |
| [`device::Clock`](/docs/drivers/reference/device-classes/for-drivers.md#deviceclock) | Says what time it is. |
| [`device::Error`](/docs/drivers/reference/device-classes.md#deviceerror) | Why a device did not do what it was told. |
| [`device::InThread`](/docs/drivers/reference/device-classes/for-drivers.md#deviceinthread) | Makes a bus or a clock that puts the thread to sleep fit a driver, which is async. |
| [`device::Quality`](/docs/drivers/reference/device-classes.md#devicequality) | How far a value can be trusted. |
| [`device::Reading`](/docs/drivers/reference/device-classes.md#devicereading) | What a sensor measured. |
| [`device::Reason`](/docs/drivers/reference/device-classes.md#devicereason) | Why a part measured and got no value. |
| [`device::Time`](/docs/drivers/reference/device-classes.md#devicetime) | Microseconds since the start of the chip. |
| [`device::wait`](/docs/drivers/reference/device-classes.md#devicewait) | Calls a device from a thread, such as `wait(lamp.turn(true))`. |
| [`Distance`](/docs/drivers/reference/devices/distance.md#distance) | What the sensor measured. |
| [`DistanceError`](/docs/drivers/reference/devices/distance.md#distanceerror) | Why there is no distance. |
| [`DistanceSensor`](/docs/drivers/reference/devices/distance.md#distancesensor) | Measures how far away something is. |
| [`I2cBus`](/docs/drivers/reference/devices/i2c.md#i2cbus) | A bus for any number of devices and threads. |
| [`I2cDevice`](/docs/drivers/reference/devices/i2c.md#i2cdevice) | A device on a bus, for a driver that the program brings. |
| [`I2cError`](/docs/drivers/reference/devices/i2c.md#i2cerror) | Why a transfer on a bus failed. |
| [`Input`](/docs/drivers/reference/devices/pins.md#input) | A pin as an input. |
| [`Light`](/docs/drivers/reference/devices/light.md#light) | A light, on or off. |
| [`light_sensor::v1::ContinuousLight`](/docs/drivers/reference/device-classes/light-sensor.md#lightsensorv1continuouslight) | `sensor.light.continuous.v1`: measures light again and again. |
| [`light_sensor::v1::Illuminance`](/docs/drivers/reference/device-classes/light-sensor.md#lightsensorv1illuminance) | How much light falls on the sensor. |
| [`light_sensor::v1::LightLimits`](/docs/drivers/reference/device-classes/light-sensor.md#lightsensorv1lightlimits) | What a light sensor can measure, with the settings that it has. |
| [`light_sensor::v1::LightSensor`](/docs/drivers/reference/device-classes/light-sensor.md#lightsensorv1lightsensor) | `sensor.light.v1`: measures light. |
| [`light::v1::AsOne`](/docs/drivers/reference/device-classes/light.md#lightv1asone) | A whole strip or bank as one light, for a program that knows only a single one. |
| [`light::v1::Brightness`](/docs/drivers/reference/device-classes/light.md#lightv1brightness) | How much light comes out, and not what the eye sees: half of it looks much brighter than half. |
| [`light::v1::Color`](/docs/drivers/reference/device-classes/light.md#lightv1color) | `light.color.v1`: a light with a colour. |
| [`light::v1::Dim`](/docs/drivers/reference/device-classes/light.md#lightv1dim) | `light.dim.v1`: a light with a brightness. |
| [`light::v1::Light`](/docs/drivers/reference/device-classes/light.md#lightv1light) | `light.v1`: a light, on or off. |
| [`light::v1::Lights`](/docs/drivers/reference/device-classes/light.md#lightv1lights) | `light.strip.v1` with the value `Rgb`, and `light.bank.v1` with `Brightness`: many lights in a row. |
| [`light::v1::LightValue`](/docs/drivers/reference/device-classes/for-drivers.md#lightv1lightvalue) | What one light of a strip or a bank can show: `Rgb` or `Brightness`. |
| [`light::v1::Rgb`](/docs/drivers/reference/device-classes/light.md#lightv1rgb) | How much of each colour, where 255 is all of it. |
| [`light::v1::Wanted`](/docs/drivers/reference/device-classes/for-drivers.md#lightv1wanted) | For a driver of one light: what the program wants, and what the light accepted. |
| [`LostInput`](/docs/drivers/reference/devices/uart.md#lostinput) | What is missing at one place of the input. |
| [`NoDistance`](/docs/drivers/reference/devices/distance.md#nodistance) | Why the sensor measured and got no distance. |
| [`OneWire`](/docs/drivers/reference/devices/one-wire.md#onewire) | A 1-Wire bus, for any number of devices and threads. |
| [`OneWireAddress`](/docs/drivers/reference/devices/one-wire.md#onewireaddress) | What the maker has burned into each device. |
| [`OneWireError`](/docs/drivers/reference/devices/one-wire.md#onewireerror) | Why something on a 1-Wire bus failed. |
| [`OneWireSearch`](/docs/drivers/reference/devices/one-wire.md#onewiresearch) | Finds the addresses of all devices, one with each `next`. |
| [`OneWireTrait`](/docs/drivers/reference/devices/one-wire.md#onewiretrait) | A 1-Wire bus on which this program is the master. |
| [`Output`](/docs/drivers/reference/devices/pins.md#output) | A pin as an output. |
| [`Parity`](/docs/drivers/reference/devices/uart.md#parity) | A bit after each byte that shows whether one of the others was damaged. |
| [`Pull`](/docs/drivers/reference/devices/pins.md#pull) | A weak resistor inside the chip, up or down, or none. |
| [`Pulse`](/docs/drivers/reference/devices/pulse.md#pulse) | How long a pin was high or low. |
| [`PulseError`](/docs/drivers/reference/devices/pulse.md#pulseerror) | Why there are no pulses. |
| [`PulseInput`](/docs/drivers/reference/devices/pulse.md#pulseinput) | Measures how long a pin is high and low. |
| [`PwmOutput`](/docs/drivers/reference/devices/pwm.md#pwmoutput) | An output that is on for a part of each period, such as for a fan, a servo or the brightness of a light. |
| [`Reading`](/docs/drivers/reference/devices.md#reading) | What a sensor measured, and when it was done. |
| [`SpiBus`](/docs/drivers/reference/devices/spi.md#spibus) | The lines that several devices share. |
| [`SpiDevice`](/docs/drivers/reference/devices/spi.md#spidevice) | A device on a bus, with its own chip select, speed and mode. |
| [`SpiError`](/docs/drivers/reference/devices/spi.md#spierror) | Why a transfer failed. |
| [`TaskBus`](/docs/drivers/reference/device-classes/for-drivers.md#taskbus) | The bus of a driver in an async task. |
| [`TaskClock`](/docs/drivers/reference/device-classes/for-drivers.md#taskclock) | The clock of a driver in an async task. |
| [`Temperature`](/docs/drivers/reference/devices/temperature.md#temperature) | What the sensor measured. |
| [`TemperatureError`](/docs/drivers/reference/devices/temperature.md#temperatureerror) | Why there is no temperature. |
| [`TemperatureSensor`](/docs/drivers/reference/devices/temperature.md#temperaturesensor) | The temperature sensor DS18B20. |
| [`ThreadBus`](/docs/drivers/reference/devices/i2c.md#threadbus) | A `I2cBus` in one thread. |
| [`ThreadClock`](/docs/drivers/reference/device-classes/for-drivers.md#threadclock) | The clock of a driver in a thread. |
| [`ThreadOneWire`](/docs/drivers/reference/devices/one-wire.md#threadonewire) | A `OneWireBus` while one thread has it. |
| [`ThreadSpi`](/docs/drivers/reference/devices/spi.md#threadspi) | A `SpiDevice` in one thread. |
| [`ThreadUart`](/docs/drivers/reference/devices/uart.md#threaduart) | A `Uart` in one thread, with the traits `Read` and `Write` of `embedded-io`. |
| [`Uart`](/docs/drivers/reference/devices/uart.md#uart) | A device on a serial line. |
| [`UartError`](/docs/drivers/reference/devices/uart.md#uarterror) | Why nothing, or not everything, was read or sent. |
| [`Voltage`](/docs/drivers/reference/devices/voltage.md#voltage) | A voltage, and not how full a battery is. |
| [`VoltageInput`](/docs/drivers/reference/devices/voltage.md#voltageinput) | A voltage, such as that of a battery, on the pin itself or behind two resistors. |
| [`Wave`](/docs/drivers/reference/devices/pulse.md#wave) | A signal that repeats, such as that of PWM. |
