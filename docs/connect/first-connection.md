# Connect an iPhone

The `bluetooth` example is a device named **Auris** that a phone can see, connect to and pair with. It is a test, not a start for a product: see [the limits](#only-an-example).

## What you need

- A copy of the repository with its [tools](/docs/contributing/setup.md), because the `auris` package has no Bluetooth yet, and an [ESP32 board](/docs/boards/espressif/esp32-devkit-v1.md)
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

On the iPhone, in the app:

1. **Scan, and look for Auris**
2. **Connect**: The board prints "connected"
3. **Read the only characteristic**: It is only given out encrypted, so the iPhone starts to pair
   - Service: 6b2f0000-7f0a-4c39-9d3c-1f6a3d1c5e20
   - Characteristic: 6b2f0001-7f0a-4c39-9d3c-1f6a3d1c5e20
4. **Allow the pairing**: The board prints "paired: Encrypted"
5. **Subscribe to the characteristic**: A new number comes every second

The value is the number of seconds since the start, in 4 bytes, the lowest one first.

## 3. Read the report

Every minute, the board prints how long the connection has lasted, how many were lost, how often pairing worked or failed, and how much memory and stack is in use. After an hour of one connection:

```text
bluetooth: ok, one connection has lasted 3600 s
```

[What was measured](/docs/connect/measured.md) has the result of our run.

## If pairing fails

Connect again. One attempt failed in our test too. We do not know why, nor whether it came from the iPhone or from a Mac near by. The next one, with the iPhone, worked.

The board forgets its keys. If the iPhone still has old ones, remove Auris in its Bluetooth settings first. We have not tested that step.

## Only an example

- **Anyone near can pair, at any time.** The connection is encrypted, but nothing proves who is at the other end.
- **Keys are not stored.** The phone has to pair again on each connection.
- **One phone at a time.**
- It was tried with one iPhone and one Mac. There is no result with an Android phone.

## How it is put together

Which package uses which. Choose one to see why:

- **The example**: Your program would be here
   - uses TrouBLE: Services, advertising, pairing
   - uses auris-async: Runs the tasks of the host in a thread
   - uses auris-bluetooth: Gives the host a way to the radio driver
   - uses auris-radio-esp32: Starts the radio
- **TrouBLE**: The Bluetooth host, not written by Auris
- **auris-async**: Async tasks in a kernel thread
- **auris-bluetooth**: The same for every chip
- **auris-radio-esp32**: The radio driver of the ESP32
   - uses auris-bluetooth: Is a Link, which that package asks for
   - uses Closed libraries: Drives the controller in them
- **Closed libraries**: From Espressif, without source code

- [Async tasks](/docs/kernel/async-tasks.md)
- [The Bluetooth host](/docs/connect/host.md)
- [The radio driver](/docs/connect/radio-copy.md)
