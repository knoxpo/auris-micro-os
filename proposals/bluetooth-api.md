# Proposal: Bluetooth in the `auris` package

Status: built on `feature/connect-bluetooth` and tested without a radio. Not agreed yet. An
iPhone paired with the example in [a test](../benchmarks/bluetooth-iphone-83756b6.txt), but not since
[pairing overran the stack](#how-much-stack-it-needs) and that was repaired. This is the first part of C1 in the
[roadmap](../docs/roadmap.md). Everything above it, such as pairing with a label code and messages, is in
the [proposal for the protocol](connect-protocol.md).

Today a program that wants Bluetooth names six packages, starts the radio with `unsafe`, and sets up the
host by hand. With the feature `bluetooth` of the `auris` package, it says what the device offers, and
then waits for phones.

## Before and after

Before, shortened from `examples/esp32/bluetooth`:

```rust
#[gatt_server(connections_max = 1)]
struct Server {
    test: TestService,
}

#[gatt_service(uuid = "6b2f0000-7f0a-4c39-9d3c-1f6a3d1c5e20")]
struct TestService {
    #[characteristic(uuid = "6b2f0001-7f0a-4c39-9d3c-1f6a3d1c5e20", read, notify, permissions(encrypted))]
    seconds: u32,
}

#[auris::main(priority = 10, stack = 24576)]
fn main(cx: ThreadCx) -> ! {
    static HCI: StaticCell<Hci<Radio>> = StaticCell::new();
    // SAFETY: nothing else in this program uses flash commands.
    let mut flash = WindowedFlash::new(&cx, unsafe { RomFlash::new() });
    let (radio, _) = Radio::start(&cx, &mut flash).unwrap();
    let hci = &*HCI.init(Hci::new(radio));
    auris::run_tasks(&cx, |spawner| spawner.spawn(bluetooth(hci).unwrap()))
}

#[auris::task]
async fn bluetooth(hci: &'static Hci<Radio>) {
    let mut resources: HostResources<_, DefaultPacketPool, 1, 2> = HostResources::new();
    let stack = trouble_host::new(ExternalController::<_, 1>::new(hci), &mut resources).build();
    let mut runner = stack.runner();
    let mut peripheral = stack.peripheral();
    let server = Server::new_with_config(GapConfig::default("Auris")).unwrap();
    join(runner.run(), async {
        loop {
            // Encode the advertisement, advertise, accept, attach the server, answer every event.
        }
    })
    .await;
}
```

After, with only `auris = { ..., features = ["esp32", "bluetooth"] }`. This is a whole program:

```rust
#![no_std]
#![no_main]

use auris::{
    ThreadCx,
    bluetooth::{self, Bluetooth, Device, Event},
    embassy_futures::select::{Either, select},
    embassy_time::{Duration, Instant, Timer},
    println,
};

#[bluetooth::device(name = "Auris lamp")]
struct Lamp {
    light: Light,
}

#[bluetooth::service(uuid = "6b2f0010-7f0a-4c39-9d3c-1f6a3d1c5e20")]
struct Light {
    #[value(uuid = "6b2f0011-7f0a-4c39-9d3c-1f6a3d1c5e20", read, write, paired)]
    on: bool,
    /// Seconds since the start.
    #[value(uuid = "6b2f0012-7f0a-4c39-9d3c-1f6a3d1c5e20", read, notify)]
    seconds: u32,
}

#[auris::main(priority = 10, stack = 24576)]
fn main(cx: ThreadCx) -> ! {
    let bluetooth = bluetooth::start(&cx).expect("the radio starts");
    auris::run_tasks(&cx, |spawner| spawner.spawn(lamp(bluetooth).unwrap()))
}

#[auris::task]
async fn lamp(bluetooth: Bluetooth) {
    let ended = Lamp::run(bluetooth, serve).await;
    println!("Bluetooth has stopped: {ended:?}");
}

async fn serve(lamp: &Device<'_, Lamp>) -> bluetooth::Error {
    // Phones can pair in the first minute only.
    lamp.allow_pairing_until(Instant::now() + Duration::from_secs(60));
    loop {
        let phone = match lamp.advertise().await {
            Ok(phone) => phone,
            Err(error) => return error,
        };
        loop {
            match select(phone.next(), Timer::after_secs(1)).await {
                Either::First(Event::Write(write)) => {
                    if let Some(on) = write.get(&lamp.light.on) {
                        println!("light {on}");
                    }
                    write.accept().await;
                }
                Either::First(Event::Disconnected(reason)) => {
                    println!("{reason:?}");
                    break;
                }
                Either::First(_) => {}
                Either::Second(()) => {
                    let _ = phone.notify(&lamp.light.seconds, &(Instant::now().as_secs() as u32)).await;
                }
            }
        }
    }
}
```

## What there is

| | What it does |
|---|---|
| `#[bluetooth::device(name, connections, remember)]` | On a struct of services. Gives it `run`. `connections` is 1 if it is not there. `remember` is for [stored keys](connect-pairing.md#stored-bluetooth-keys) |
| `#[bluetooth::service(uuid)]` | On a struct of values. In the program, a field `on: bool` becomes a `Value<bool>` |
| `#[value(uuid, read, write, write_without_response, notify, paired, initial)]` | What a phone may do with it. With `paired`, only over an encrypted link |
| `bluetooth::start` | Starts the radio. It blocks, so it belongs in a plain main |
| `Device` | `advertise`, `set` a value, `allow_pairing_until`, and `know` with `remember`. It also has the services |
| `Phone` | One connection: `next` event, `notify`, `longest`, `known`, `key`. Dropping it disconnects |
| `Key` | What the program stores of a phone, in 40 bytes |
| `Event` | `Write`, `Paired`, `Known`, `PairingFailed`, `Disconnected` |

- The decorators work out all sizes, so the program names none. A name that is too long, a wrong UUID, or
  a value that nobody can use does not compile.
- A device has at most 9 values with `notify`, because the host has 64 bytes for what a phone has
  subscribed to, and Service Changed takes a part of them. More do not compile.
- A write that does not fit the type is refused, and the program never sees it.
- `advertise` stops when it is given up, so a program can advertise only while a button was pressed. A
  phone that connects at that moment is disconnected.
- After `Disconnected`, the program drops the `Phone`. Until then, the same phone is disconnected again
  when it comes back, because the host has one list of subscriptions for each address.
- If the program does not call `next` for a while, `Paired` can get lost, and the reason for the end. The
  end itself does not.
- With `connections = 2`, two tasks or two halves of a `join` each run a loop as above. While one has its
  phone, the other advertises.
- The advertisement holds the UUID of the first service, and the answer to a scan holds the name, as the
  protocol wants it. A name can have up to 29 bytes.
- The project does not change its build script. The radio package brings its own linker script.
- More `connections` than the radio can hold, 3 on the ESP32, do not compile.

## Pairing: what it does and does not do

- **Nobody can pair until the program calls `allow_pairing_until`.** The [answers for the
  protocol](connect-protocol.md#what-c1-has-to-find-out-first) say how the refusal works.
- **Pairing proves nothing about who the phone is.** The device has no screen and no keys, so Bluetooth
  only gives an encrypted link. The window makes it harder for others, but a phone nearby can use it too.
  The label code of the protocol is what will prove the owner. It is not decided, so it is not here.
- **The program can store keys**, with the setting `remember`. Then a known phone comes back without pairing, and
  a new one still needs the open time. It shows only that this is the same phone. [How it
  works](connect-pairing.md#stored-bluetooth-keys)
- **Without `remember`, no key is kept.** The phone pairs again on each connection. The device tells it so when pairing.

## When the layout changes

A phone finds a value by its handle, a number that counts up through the whole table. Phones remember this
layout. After an update of the device, a value can have another handle.

This was seen with the `bluetooth` example. An iPhone knew an older version, with the value at handle 11.
In the version written with this API it was at handle 9, and 10 was the last one. nRF Connect then said that
the handle is invalid. The remembered layout was the reason: after a restart, the iPhone
[found the new one by itself](../benchmarks/bluetooth-iphone-83756b6.txt) and subscribed to Service Changed.

### What every device offers now

The program does nothing for it.

| | Handles | What it is for |
|---|---|---|
| Generic Access: name, appearance, Central Address Resolution | 1 to 7 | The same as TrouBLE makes itself |
| Generic Attribute: Service Changed | 8 to 11 | Says that the layout can change |
| Generic Attribute: Database Hash | 12 and 13 | 16 bytes that are different for another layout |
| The services of the program | from 14 | |

- **Service Changed** can only be subscribed to. It cannot be read or written, and it never sends anything.
- **The hash** can be read without pairing. It covers the handles, the UUIDs and what each value allows by
  its properties. All of that can be seen without pairing anyway. It does not cover values. Nor does it
  change if only `paired`, the type or the size of a value changes.
- **The limit for `notify` is 9 now, not 10.** Service Changed takes 6 of the 64 bytes. TrouBLE can have 128
  bytes, for 64 more in each connection. That was not taken.

### Where the facts come from

From the source of TrouBLE 0.7.0: it has neither Service Changed nor Client Supported Features, and its
Generic Attribute service is empty. It can calculate the hash. It knows the error Database Out Of Sync, but
never sends it.

From memory, and not looked up in the Bluetooth Core specification, Volume 3, Part G:

- Without Service Changed, a phone may take the layout as fixed for ever.
- With it, a phone without a bond has to look at the layout again on each connection, or compare the hash.
- A phone with a bond may keep the layout until Service Changed tells it otherwise.
- The handle of Service Changed must not move. So our own services come first and always have the same size.
- Database Out Of Sync is for a phone that has said in Client Supported Features that it knows this error,
  and has not noticed a change. A phone without a bond counts as informed when it connects.
- The hash is sent with its lowest byte first. Phones only compare it, so another order would still work.

### Why Client Supported Features is not there

The layout never changes while the program runs. Without stored keys there is no case in which the device would
have to answer Database Out Of Sync. With them there is one, after an update of the program, and it is **missing**.
Whether every phone reads the hash without it is not known.

### What this can and cannot do

| Phone | What happens |
|---|---|
| Not bonded, met the device with this version or later | It has a standard way to notice. Tested with two simulated phones. A real iPhone subscribed to Service Changed, but no change after that was tried |
| Knows a version without Service Changed, such as that iPhone | It may not look again until it is restarted. The device cannot change that. It may even read another entry at the old handle without an error. It may also write 2 bytes to handle 11, be told that it worked, and change nothing, because that is now the place to subscribe to Service Changed. Any other length is refused |
| Bonded, which needs `remember` | It can read the hash, but is told nothing. After an update that moves values, it may use the old handles. So the program should forget its phones after such an update |

**Still missing for phones with stored keys:** the device has to store the hash that each phone has seen and whether
it has subscribed, send Service Changed when the hash is another one, and have Client Supported Features. The
host keeps subscriptions for an address, and gives them out before the encryption. So they are not sound
to build on, and the device deletes them on each connection.

### Do handles stay the same when a program adds a value?

Only those before the new value. TrouBLE numbers all entries without gaps, so no numbers can be kept free.
A new value at the end of the last service leaves the older ones where they are. A phone should still not
rely on that.

The example has 3,184 bytes more in flash and 640 more in memory.
[The sizes](../benchmarks/bluetooth-layout-6fe5c7dd6c69.txt)

## How much stack it needs

A device program is one large future, of about 7.5 KiB. The compiler can keep a copy of it on the stack while it
runs. That happened when `Hci` got a `bool`: the task then used 7 KiB more, and pairing [overran the 16 KiB of
stack](../benchmarks/bluetooth-iphone-83756b6.txt) on the ESP32. [The reason and the
numbers](../benchmarks/bluetooth-stack-f0bba32.txt)

- `Bluetooth` now holds only the driver, and `run` is no async function around another one. So there is
  almost nothing to copy when the task starts.
- The stack is 24 KiB: 12 to 13 KiB for pairing, by calculation, and room for one such copy in a small device
  with one connection. The `connect` example has two connections and a larger future, so it has 28 KiB. One with
  many values, or a build without LTO, can need more too.
- `scripts/check.sh` calculates this for both examples and for the lamp of the documentation, and fails if they
  do not fit.
- A helper async function that takes a large struct by value still leads to copies. The documentation says to
  give it by reference.

In the emulator, pairing needed 11,420 bytes before stored keys came in. Nobody has run the repair on an ESP32.
[The sizes with stored keys](../benchmarks/bluetooth-stored-keys-ee5298f52b74.txt)

## How it is built

- `crates/bluetooth-device` holds all of it except the decorators, for any `Link`. So it runs on the
  computer with two real hosts and no radio.
- `crates/bluetooth` is the transport as before. It now also refuses pairing outside the window, because
  every packet passes there.
- Both packages work around five faults of TrouBLE 0.7.0. It panics on a message about values that is too
  short, and on a search for groups by a long UUID. It accepts an MTU below 23. It compares a value that
  needs pairing with a guess of a phone that has not paired. It forgets the end of a connection if two other
  events wait. And it keeps answers that a device never asked for, even after the connection has ended.
  The faults that concern pairing and stored keys [have a table of their own](connect-pairing.md#what-the-host-can-do).
- On 28 December 2026, the main branch of TrouBLE had repaired all of these except perhaps the lost end of a
  connection, but no release had: 0.8.0 is the newest. The search by a long UUID, the kept answers and the
  other short messages were only looked up in its source, and not tested.
- `auris::bluetooth` passes this on, with the radio of the chip filled in. The start package starts it.
- The host stays TrouBLE, in the same version. No outside package is new.
- `auris build` takes the feature as the wish for a radio, and counts the radio's heap in its budget.

When it was first written this way, the `bluetooth` example had 2,144 bytes less in flash than before, and
848 less in memory. A second connection takes 896 bytes. [The sizes](../benchmarks/bluetooth-api-564c289a34a7.txt)

## Left out

Private addresses of the device, subscriptions that stay, passkeys, sending indications, long writes, a name that changes at run time, and
the phone's side. Each can come later without changing what is here. A program that needs one of them now
can still use TrouBLE directly, as before.
