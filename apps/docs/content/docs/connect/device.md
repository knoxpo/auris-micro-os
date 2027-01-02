---
description: Offer values to a phone over Bluetooth LE from your own program, with the feature bluetooth.
branch: main
code: [crates/auris/src/bluetooth.rs, crates/bluetooth-device/src/lib.rs, crates/macros/src/bluetooth.rs]
---

# Bluetooth in your program

With the feature `bluetooth`, a program can show itself to phones under a name, offer values to read and write, and send new ones.

**An iPhone [has paired with the `bluetooth` example](https://github.com/knoxpo/auris-micro-os/blob/main/benchmarks/bluetooth-iphone-7647d94.txt) on the ESP32,** twice in one run of six minutes. A version before it had 16 KiB of stack, and the ESP32 [restarted when the iPhone began to pair](https://github.com/knoxpo/auris-micro-os/blob/main/benchmarks/bluetooth-iphone-83756b6.txt). The [repair](https://github.com/knoxpo/auris-micro-os/blob/main/benchmarks/bluetooth-stack-f0bba32.txt) is in that run. Everything else on this page was tested with the real Bluetooth host on both sides and no radio: on a computer, in the emulator and, only in part, [on the ESP32](../../../../../benchmarks/connect-test-esp32.txt). In the emulator, it passes only [with a change for the test](host.md#what-was-tested). The driver below it is the one that [held a connection with an iPhone for an hour](measured.md).

## A lamp

```toml
[dependencies]
auris = { features = ["esp32", "bluetooth"] }  # beside what the line has already
```

No release has this feature yet. It needs a copy of Auris on your computer, from `auris new --os-path`.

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

#[auris::main(priority = 10, stack = 24576)]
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
- **Await `run` at once**, as here, or use `pin!` on it. It is large, and each time it is moved, the stack has to hold it once more.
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

`notify` waits while too much for this phone is still on its way. `phone.has_subscribed(&lamp.light.on)` says before whether it would be sent.

To do something else while waiting for the phone, use `select` from [`auris::embassy_futures`](../sdk/reference/decorators.md#the-packages-of-embassy). It can give up `next`, `accept` and `refuse` at any time. The phone still gets its answer.

## Who may pair

Everyone near can connect, and use each value without `paired`. For one with `paired`, the phone has to pair first, which encrypts the connection.

**Nobody can pair until the program allows it**, for a time that it chooses. A button is a good reason:

```rust
lamp.allow_pairing_until(Instant::now() + Duration::from_secs(60));
```

Two limits matter for a product:

- **Pairing does not prove who the phone is.** The connection is encrypted, but any phone near can pair during that time. The module `connect` has [a check of the code on the label](pairing.md), which does. It ran [on the ESP32](../../../../../benchmarks/connect-test-esp32.txt) with a simulated phone and without the radio, not with a real phone, and no outside expert has reviewed it.
- **Without more, no keys are kept.** A phone pairs again on each connection, so it needs such a time each time.

One phone can pair at a time, for at most 31 seconds. Another one that asks meanwhile is refused.

A phone can already use values with `paired` shortly before `Event::Paired`. If it never finishes, the program hears `Event::PairingFailed` after those 31 seconds, and the connection ends.

## Let a phone come back

With `remember`, the program can keep the keys of up to 4 phones. Such a phone comes back without pairing, also after a restart of the device, and nobody has to press a button. Only while another phone is pairing, it is disconnected and has to try again:

```rust
#[bluetooth::device(name = "Auris lamp", remember)]
```

Your program does the storing:

1. **At the start**, read the stored keys and call `lamp.know(keys)`, before the first `advertise`. Each phone has a place, from 0 to 3. Bytes become a key with `Key::from_bytes`, which gives `None` for empty ones.
2. **After `Event::Paired`**, `phone.key()` gives the key. Store its 47 bytes of `key.to_bytes()`.
3. **When it is stored**, read all keys again and call `know` with them. Only now is the phone remembered. If the power goes before, it has to pair again.
4. **`Event::Known(place)`** says that a phone has come back.
5. **After an update that moves values**, `phone.key()` gives another key for this phone, once the phone has confirmed that it heard of the [new layout](#when-you-change-the-values). No event says when, so ask again later, for example after a write. If `key.to_bytes()` differs from what you stored, store it and call `know`, as above. Until then, the phone is told on each connection.

To forget a phone, erase its key, call `know` with the others, and drop its `Phone` if it is connected.

- **Known does not mean allowed.** It says only that this is the same phone as before. Who may do what is up to your program.
- **The keys are secret.** Who can read them can come in as that phone. Do not print them. The flash is not encrypted.
- **Store in another thread.** Flash is slow. While a task waits for it, only its own phone waits.
- **Store each phone as one record**, so that a power cut leaves all of it or nothing.
- `phone.key()` can fail. `NotKept` means that the phone does not want to be remembered, or that all places are taken. `Taken { place, key }` means that a phone with this address is known, and this one has not used its key. It may be the same phone after someone removed the device in its settings, or a stranger who uses the address. The known one keeps its place until your program forgets it. `key` is the new one, but only if the program has called `take_new_keys`. Store it only if the phone has proved in another way that it is the known one. The module [`connect`](pairing.md) does all this by itself.
- **While a stranger with the address of a known phone is connected**, the known one cannot get in. While pairing is closed, the stranger gets nothing that needs it. While it is open, he can pair like any phone, but is not known and does not replace the key.
- **After an update that moves values**, the device [tells a known phone](#when-you-change-the-values) that has asked for that. One that has not asked may still use the old places. It is safest to [add new values at the end](#when-you-change-the-values).

The `auris` package has no storage for programs yet, so this is only for those who bring their own. It was tested with simulated phones, on a computer and, without the radio and without a restart, [on the ESP32](../../../../../benchmarks/connect-test-esp32.txt). **Not with a real phone.**

## More than one phone

`#[bluetooth::device(name = "Auris lamp", connections = 2)]` allows two at once. Each needs its own loop, for example with `join(serve(lamp), serve(lamp))`. While one has its phone, the other one waits for the next.

In the `bluetooth` example, a second connection takes 896 bytes more of the main data RAM. The controller allows 3, and more do not compile. What it needs itself for a second phone was not measured.

A phone that is slow or means harm does not keep the others waiting:

- Each phone has its own share of the packets on their way. With more `connections`, the share is smaller, so one phone may get fewer notifications in a second.
- A phone that takes nothing for 4 seconds, while something is there for it, is disconnected. So is one that asks more and more without waiting for the answers. The program hears `Event::Disconnected(Reason::STUCK)`.
- This can also happen to a good phone. One that meets the device only every 2 seconds has no reserve: it goes if one packet is lost on the air. And always call `accept` or `refuse` for a write. If you only drop it, and there is no memory for the answer, the connection ends too.
- While a phone pairs, `notify` may wait until the pairing is over.
- If a phone writes faster than the program reads, writes without an answer get lost. Use `write` for what must arrive.

This was tested on a computer with simulated phones, not on an ESP32. It needs at least 3 places for each phone in the controller, and nobody has checked yet how many the ESP32 has. With fewer, a phone that takes nothing can keep the others waiting for up to 4 seconds. [How it works](../../../../../proposals/bluetooth-api.md#when-a-phone-takes-nothing)

## When you change the values

A phone remembers the services and values of a device, and the number of each one, its **handle**. If a new version of your program adds, removes or moves a value, those numbers can change.

Each device tells phones about that. Your program does nothing for it, except with `remember`, where it stores a key again:

- **Service Changed** says that the layout can change. So a phone that has not bonded should look again on each connection. To such a phone the device never sends it, because the layout stays the same while the program runs.
- **A known phone hears of a new layout.** This is for a phone whose key you keep with `remember`, or that `auris::connect` keeps. The stored key says which layout the phone knows, and whether it has subscribed to Service Changed. After an update with another layout, the device sends Service Changed to a phone that had subscribed, once the connection is encrypted with that key. With `remember`, your program has to [store the key again](#let-a-phone-come-back); `auris::connect` does that itself when the phone shows that it has its own key.
- **A hash of the layout** is different for another layout. A phone can compare it with the one it remembers. It says nothing about the values. It also stays the same if you only change `paired`, or the type of a value.

This was tested with simulated phones. Telling known phones was tested only on a computer, with `auris::connect`, and not with a program that stores the keys itself. A real iPhone found the new layout and subscribed to Service Changed, but only after it was restarted. Whether it notices the next change by itself was not tested. All this does not help a phone that remembers a version from before it was added. [What you can do then](first-connection.md#if-the-iphone-says-that-the-handle-is-invalid)

Add a new value at the end of the last service. Then the older ones keep their numbers. Anything after a new value moves.

## What it needs

| | |
|---|---|
| Flash | 409 KiB for the whole `bluetooth` example. `remember` adds about 7 KiB, without the part that stores |
| Main data RAM | 59,196 bytes in that example, with all stacks. `remember` adds 384 |
| Upper data RAM | 49,152 bytes, for the radio |
| Stack of the thread | 24 KiB. Pairing needs the most: 11,872 bytes in the example, [on the ESP32 with an iPhone](https://github.com/knoxpo/auris-micro-os/blob/main/benchmarks/bluetooth-iphone-7647d94.txt). In a small device with one connection, the rest has room for a copy of the Bluetooth host that the compiler can put there. [Some need more](#when-24-kib-is-not-enough) |

A program without the feature holds none of it. The first three are [from the build](https://github.com/knoxpo/auris-micro-os/tree/main/benchmarks).

### When 24 KiB is not enough

Give the thread a larger stack, such as 28 KiB, in these cases:

- **More than one connection, or many values.** The Bluetooth host is larger then, and so is a copy of it.
- **A build with other settings** than the `opt-level = "s"`, `lto = "fat"` and `codegen-units = 1` of a new project. With `lto` off and 16 units, the compiler did keep a copy on the stack.
- **Large values in `main`.** They stay on the same stack while the tasks run.

No program checks this for you. `scripts/check.sh` calculates it only for two small devices with one connection.

## What it does not have

- An address that changes. So the device can be recognised by it
- Subscriptions that stay. A known phone has to subscribe again on each connection, except to Service Changed
- The error Database Out Of Sync, for a phone that uses the old layout before it has heard of the new one
- A code to type in when pairing
- Values over 244 bytes in one write or notification
- More than 9 values with `notify` in one device. They do not compile
- A name that changes while the program runs
- The side of the phone: a device cannot connect to another one
