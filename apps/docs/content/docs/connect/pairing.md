---
description: How a phone proves with the code on the label who it is, and what a program does for it.
branch: main
code: [crates/connect/src/lib.rs, crates/connect/src/desk.rs, crates/connect/src/door.rs, crates/connect/src/shared.rs, examples/esp32/connect/src/main.rs]
---

# Pairing with the code on the label

Each device gets a label with a code of 8 characters. Who has the label can pair a phone. This page shows it from outside, and what your program does for it.

**Do not rely on it yet.** No outside expert has reviewed it. It was tested on a computer, in the emulator and [on the ESP32](../../../../../benchmarks/connect-test-esp32.txt), with simulated phones and without the radio. One iPhone has [paired over Bluetooth](../../../../../benchmarks/connect-iphone-a824060a.txt), with a test app. There is no app for a product.

## What a person does

1. **Press the button at the device.** For 60 seconds, a new phone can pair.
2. **Type the code** from the label into the app, or scan it.
3. The first phone becomes the **owner**. Each other phone becomes a **user**.

After that, the phone comes back by itself, without button and code.

| | User | Owner |
|---|---|---|
| Gives the commands that the product allows for users | Yes | Yes |
| Changes the name, removes the other phones | No | Yes |
| Becomes the owner later | No | |

A device knows up to four phones, and talks with two at once.

**Removing the owner needs a factory reset.** The code on the label makes an owner only if there is none. If the app of the owner loses its key, only a reset helps.

**If the first pairing breaks off,** the phone gets in all the same. The app stores its key before the last message, so it can come back with that key, or the person presses the button and types the code again. We broke it off at 64 points on a computer, with simulated phones, and no reset was needed. [What was tested](../../../../../proposals/connect-pairing.md#a-first-pairing-that-breaks-off).

## What happens inside

1. The phone and Bluetooth of the device encrypt the connection. That does not show who the phone is.
2. The app proves that it knows the code. It never sends the code, and somebody who listens or sits in the middle cannot try codes with what he hears.
3. Both sides get new keys from the proof. **From then on, each message is sealed.** Somebody in the middle cannot read or change one without being noticed.
4. The app keeps a key for the next time. It stores it, together with the ID of the device, before it sends its last message.

After 10 wrong codes the device lets people wait, for at most 5 minutes. [Every step, byte by byte](../../../../../proposals/connect-pairing.md).

## In a program

Turn on the feature `connect` of the `auris` package. Two threads share the work:

| Thread | Has | Priority |
|---|---|---|
| Bluetooth | A `Session` for each phone. It answers fast and never waits for flash | High |
| The door | A `Door`: the code, the stored phones and the long calculation, about 1 second on an ESP32 | Lower |

A `Desk` in a `static` is where they meet. In the Bluetooth thread:

```rust
static DESK: Desk = Desk::new();

#[bluetooth::device(name = "Lamp", connections = 2, remember)]
struct Lamp {
    connect: Connect,
}

let mut session = device.connect.session(phone, messages::VERSION, &DESK);
match session.next().await {
    Next::Message => { /* session.receive gives what this phone may ask for */ }
    Next::Ended(why) => { /* wait for the next phone */ }
    Next::Sent | Next::Write(_) => {}
}
```

In the other thread:

```rust
let mut door = Door::open(&DESK, &mut storage, &mut flash, id, code, |_, _| Ok(()))?;
loop {
    door.wait().await;
    door.step(&mut storage, &mut flash, random);
}
```

- **Call `door.button()`** when somebody presses the button.
- **Call `session.next()` again and again.** A connection ends only in there. When the owner removes a phone, the device says “done” after 2 seconds at the latest. If the program does not call the session of the removed phone, that one is still connected then.
- **`door.reset(...)`** is the factory reset. Restart the device after it.
- **State and control:** a `Shared` keeps the state of all phones up to date, and lets one phone at a time steer. Your program switches the output off each time `lease_ended` says so. [How to use it](../../../../../docs/connect-messages.md#state-and-leases-over-bluetooth).
- **Your messages** come from [a file](../../../../../docs/connect-messages.md#the-schema), which also says what only the owner may do.
- **The stacks:** 28 KiB for Bluetooth and 16 KiB for the door. On an ESP32, 12,444 bytes of the first were used, and at most 11,660 of the second. These were measured in two builds, before their changes were put together.

The whole program is [examples/esp32/connect](../../../../../examples/esp32/connect/src/main.rs). [All names](../sdk/reference/connect.md) are in the reference.

**What is not easy yet:** the `auris` package has no storage and no random numbers for programs. So the example takes them from packages inside Auris. [`auris provision`](../cli/provision.md) gives a device its own ID and code, but the example does not read them yet. It has a public code in its source. Use it for a test only.
