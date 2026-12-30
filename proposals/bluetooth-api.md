# Proposal: Bluetooth in the `auris` package

Status: built, and tested on a computer. Not agreed yet. An iPhone
[paired with the example](../benchmarks/bluetooth-iphone-7647d94.txt) on the ESP32, after
[a repair for the stack](#how-much-stack-it-needs). This is the first part of C1 in the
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
| `Phone` | One connection: `next` event, `notify`, `has_subscribed`, `longest`, `known`, `key`, `has_ended`. Dropping it disconnects |
| `Key` | What the program stores of a phone, in 47 bytes |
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
  The label code of the protocol is what will prove the owner. Its check [is
  built](connect-pairing.md#step-4-the-check-of-the-label-code) in `crates/pairing`, but no outside expert has reviewed it. No program can use it
  yet, because the messages do not reach it.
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

- **Service Changed** can only be subscribed to. It cannot be read or written. The device sends it only to a
  phone with a stored key that knows an older layout.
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
have to answer Database Out Of Sync. With them there is one: after an update of the program, a phone can ask
before it has heard of the new layout. That answer is **missing**.
Whether every phone reads the hash without it is not known.

### What this can and cannot do

| Phone | What happens |
|---|---|
| Not bonded, met the device with this version or later | It has a standard way to notice. Tested with two simulated phones. A real iPhone subscribed to Service Changed, but no change after that was tried |
| Knows a version without Service Changed, such as that iPhone | It may not look again until it is restarted. The device cannot change that. It may even read another entry at the old handle without an error. It may also write 2 bytes to handle 11, be told that it worked, and change nothing, because that is now the place to subscribe to Service Changed. Any other length is refused |
| Bonded and stored, and had subscribed to Service Changed | It is sent Service Changed after an update that changes the layout. Tested with simulated phones on a computer only |
| Bonded and stored, without that subscription | It can read the hash, but is told nothing until it subscribes. After an update that moves values, it may use the old handles |

**Phones with stored keys:** the stored key holds the first 7 bytes of the hash that the phone knew, or zeros if it
had not subscribed. Once the connection is encrypted with that key, the device gives the phone its subscription to
Service Changed back, and sends it if the hash is another one. The host keeps subscriptions for an address, and
gives them out before the encryption, so the device deletes them on each connection and relies only on the stored
key. The new hash counts as known after the phone has confirmed, and the program has to
[store the key again](connect-pairing.md#stored-bluetooth-keys). **Still missing:** Client Supported Features and
Database Out Of Sync.

### Do handles stay the same when a program adds a value?

Only those before the new value. TrouBLE numbers all entries without gaps, so no numbers can be kept free.
A new value at the end of the last service leaves the older ones where they are. A phone should still not
rely on that.

The example has 3,184 bytes more in flash and 640 more in memory.
[The sizes](../benchmarks/bluetooth-layout-6fe5c7dd6c69.txt)

## When a phone takes nothing

TrouBLE 0.7.0 has one queue for what goes to all phones, one memory for packets, and lets one phone use all places
in the controller. When a phone took nothing, the queue stopped at its next packet. A phone that had not even paired
could do that with about 20 questions. The others got no answer, and the program could not see who the cause was.

`crates/bluetooth` sees every packet and every report of the controller about packets that a phone has taken. So it
counts them for each phone. This is in every device, not only in those with Auris Connect:

| Rule | Why |
|---|---|
| Each phone has a share of the places in the controller: all places, divided by `connections`, and at least 3 | One phone can never use them up |
| The program sends a message only when the phone has room in its share, and one in each turn | Then no packet in the queue of the host has to wait for its phone |
| News of the program leaves two places of the share free. An answer of the program can use one of them | The program does not see what the host answers by itself. And a program that always has news does not keep a question waiting |
| While a phone pairs, one more place stays free. With a share of 3, its news waits until the pairing is over | The host sends two packets at once for the key of the phone |
| A device agrees to an MTU of at most 247. So one notification has at most 244 bytes, not 248 as before | Each message is one packet. A longer one needed two places |
| The program sends only when the queue of the host was empty at the start of its turn. The host reads nothing new while the driver has no room for a packet | The queue has 8 places for all phones. An answer that finds it full is lost |
| A message about settings with more or less than one signal is dropped | The host answers each signal. Ten in one message filled the queue, and a good phone lost its answer. Bluetooth LE allows only one |
| A phone that takes nothing for **4 seconds**, while something is there for it, is disconnected. The host first reads all reports that are waiting | See below. A program that keeps its thread for 4 seconds also keeps the host from reading that a good phone has taken something |
| A phone that asks more and more without waiting for its answers is disconnected at once | Bluetooth allows one open question. One answer, one message of the program and a pairing fit into a share together |
| Only so many messages of one phone wait for the program: 8, 7, 4 or 3, for 1, 2, 3 or 4 phones | They wait in the memory that all share. Writes without an answer beyond that are lost, as before when the queue was full. Two places are kept for questions |

The reason for such an end is `Reason::STUCK`, 0x22.

**Why 4 seconds.** Apple wants a phone and a device to meet at least every 2 seconds. A packet that just misses one
meeting goes out at the next, and the one after that confirms it. So a slow but good phone needs almost 4 seconds.
**It has no reserve: if one packet is lost on the air, such a phone is disconnected.** Phones usually meet the
device many times in a second, and then the limit is far away. More than 6 seconds would leave room for one lost
packet, but then the 5 seconds of Auris Connect have to grow too. That is not decided. The limit
is also less than the 5 seconds that Auris Connect gives a frame. The time starts again with each packet that the
phone takes. So a phone that takes one packet every few seconds can stay. It fills only its own share.

**What else was possible.** A time limit alone, without a share, would stop the good phones for 4 seconds each time,
and the bad one could come back. Limits only in Auris Connect would not help other programs. A changed host would do
it best, but Auris uses the released one as it is.

**What it costs.** With more `connections`, each phone has fewer packets on their way at once, also while it is
alone. So one phone may get fewer notifications in a second than before. That was not measured. With fewer than 3
places for each phone in the controller, a phone that takes nothing can still hold up the others, for 4 seconds
at most each time. An answer that the host gives by itself can get lost then, so a good phone may have to connect
again. How many places the ESP32 has is not known yet.

**What a bad phone can still do:** take its place among the `connections`, and come back at once.

**When a good phone can still be disconnected with `Reason::STUCK`:**

- It meets the device only every 2 seconds, and a packet gets lost.
- The program drops a `Write` without `accept` or `refuse` while there is no memory for the answer.
- The controller takes only packets of less than 251 bytes. Then one message can need several places. Nobody has
  checked yet what the one of the ESP32 takes.

### No answer gets lost

A phone that misses the answer to a write can write nothing more on that connection. An answer could get lost when
the program gave up `next`, `accept` or `refuse` while the queue was full.

- `next` takes a question of the phone only when there is room for the answer. Then it answers in the same step, so
  there is no moment at which it can be given up.
- `Write` answers when it is dropped, in whatever way. `accept` and `refuse` only wait for room before that. A
  refusal counts from the moment of the call. Before, `refuse` that was given up accepted the write.
- If there is no memory for an answer at that moment, the connection ends with `Reason::STUCK`. So the phone knows
  that something is wrong, and does not wait for ever.

The other way was to keep lost answers in a list of its own and send them later. That needs memory for each phone,
and the program could still not know when an answer has gone.

### The end of a phone

`next`, `notify` and `accept` return at once when the phone has gone, also while they wait for room.
`Phone::has_ended` waits only for the end and reads nothing. A program needs it if it cannot take the next event yet.
The first idea was to ask the host again every few milliseconds. That is not needed, because the program has a turn
after each packet of the radio.

### What was tested

On the computer, with the real host for a device with three phones, and a simulated radio with 10 places:

- One or two phones attack in 11 ways while another one is good: questions about values, questions that the host
  answers, pairing, writes without an answer, and all together. Each good answer came within 5 ms. A phone that asked
  twice and took nothing went after 4 seconds, and one that went on asking within 50 ms.
- Phones that do not even confirm the end.
- Slow phones that take one packet in 1, 30, 500, 2,000 and 3,900 ms. They stay and miss nothing.
- A program that gives up everything after random times, one that does nothing for a while, and full memory.
- Phones that come, attack and go at random, for 2 minutes in the test. By hand, that also ran seven times for
  about 22 minutes, each with other random numbers. All these minutes are on the clock of the simulation.
- Two phones that send ten signals in one message again and again, while the driver takes one packet at a time and
  needs 0 to 1,000 microseconds for each.
- A program that keeps its thread for 3, 4.5 and 20 seconds. The good phones stay, and one that really takes nothing
  still has to go.
- A phone that starts to pair while the program always has news for it, with 1, 2 and 3 `connections`, with short
  values and with 244 bytes, and with an open question. It meets the device every 1, 30, 100 and 500 ms.
- Three phones with 3 places in the controller. A good one waited for 3,999 ms.

30 rules were broken on purpose, one at a time. Eight times no test failed at first, so tests were added. Now one
fails each time. The rules that came later were broken in 12 ways, and a test fails each time too. The first 30 were
not all tried again after that. The tests are in `crates/auris/tests/stuck_phones.rs`,
`crates/auris/tests/phone_shares.rs` and `crates/bluetooth/src/tests/packets.rs`.

**Nothing of this has run on an ESP32 or with a real phone.** The pairing during news was tested up to the exchange of
the keys, not to its end. [The sizes](../benchmarks/bluetooth-stuck-phones-dc2a280d3f82.txt) are from before the rules
about the queue, the MTU and pairing.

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

On the ESP32, an iPhone paired with the repaired example, and [main used 11,872 bytes](../benchmarks/bluetooth-iphone-7647d94.txt).
[The sizes with stored keys](../benchmarks/bluetooth-stored-keys-ee5298f52b74.txt)

## How it is built

- `crates/bluetooth-device` holds all of it except the decorators, for any `Link`. So it runs on the
  computer with two real hosts and no radio.
- `crates/bluetooth` is the transport as before. It now also refuses pairing outside the window, because
  every packet passes there.
- Both packages work around six faults of TrouBLE 0.7.0. The largest is that [one phone can stop all
  others](#when-a-phone-takes-nothing). It panics on a message about values that is too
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

Private addresses of the device, subscriptions that stay (except to Service Changed), passkeys, sending other indications, long writes, a name that changes at run time, and
the phone's side. Each can come later without changing what is here. A program that needs one of them now
can still use TrouBLE directly, as before.
