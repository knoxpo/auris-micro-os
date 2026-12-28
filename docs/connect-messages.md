# Messages between a device and an app

The Auris Device Protocol is how a device and an app talk. `crates/protocol` reads and writes it on the
device, without `alloc` and without `unsafe`. `tools/schema` makes the messages of a product, in Rust
and in Dart, from one file.

**This is a first try, and not agreed.** It follows the recommendations of [the
proposal](../proposals/connect-protocol.md), which has every byte of the format. The owner of Auris has
not decided about them yet, so bytes, names and the schema can change.

**A device refuses every request but Hello**, because the proof of the label code does not exist.
Messages are not sealed. Nothing here has run on the ESP32 or over Bluetooth, and the `auris` package
does not have it yet.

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

## On the device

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
match phone.receive::<messages::Command>(message, |scope| leases.holds(scope)) {
    Received::Answer(answer) => send(&answer),  // Welcome, or a refusal
    Received::Auris(ticket, request) => { /* GetDevice, SetName, Sync, Take ... */ }
    Received::Product(ticket, command) => { /* a typed command, already checked */ }
}
```

- **`ticket`** is the right to answer once: `phone.reply(ticket, &reply, &mut out)` or
  `phone.refuse(ticket, reason, wait_ms)`. If a reply cannot be written, the ticket comes back with the
  error, so that the program can refuse.
- **`phone.tell`** writes what nobody asked for: `Changed { revision, record }`, `Reading { count, at_ms,
  values }`, or `Ended`. It refuses for a phone without a proof.
- **`Frames::new(message, room)`** cuts what is sent. `room` is the ATT MTU less 3.
- **Leases** are not built. Until they are, pass `|_| false`, and every command with a lease is refused.
- **Text and bytes** in a message stay in the buffer of the `Joiner`. A program that keeps a command for
  later has to copy them.

### Where the proof comes in

```rust
if let Some(verified) = Verified::new(role) {
    phone.verify(verified);
}
```

This is the only way to give a phone a role. Only the code that has checked the label code may call it,
after it has stored the owner. **Nothing in Auris calls it**, and a product must not do it without a proof.
The role in `Connection::new` is only what Welcome tells the app, and allows nothing. `Prove` is answered
with `Unknown`, like any request that a device does not have.

## In the app

`crates/protocol/dart` has `auris_protocol.dart`, written by hand, and `auris_messages.dart`, made from the
schema of Auris. They need no package. `Session` gives each request its number and finds the reply, and
the generated classes such as `LampCommands` have one function for each command.

**Nobody has compiled the Dart code.** Dart was not installed. On a computer that has it, these run the test
messages:

```bash
dart run --enable-asserts crates/protocol/dart/auris_messages_test.dart
dart run --enable-asserts crates/protocol/tests/lamp/messages_test.dart
dart run --enable-asserts crates/protocol/tests/everything/messages_test.dart
```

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

A program for the ESP32 that only joins frames, checks requests, answers those of the lamp and cuts the
replies has 6.7 KB of code and constants, with its own test code and what Rust adds. The buffer for a
message of 512 bytes takes 528 bytes. Without a call, the package adds nothing. This was measured by
building such a program with the settings of Auris, not by running it.
