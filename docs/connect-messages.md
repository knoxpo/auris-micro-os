# Messages between a device and an app

The Auris Device Protocol is how a device and an app talk. `crates/protocol` reads and writes it on the
device, without `alloc` and without `unsafe`. `tools/schema` makes the messages of a product, in Rust
and in Dart, from one file.

**This is a first version.** It follows [the proposal of the
protocol](../proposals/connect-protocol.md), whose eight decisions are agreed. Bytes, names and the
schema can still change until the security review.

**A phone has to prove who it is first**, with the label code of the device, or with the key that it got from an earlier
proof. Until then a device answers Hello and the proof, and refuses everything else. It also sends no state and no telemetry, and gives no
lease. After the proof every message is [sealed](../proposals/connect-sealing.md), both ways.

**No outside expert has reviewed the proofs or the sealing, so do not rely on them.** One iPhone has
[tried it over Bluetooth](../benchmarks/connect-iphone-a824060a.txt), with a test app. The other tests have simulated phones and no radio: on a
computer, in the emulator, and in part [on the ESP32](../benchmarks/connect-reconnect-esp32.txt).

## The schema

One TOML file for each product. [This one](../crates/protocol/tests/lamp/messages.toml) is the example of
the proposal, and [this one](../crates/protocol/tests/everything/messages.toml) uses every setting.

| Table | Holds |
|---|---|
| Top | `schema = 1`, `name`, `version = [major, minor]`, and `reasons = { too_hot = 128 }` for refusals of the product |
| `[[enum]]` | `name`, `values = { off = 0, on = 1 }` |
| `[[lease]]` | `id`, `name` |
| `[[command]]` | `id`, `name`, `role` (`user` or `owner`), and if needed `lease`, `repeat`, `since`, `fields`, `reply` |
| `[[state]]`, `[[telemetry]]` | `id`, `name`, and if needed `since`, `fields` |

Each field has a `name` and a `type`, and if needed `unit`, `min`, `max`, `since` and `default`. The types
are `bool`, `u8`, `u16`, `u32`, `i8`, `i16`, `i32`, `text`, `bytes`, the enums of the file, and lists such
as `[u8; 4]`.

```bash
cargo run -p auris-schema -- check messages.toml                 # is it right?
cargo run -p auris-schema -- check messages.toml released.toml   # does its version fit the changes?
cargo run -p auris-schema -- generate messages.toml src          # writes the code
```

The last one writes `messages.rs` and `messages.dart`, and a test for each. The same schema always gives
the same bytes. Commit them, and never change them by hand.

## Over Bluetooth

The feature `connect` of the `auris` package brings [Bluetooth](../apps/docs/content/docs/connect/device.md) and
the service of Auris Connect. The generated messages also need `auris-protocol` in `Cargo.toml`. A program has two parts
in two threads, which meet in a `Desk`. The first talks with the phones, in the thread of Bluetooth:

```rust
static DESK: Desk = Desk::new();

#[bluetooth::device(name = "Lamp", connections = 2, remember)]
struct Lamp {
    connect: Connect,       // first, because the device advertises its first service
}

async fn serve(device: &Device<'_, Lamp>) {
    while let Ok(phone) = device.advertise().await {
        let mut session = device.connect.session(phone, messages::VERSION, &DESK);
        loop {
            match session.next().await {
                Next::Message => match session.receive::<messages::Command>(|_| None) {
                    None => {}      // answered already
                    Some(asked) => { /* what the phone asks for, and a ticket for the reply */ }
                },
                Next::Sent => {}    // room for more, for example the next record of the state
                Next::Write(write) => { /* a value of another service of this device */ }
                Next::Ended(ended) => break,
            }
        }
    }
}
```

For two phones, run it twice, and let the desk work beside it:

```rust
Lamp::run(bluetooth, async |device| {
    DESK.ready(device).await;       // waits until the door has read the stored phones
    join(join(serve(device), serve(device)), DESK.keep(device)).await;
})
```

The second part is the door. It has the label code, the stored phones and the long calculation. It runs in another thread that is less urgent, so
that Bluetooth never waits for it:

```rust
let mut door = Door::open(&DESK, &mut storage, &mut flash, device_id, record, clear)?;
loop {
    select(door.wait(), pressed.wait()).await;      // call door.button() if it was the button
    if let Some(news) = door.step(&mut storage, &mut flash, random) { /* what has happened */ }
}
```

The whole program is in [examples/esp32/connect](../examples/esp32/connect/src/main.rs). It uses `Shared`, [below](#state-and-leases-over-bluetooth).
**Like this it has never run on a board.** Before it had `Shared`, it started on an ESP32. No phone has connected to it.

- **What a phone may do** is in the schema. `receive` gives the program only what the role of this phone allows. A user who tries a
  command of the owner gets `NotAllowed`.
- **The door answers** `Prove`, `SetName` and `ForgetOthers`. The program answers `GetDevice`, with `DESK.name()` as the name
  and the same device ID that `Door::open` got. A new phone gets that ID in the proof already, and compares the two.
- **`button`** opens pairing for 60 seconds. The first phone with the right code is the owner, and all others are users.
- **`step`** does one piece of the work, and `wait` waits for the next. On an ESP32, the longest piece took 0.4 seconds. A write
  to flash can take longer.
- **`reset`** is the factory reset. It ends the connections and removes all phones. `clear` removes the settings of the product. It
  is called again at the next start if the power goes in the middle. Restart the device afterwards.
- **If a phone loses its place**, its connection ends, with `Ended::Removed`. That happens in `next`. The other phone hears “done” when it is gone,
  but after 2 seconds in any case.
- **Leave a `Session` and the `Desk` in their place.** They hold keys, and Rust does not clear the old place when it moves a value.
- **Call `next` again and again.** Everything is sent in there, and there the time is measured. A program that
  stops calling it keeps the phone and its place.
- **`next` may be given up**, for example with `select`. The session goes on where it was, and nothing gets lost.
- **The app has to subscribe to the replies before it says Hello.** If it does not, the device refuses the write with
  the Bluetooth error 0xFD and takes nothing. The app can subscribe and then say Hello again.
- **Answers:** `session.answer` for a short one, `session.write` for what `reply`, `State::next` or `tell` write,
  and `session.telemetry` for `Readings::next`. The last two do nothing for a phone without a proof. All three say
  whether there was room. Right after `receive` has given a request, there is room for one answer. At other times, try again after `Next::Sent`.
- **If the program always has something to send,** it and the phone take turns.
- **After the end** nothing is left of the connection. A phone that comes back starts from the beginning.
- **When a phone may pair** is decided by the door. A program with a door does not call `allow_pairing_until`, `know` or `take_new_keys`.

### State and leases over Bluetooth

For state or leases, put a `Shared` beside the desk. All phones use the same one:

```rust
let shared = Shared::new(messages::State::new(start), Leases::new(messages::LEASES, limits::LEASE_MS));
shared.set(&Light { mode: Mode::Off, level: 0 })?;     // every record, before a phone can connect

// for each phone, instead of session.next() and session.receive()
match shared.next(&mut session).await {
    Next::Message => match shared.receive::<Command>(&mut session) { /* commands of the product */ },
    /* the rest as above */
}

// one task, beside the phones
loop {
    let end = shared.lease_ended().await;
    /* bring what end.scope controls into its safe state, before anything else */
}
```

`start` is a new random number at each start of the device.

- **`Sync`, `Take` and `Release`** are answered in `receive`. The program does not see them.
- **`set`** may be called at any time. Each phone that has asked with `Sync` gets the change.
- **`lease_ended`** gives each end once: by time, given back, or because the connection ended. Until the program has taken it, nobody else gets
  this lease. **If no task calls it, an output stays on, and nobody can steer any more.**
- **A command that waited in a queue:** ask `shared.allow(&ticket)` right before doing it.
- **Call `shared.next` until it gives `Next::Ended`.** If the program drops a session before that, the lease of this phone lasts until its time is
  up. At the latest it ends when another phone gets the same place, and then that phone can use `Sync` as usual.
- **With more than two connections,** a phone that comes while two others are there gets its Welcome, but its proof is refused with `Busy`. It
  does not hold up the others.
- **If a phone stops listening** to the replies while a change is there for it, the connection ends with `Ended::Broken`. When it comes back, it
  gets what it missed.

### Phones that stay silent

The device disconnects a phone that has not done this in time. `Next::Ended` says which it was:

| Stage | Time |
|---|---|
| Encrypt the connection | 30 s |
| Say Hello | 5 s |
| Prove who it is | 60 s |
| Take the next packet, while one is there for it | 4 s for each |

The last one is [in every Bluetooth program](../proposals/bluetooth-api.md#when-a-phone-takes-nothing), and gives
`Ended::Stuck`. So does a phone that asks more and more without waiting for the answers. Other phones
notice nothing, if the controller has at least 3 places for each phone.

A program that uses `crates/protocol` without this has to measure the times itself. They are in `limits`.

## Without Bluetooth

This is what a `Session` does inside. A program needs it only for another kind of connection.

```rust
#[rustfmt::skip]
#[allow(dead_code)]
mod messages;
```

One `Joiner` and one `Connection` belong to each connected phone, and new ones to each new connection:

```rust
let mut joiner = Joiner::<{ limits::MESSAGE }>::new();
let mut phone = Connection::new(id, messages::VERSION, remembered);
```

For each write of the phone:

```rust
let message = match joiner.put(frame, now_ms) {
    Ok(Some(message)) => message,
    Ok(None) => return,                         // more frames follow
    Err(refusal) => return send(&refusal.answer()),
};
let holds = |scope| leases.holds(id, scope, now_ms);
match phone.receive::<messages::Command>(message, holds) {
    Received::Answer(answer) => send(&answer),  // Welcome, or a refusal
    Received::Auris(ticket, request) => { /* GetDevice, SetName, Sync, Take ... */ }
    Received::Product(ticket, command) => { /* a typed command, already checked */ }
}
```

- **`ticket`** is the right to answer once: `phone.reply(ticket, &reply, &mut out)` or
  `phone.refuse(ticket, reason, wait_ms)`. If a reply cannot be written, the ticket comes back with the
  error, so that the program can refuse.
- **`phone.tell`** writes `Ended`, which nobody asked for. It refuses for a phone without a proof. State and
  telemetry have their own way, [below](#state-telemetry-and-leases).
- **`Frames::new(message, room)`** cuts what is sent. `room` is the ATT MTU less 3.
- **Without leases** in the schema, pass `|_| None`.
- **Text and bytes** in a message stay in the buffer of the `Joiner`. A program that keeps a command for
  later has to copy them.

### State, telemetry and leases

With Bluetooth, [`Shared`](#state-and-leases-over-bluetooth) does this for state and leases. This is what is inside.

These three belong to the device, and not to one phone. All have a fixed size, and get the time from the
program. The generated code has their types, with the sizes of the schema:

```rust
let mut state = messages::State::new(random);       // a new random number at each start
let mut readings = messages::Readings::new();
let mut leases = Leases::new(messages::LEASES, limits::LEASE_MS);

state.set(&Light { mode: Mode::Off, level: 0 })?;   // every record, before a phone can connect
```

The program gives each change to `state.set`, and each reading to `readings.publish`. The three requests are
answered like this:

```rust
Request::Sync(sync) => state.sync(&mut phone, ticket, &sync),        // an answer only if it refuses
Request::Take(take) => leases.take(&mut phone, ticket, &take, now_ms),
Request::Release(release) => leases.release(&mut phone, ticket, &release, now_ms),
```

In its loop, the program does this, in this order:

1. **`leases.next_end(now_ms)`, until it gives nothing.** Each time, bring what the lease controls into its
   safe state. Each end comes once. If it came by time, and the phone is still there, tell it with `Ended`. Do
   this before each message of a phone. Until then, nobody else gets that lease and `Take` is `Busy`.
   `leases.wait_ms` says how long nothing will end.
2. **For a command that waited in a queue, `leases.allow(&ticket, now_ms)`**, right before doing it. Its lease
   may have ended since it came. If the phone has a new lease by then, the old command is still refused.
3. **`state.next(&mut phone, &mut out)`**, when there is room for one more message. It gives the changes and
   `Synced`. Send what it gives, or end the connection. It must not be dropped.
4. **`readings.next(&phone, &mut out)`**, for each phone that wants telemetry. The first call only begins.

**A phone cannot renew its lease once another phone has asked for it.** `leases.take` sees to that. The program
does nothing more for it than for any lease: it answers `Take` and `Release` with `leases`, calls `next_end` before
each message, calls `allow` before a command that waited in a queue, and calls `end` for each phone that goes. Then
this happens:

- The holder gets `LeaseTaken` when it wants to renew. It still holds the lease for the `wait` in that answer.
  Then the lease ends like any other, and the output goes off.
- The phone that asked is next. Until 2 seconds after the time that it was told, nobody else gets the lease.
  `limits::TURN_MS` has these 2 seconds.
- It loses its turn if it disconnects, sends `Release`, or does not ask again in time.

In the app, `LeaseTaken` means “another phone wants to steer” if this phone holds the lease. If it does not, it means
“another phone is steering, or it is its turn”. During that turn, nobody may be steering. The app cannot tell the two
apart. `waitMs` of `RequestRefused` is the time after which to ask again. The other phone may have the lease by then,
and the answer is `LeaseTaken` once more. Send `release` if the person no longer wants to wait.
[Every case, and why](../proposals/connect-protocol.md#when-another-phone-asks).

`Take` is `NotAllowed` for a user if only an owner has commands that need the lease, and `Version` for an app with
another major version of the messages.

When a connection ends, call `end(&phone)` on all three. Without it, the place of that phone stays taken, and
there are only two.

### Where the proof comes in

`receive` gives `Received::Prove` for each part of a proof. The program passes it to `crates/pairing`, and answers with
`phone.go_on` for the next part, with `phone.refuse`, or with `phone.proved`. The last one gives the phone its role, and needs a
`Verified`. **Only a right proof fills one**, with `by_code` or `by_key`.

From then on everything is sealed. `phone.seal` or `phone.seal_in_place` comes right before sending, and `phone.open` for each message that has
come. `Joiner::only_sealed` refuses every other frame. If one of them says `Broken`, disconnect. A `Session` does all this by itself.

The role in `Connection::new` is only what Welcome tells the app, and allows nothing.

## In the app

There is no app for a product yet. For tests with the example `connect`, [a Mac](mac-as-phone.md), [an iPhone](iphone-as-phone.md) or [an Android phone](android-as-phone.md)
can play the phone. All three have passed over Bluetooth.

`crates/protocol/dart` has `auris_protocol.dart`, written by hand, and `auris_messages.dart`, made from the
schema of Auris. They need no package. `Session` gives each request its number and finds the reply, and
the generated classes such as `LampCommands` have one function for each command. `mayRepeat` of a request says
whether the app may send it again by itself after a lost reply.

`SyncedState` keeps what the device is. Make one for each device, and keep it while the device is away:

```dart
final state = SyncedState(readLampMessage);
// For each message that is no reply:
state.receive(header, fields);
// After the proof, in each connection:
await state.sync(session);
final light = state.get<Light>();
// When the connection ends:
state.lost();
```

Until `isCurrent` is true, show its values as old ones.

The test messages of both sides hold the same bytes. Each is read, written again and compared, cut at
every length, and changed at every byte. Dart 3.14.5 runs them all:

```bash
cd crates/protocol
dart pub get
dart analyze
dart test
```

One file alone needs no package, such as `dart run --enable-asserts tests/lamp/messages_test.dart`.

`SyncedState` has no test in Dart. The tests in Rust use an app of their own with the same rules.

## Change the messages of Auris

They are in [messages.toml](../crates/protocol/messages.toml), in the same format. Only this file names the
group of a message. After a change:

```bash
cargo run -p auris-schema -- auris
```

This also makes the messages of the tests again. A test fails if a file does not fit its schema.

| Change | Version |
|---|---|
| A new message, or a new field at the end of one. Both with `since` | A higher minor number |
| A new value of an enum, a new lease or a new reason | A higher minor number |
| Anything else | A higher major number, without any `since` |

If the format of the generated code changes, raise `GENERATED` in `crates/protocol/src/lib.rs`. Older files
then stop the build with a message.

## Size

| A program for the ESP32 with the messages of a small fan | Code and constants | RAM |
|---|---|---|
| It joins frames, checks requests, answers them and cuts the replies | 7,327 bytes | |
| The same with state, telemetry and leases | 12,158 bytes, 4,831 more | 352 bytes more |

The fan has five records, two leases and two kinds of readings. With 16 records of together 256 bytes, the
largest readings and one lease, these three take 1,140 bytes of RAM. The buffer for a message of 512 bytes
takes 528 bytes. Without a call, the package adds nothing. This was measured by
[building such a program](../benchmarks/connect-sync-a017640d8935.txt) with the settings of Auris, not by running it.
The table is from before a phone could wait for a lease. That needs 16 bytes of RAM more for each lease, and some more
code, which was not measured.

Over Bluetooth, the `connect` example is 8,736 bytes larger than the same program that only sends frames back
without reading them, and takes 2,880 bytes more RAM, half of it for each phone. That is
[also from the build](../benchmarks/connect-over-bluetooth-b8613d3fbd10.txt). That was before the proofs.

With both proofs, stored phones and sealing, the example had 505,536 bytes of program when they were joined. That is 83,428 more than right before, and 24,696 bytes more RAM. 16,384 of
these are the stack of the thread for the door, and 4,096 that of the thread for the button. [All numbers](../benchmarks/connect-secured-esp32.txt)
are from the build and the emulator.
