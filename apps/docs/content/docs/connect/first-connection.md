---
description: Run the bluetooth example on the ESP32, then connect and pair with an iPhone.
branch: phase/6-connect
code:
  - examples/esp32/bluetooth/src/main.rs
  - examples/esp32/bluetooth/src/record.rs
  - examples/esp32/bluetooth/build.rs
  - scripts/run.sh
---

# Connect an iPhone

The `bluetooth` example is a device named **Auris** that a phone can see, connect to and pair with. It is a test, not a start for a product: see [the limits](#only-an-example).

## What you need

- A copy of the repository with its [tools](../contributing/setup.md), because the example is only there, and an [ESP32 board](../boards/espressif/esp32-devkit-v1/index.md)
- An iPhone with an app that shows Bluetooth LE services. The test used nRF Connect

## 1. Start the example

```bash
scripts/run.sh bluetooth 7200 "bluetooth: ok"
```

This overwrites the first 1 MiB of the flash, and shows the output for up to two hours. It ends earlier, once one connection has lasted an hour. When you see this line, go on:

```text
a phone can now see "Auris"
```

## 2. Connect and pair

```steps On the iPhone, in the app
# Scan, and look for Auris
# Connect | The board prints "connected"
# * Read the only characteristic | It is only given out encrypted, so the iPhone starts to pair
- Service: 6b2f0000-7f0a-4c39-9d3c-1f6a3d1c5e20
- Characteristic: 6b2f0001-7f0a-4c39-9d3c-1f6a3d1c5e20
# Allow the pairing | The board prints "paired"
# Subscribe to the characteristic | A new number comes every second
```

The value is the number of seconds since the start, in 4 bytes, the lowest one first.

## 3. Read the report

Every minute, the board prints how long the connection has lasted, how many were lost, how often pairing worked or failed, and how much memory and stack is in use. After an hour of one connection:

```text
bluetooth: ok, one connection has lasted 3600 s
```

[What was measured](measured.md) has the result of our run.

## If the connection is lost

Two connections with an iPhone were lost, after 95 seconds and after 51 minutes. We do not know why yet. So the board also prints the strength of the signal each minute, and at the end of each connection the last 60 values, when the phone was last heard, and how long the radio paused. [Lost connections](../../../../../docs/lost-connections.md) says what these lines mean, and has a short plan for tests with an iPhone.

## If pairing fails

Connect again. One attempt failed in our test too. We do not know why, nor whether it came from the iPhone or from a Mac near by. The next one, with the iPhone, worked.

The board forgets its keys. If the iPhone still has old ones, remove Auris in its Bluetooth settings first. We have not tested that step.

## If the board restarts when you pair

Some versions from 28 December 2026 can stop with `thread main has overrun its stack` when the iPhone starts to pair. The compiler had put a second copy of the Bluetooth host on the stack. This is [repaired](https://github.com/knoxpo/auris-micro-os/blob/main/benchmarks/bluetooth-stack-f0bba32.txt), and an iPhone [has paired with the repaired version](https://github.com/knoxpo/auris-micro-os/blob/main/benchmarks/bluetooth-iphone-7647d94.txt) on the ESP32. So use the newest version.

## If the iPhone says that the handle is invalid

A handle is the number of a value. An iPhone that knew an older version of this example showed this message in nRF Connect when it read the value. The reason was the layout that the iPhone remembered.

**Restart the iPhone**, then scan and connect again. After that, the iPhone [found the new layout by itself](https://github.com/knoxpo/auris-micro-os/blob/main/benchmarks/bluetooth-iphone-83756b6.txt). This was seen with one iPhone. Whether it is enough to turn Bluetooth off and on was not tried.

New versions tell phones that [the layout can change](device.md#when-you-change-the-values). That does not help an iPhone that remembers a version from before. It may read a wrong value then, without a message. It may also write, be told that it worked, and change nothing. That can happen with a value of 2 bytes whose handle was 11, because phones now subscribe to Service Changed there.

## Only an example

- **Anyone near can pair, at any time.** The connection is encrypted, but nothing proves who is at the other end.
- **It stores no keys.** The phone has to pair again on each connection. [Your program](device.md#let-a-phone-come-back) can store them.
- **One phone at a time.** [Your program](device.md#more-than-one-phone) can have more.
- It was tried with one iPhone and one Mac. There is no result with an Android phone. The example was written anew since then, on [`auris::bluetooth`](device.md), and an iPhone [has paired with that version too](https://github.com/knoxpo/auris-micro-os/blob/main/benchmarks/bluetooth-iphone-7647d94.txt). An hour of connection was only tried with the older one.

## How it is put together

```map Which package uses which. Choose one to see why
# * The auris package @ 0,0 | All that the example names
- TrouBLE: Services, advertising, pairing
- auris-async: Runs the tasks of the host in a thread
- auris-bluetooth: Gives the host a way to the radio driver
- auris-radio-esp32: Starts the radio
# TrouBLE @ 0,1 | The Bluetooth host, not written by Auris
# auris-async @ 1,0 | Async tasks in a kernel thread
# auris-bluetooth @ 1,2 | The same for every chip
# auris-radio-esp32 @ 1,1 | The radio driver of the ESP32
- auris-bluetooth: Is a Link, which that package asks for
- Closed libraries: Drives the controller in them
# Closed libraries @ 2,1 | From Espressif, without source code
```

- [Async tasks](../kernel/async-tasks.md)
- [The Bluetooth host](host.md)
- [The radio driver](radio-copy.md)
