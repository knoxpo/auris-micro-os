---
description: Offer values to a phone over Bluetooth LE from your own program, with the feature bluetooth.
branch: phase/6-connect
code: [crates/auris/src/bluetooth.rs, crates/bluetooth-device/src/lib.rs, crates/macros/src/bluetooth.rs]
---

# Bluetooth in your program

With the feature `bluetooth`, a program can show itself to phones under a name, offer values to read and write, and send new ones.

**An iPhone has paired with the `bluetooth` example in tests, but not with the version as it is now.** The version before it had 16 KiB of stack, and the ESP32 [restarted when the iPhone began to pair](https://github.com/knoxpo/auris-micro-os/blob/main/benchmarks/bluetooth-iphone-83756b6.txt). The [repair](https://github.com/knoxpo/auris-micro-os/blob/main/benchmarks/bluetooth-stack-f0bba32.txt) has not been run on an ESP32 yet. It was tested on a computer and in the emulator, with the real Bluetooth host on both sides and no radio. In the emulator, it passes only [with a change for the test](host.md#what-was-tested). The driver below it is the one that [held a connection with an iPhone for an hour](measured.md).

## A lamp

```toml
[dependencies]
auris = { path = "<the repository>/crates/auris", features = ["esp32", "bluetooth"] }
```

The build script of the project stays as it is.

```rust
#![no_std]
#![no_main]

use auris::{
    ThreadCx,
    bluetooth::{self, Bluetooth, Device, Event},
};

#[bluetooth::device(name = "Auris lamp")]
struct Lamp {
    light: Light,
}

#[bluetooth::service(uuid = "6b2f0010-7f0a-4c39-9d3c-1f6a3d1c5e20")]
struct Light {
    #[value(uuid = "6b2f0011-7f0a-4c39-9d3c-1f6a3d1c5e20", read, write)]
    on: bool,
}

#[auris::main(priority = 10, stack = 20480)]
fn main(cx: ThreadCx) -> ! {
    // This blocks, so it cannot be in an async task.
    let bluetooth = bluetooth::start(&cx).expect("the radio starts");
    auris::run_tasks(&cx, |spawner| spawner.spawn(lamp(bluetooth).unwrap()))
}

#[auris::task]
async fn lamp(bluetooth: Bluetooth) {
    let ended = Lamp::run(bluetooth, serve).await;
    panic!("Bluetooth has stopped: {ended:?}");
}

async fn serve(lamp: &Device<'_, Lamp>) -> bluetooth::Error {
    loop {
        let phone = match lamp.advertise().await {
            Ok(phone) => phone,
            Err(error) => return error,
        };
        loop {
            match phone.next().await {
                Event::Write(write) => {
                    if let Some(on) = write.get(&lamp.light.on) {
                        auris::println!("light {on}");
                    }
                    write.accept().await;
                }
                Event::Disconnected(_) => break,
                _ => {}
            }
        }
    }
}
```

- **A service** is a group of values, and a **value** is what Bluetooth calls a characteristic. Each has a UUID, a long number that phones know it by. Make a random one for your service.
- **`serve` runs as long as the device does.** It waits for a phone, handles what the phone does, and starts again.
- **Call `next` again and again**, even if the program does not care about events. Reads are answered in there.
- **Leave the inner loop after `Disconnected`**, so that `phone` is dropped. Until then, the same phone cannot come back.
- **A write that does not fit the type is refused**, and the program never sees it. `write.refuse()` refuses one that fits.

Two things keep the need for stack small:

- **Await `run` where you call it**, as above.
- **Give large values by reference** to an async function that calls `run`. The compiler can keep a copy of them, and of the whole Bluetooth host, on the stack.

The project needs no other package. [All names and settings](../sdk/reference/bluetooth.md)

## Send a value

A value with `notify` can go to the phone without being asked for. It is only sent if the phone has subscribed:

```rust
let sent = phone.notify(&lamp.light.on, &true).await?;
```

To do something else while waiting for the phone, use `select` from [`auris::embassy_futures`](../sdk/reference/decorators.md#the-packages-of-embassy).

## Who may pair

Everyone near can connect, and use each value without `paired`. For one with `paired`, the phone has to pair first, which encrypts the connection.

**Nobody can pair until the program allows it**, for a time that it chooses. A button is a good reason:

```rust
lamp.allow_pairing_until(Instant::now() + Duration::from_secs(60));
```

Two limits matter for a product:

- **Pairing does not prove who the phone is.** The connection is encrypted, but any phone near can pair during that time. A way to prove the owner is [planned](../../../../../proposals/connect-protocol.md), and not decided.
- **Keys are not stored.** A phone pairs again on each connection, so it needs such a time each time.

## More than one phone

`#[bluetooth::device(name = "Auris lamp", connections = 2)]` allows two at once. Each needs its own loop, for example with `join(serve(lamp), serve(lamp))`. While one has its phone, the other one waits for the next.

In the `bluetooth` example, a second connection takes 896 bytes more of the main data RAM. The controller allows 3, and more do not compile. What it needs itself for a second phone was not measured.

## When you change the values

A phone remembers the services and values of a device, and the number of each one, its **handle**. If a new version of your program adds, removes or moves a value, those numbers can change.

Each device tells phones about that, and your program does nothing for it:

- **Service Changed** says that the layout can change. So a phone that has not bonded should look again on each connection. The device never sends it, because the layout stays the same while the program runs.
- **A hash of the layout** is different for another layout. A phone can compare it with the one it remembers. It says nothing about the values. It also stays the same if you only change `paired`, or the type of a value.

This was tested with simulated phones. A real iPhone found the new layout and subscribed to Service Changed, but only after it was restarted. Whether it notices the next change by itself was not tested. All this does not help a phone that remembers a version from before it was added. [What you can do then](first-connection.md#if-the-iphone-says-that-the-handle-is-invalid)

Add a new value at the end of the last service. Then the older ones keep their numbers. Anything after a new value moves.

## What it needs

| | |
|---|---|
| Flash | 394 KiB for the whole `bluetooth` example |
| Main data RAM | 54,652 bytes in that example, with all stacks |
| Upper data RAM | 49,152 bytes, for the radio |
| Stack of the thread | 20 KiB. Pairing needs the most: 11,420 bytes [in the emulator](https://github.com/knoxpo/auris-micro-os/blob/main/benchmarks/bluetooth-stack-f0bba32.txt), without the radio. In a small device with one connection, the rest has room for a copy of the Bluetooth host that the compiler can put there. [Some need more](#when-20-kib-is-not-enough) |

A program without the feature holds none of it. The first three are [from the build](https://github.com/knoxpo/auris-micro-os/tree/main/benchmarks).

### When 20 KiB is not enough

Give the thread a larger stack, such as 28 KiB, in these cases:

- **More than one connection, or many values.** The Bluetooth host is larger then, and so is a copy of it.
- **A build with other settings** than the `opt-level = "s"`, `lto = "fat"` and `codegen-units = 1` of a new project. With `lto` off and 16 units, the compiler did keep a copy on the stack.
- **Large values in `main`.** They stay on the same stack while the tasks run.

No program checks this for you. `scripts/check.sh` calculates it only for two small devices with one connection.

## What it does not have

- Stored keys, and addresses that change. So the device can be recognised by its address
- A code to type in when pairing
- Values over 248 bytes in one write or notification
- More than 9 values with `notify` in one device. They do not compile
- A name that changes while the program runs
- The side of the phone: a device cannot connect to another one
