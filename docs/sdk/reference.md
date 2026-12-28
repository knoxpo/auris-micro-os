# All names

A program starts with a line such as `use auris::{Duration, Priority, Stack, Thread, ThreadCx, println};`. This is what each of these names is, and all others. Choose one for its calls and an example.

New to them? [Hello, line by line](/docs/sdk/hello.md) explains the first five with pictures.

## Macros and constants

| Name | What it is |
|---|---|
| [`app!`](/docs/sdk/reference/macros.md#app) | Names the threads of the program. |
| [`board!`](/docs/sdk/reference/macros.md#board) | Makes the module `board` from the board file of the project. |
| [`MAX_APP_THREADS`](/docs/sdk/reference/macros.md#maxappthreads) | The most threads that `app!` takes. |
| [`println!`](/docs/sdk/reference/macros.md#println) | Prints one line on the serial port, at 115200 baud. |

## Threads, time and working together

| Name | What it is |
|---|---|
| [`Deadline`](/docs/kernel/reference/time.md#deadline) | How long a call may block. |
| [`Duration`](/docs/kernel/reference/time.md#duration) | A length of time, counted in whole microseconds. |
| [`EventFlags`](/docs/kernel/reference/messages.md#eventflags) | 32 flags that threads can wait for. |
| [`Full`](/docs/kernel/reference/messages.md#full) | The queue was full. |
| [`info`](/docs/kernel/reference/context.md#info) | Describes the thread in slot `index`, or `None` if the slot is free. |
| [`Instant`](/docs/kernel/reference/time.md#instant) | A point in time, counted in microseconds since the start of the chip. |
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
| [`AnalogError`](/docs/drivers/reference/devices.md#analogerror) | Why there is no voltage. |
| [`AnalogPin`](/docs/drivers/reference/devices.md#analogpin) | A pin that measures voltages. |
| [`Button`](/docs/drivers/reference/devices.md#button) | Reports when it is pressed, held for long, and let go. |
| [`ButtonEvent`](/docs/drivers/reference/devices.md#buttonevent) | What a button reports. |
| [`Distance`](/docs/drivers/reference/devices.md#distance) | What the sensor measured. |
| [`DistanceError`](/docs/drivers/reference/devices.md#distanceerror) | Why there is no distance. |
| [`DistanceSensor`](/docs/drivers/reference/devices.md#distancesensor) | Measures how far away something is. |
| [`I2cBus`](/docs/drivers/reference/devices.md#i2cbus) | A bus for any number of devices and threads. |
| [`I2cDevice`](/docs/drivers/reference/devices.md#i2cdevice) | A device on a bus, for a driver that the program brings. |
| [`I2cError`](/docs/drivers/reference/devices.md#i2cerror) | Why a transfer on a bus failed. |
| [`Indicator`](/docs/drivers/reference/devices.md#indicator) | A light that stands for a pump or a valve on a test bench. |
| [`Input`](/docs/drivers/reference/devices.md#input) | A pin as an input. |
| [`Light`](/docs/drivers/reference/devices.md#light) | A light, on or off. |
| [`NoDistance`](/docs/drivers/reference/devices.md#nodistance) | Why the sensor measured and got no distance. |
| [`Output`](/docs/drivers/reference/devices.md#output) | A pin as an output. |
| [`Pull`](/docs/drivers/reference/devices.md#pull) | A weak resistor inside the chip, up or down, or none. |
| [`Reading`](/docs/drivers/reference/devices.md#reading) | What a sensor measured, and when it was done. |
| [`ThreadBus`](/docs/drivers/reference/devices.md#threadbus) | A `I2cBus` in one thread. |
| [`Voltage`](/docs/drivers/reference/devices.md#voltage) | A voltage, and not how full a battery is. |
| [`VoltageInput`](/docs/drivers/reference/devices.md#voltageinput) | A voltage, such as that of a battery, on the pin itself or behind two resistors. |
