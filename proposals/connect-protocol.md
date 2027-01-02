# Proposal: the protocol of Auris Connect

Status: **proposal of 28 December 2026. Its eight decisions were agreed on the same day**, and are
[at the end](#what-the-owner-decided). It is the base for C1 (the Bluetooth API) and C3 (the
messages in Rust and Dart from one schema). The frames, messages, versions, roles, the schema, sync, leases
and the queue of telemetry are built, and can still change. So is the way of the messages over Bluetooth, with
the time limits, both proofs and [sealing](connect-sealing.md), but no real phone has tried it. On the ESP32 it
[ran](../benchmarks/connect-test-esp32.txt) with a simulated phone and without the radio.
[This page](../docs/connect-messages.md) says how to
use them, and [step 7 of pairing](connect-pairing.md#step-7-all-parts-together) how the parts are joined. **No outside expert has reviewed any of
it.**
Some answers were missing here, [for C4](#what-c4-had-to-decide) and
[for the way over Bluetooth](#what-the-way-over-bluetooth-had-to-decide). They are at the end. The
security review that the PRD asks for comes before the format and the pairing are frozen.

The PRD v0.2 was read for this, sections 5, 6.6, 11, 12, 13, 15, 16, 17 and 21. The Auris
Connect PRD v0.2 and the Auris OTA PRD v0.1, which hold more detail, **could not be read**.
Compare this page with them before the format is frozen.

## What is decided, and what is proposed here

| Decided by the PRD | Proposed here |
|---|---|
| The phone reconnects. The device advertises and resumes state | How it resumes: a start number and a revision |
| LE Secure Connections, a button press that opens pairing for 60 seconds (target), and a random code on the label | Which method proves the code: [SPAKE2+](#the-label-code) |
| The device never sends or logs the code. No command and no ownership before the proof. Wrong tries are limited | How many tries, and what happens then |
| An established, reviewed method, no cryptography of our own | Messages are also protected between app and device, because of [a relay](#why-the-link-alone-is-not-enough) |
| Commands need a permission check of their own, and never drive an output directly | Two roles, and which message needs which |
| Limits are fixed at build time. Full queue: telemetry drops the oldest, commands are refused with a reason | The limits, and what the other queues do |
| One schema with version numbers makes the Rust and the Dart code | The format of the schema, and the bytes |
| Identity, name and owner survive a power cut. A factory reset clears the owner and keeps the identity | Where each of them is kept |
| Connect never checks or installs firmware | A group of messages that carries those of the update service unchanged |
| In the reference program, output stays off after a lost connection until someone acts on the device | A lease ends with the connection |

Everything below this table is a proposal, unless it says PRD.

## The layers

| Layer | Does | Knows nothing about |
|---|---|---|
| Product | Its commands, state and telemetry | Frames and Bluetooth |
| Messages | Group, kind, number and fields. Roles, leases, sync | Bluetooth |
| Protection | Seals a message for one phone, once that is agreed | What the message means |
| Frames | Cut a message into pieces that fit into one write or notification | What the message means |
| Bluetooth | Services, encryption of the link, order of the pieces | All of the above |

The three levels of the PRD use them like this. **Native** (C1) is only the last row, for products
with services of their own. **Managed** adds advertising again and reconnecting. **Smart** (C2 to
C4) is all of it.

A message does not depend on Bluetooth. The same holds for the messages of updates over the cable in
`crates/ota-link` (phase 4), which this page follows where it can: a number that the reply repeats,
replies from 128 up, and the lowest byte first.

## Service and characteristics

| Slot | UUID | What | Properties |
|---|---|---|---|
| `0001` | `69f30001-29fd-4372-ad4f-3aba0053171f` | The service Auris Connect | |
| `0002` | `69f30002-29fd-4372-ad4f-3aba0053171f` | **Request**, from the phone | Write with response |
| `0003` | `69f30003-29fd-4372-ad4f-3aba0053171f` | **Reply**, and changes of state | Notify |
| `0004` | `69f30004-29fd-4372-ad4f-3aba0053171f` | **Telemetry** | Notify |
| `0005` to `000f` | the same pattern | Reserved, for example for the bulk channel of C5 | |

- **These UUIDs are made up for Auris.** They are in no list of the Bluetooth SIG. One random UUID
  (version 4) was made with Python's `uuid.uuid4()`, which uses the random numbers of the computer.
  Then the last four digits of its first group became the slot. So all of them share 106 random
  bits.
- They never change. A format that old apps cannot read at all gets a new service.
- A product that adds its own services makes its own random UUID, and does not use slots of this
  one. The UUIDs in `examples/esp32/bluetooth` are only for that test.
- Every characteristic, and the descriptor that turns notifications on, needs an encrypted link.
- Telemetry has its own characteristic. So it never stands in front of a reply, and an app that does
  not want it does not subscribe.

**Advertising** holds the flags and the UUID of the service, 21 of 31 bytes. The scan response holds
the name of the product. The name that the owner gave, the device ID and the state of ownership are
never advertised, since everyone near can read them.

## Frames

One write or notification holds one frame. A frame holds bytes of one message only.

| Frame | Bytes |
|---|---|
| First | `80`, or `C0` if the message is sealed. Then the length of the whole message, 2 bytes. Then its start |
| Each next one | Its index, `01` to `3F`. Then more bytes |

The message ends when its length is reached. A message of one frame has no others. Each frame holds at
least one byte of the message. All other values of the first byte are refused.

| ATT MTU | One write or notification | First frame | Next frames | Largest message in 64 frames |
|---|---|---|---|---|
| 23, the least | 20 bytes | 17 bytes of the message | 19 | 1,214 |
| 185 | 182 | 179 | 181 | 11,582 |
| 247 and more | 244 | 241 | 243 | 15,550 |

- **MTU.** The phone asks for a larger MTU, and each side uses what was agreed. Everything has to
  work with 23 as well. The device agrees to at most 247. So a frame has at most 244 bytes, because a
  longer one needs two packets on the air.
- **Never longer than one frame.** TrouBLE cuts a notification that is too long, without an error,
  so the sender has to stay within the MTU. The long writes of Bluetooth (prepare and execute) are
  off. The app must not let its library split a write.
- **Order.** Bluetooth keeps the order, so a wrong index is a fault of the other side. The device
  drops the message, answers `Malformed` in group `00` with number 0, and waits for a
  first frame. Until that comes, it ignores next frames, so one fault gets one answer. A first frame
  in the middle of a message drops the old message.
- **Too long.** The length comes first, so the device refuses with `TooLarge` before it stores
  anything. The answer has the group and the number of the message, if its first frame holds them. The
  device ignores the next frames of that message.
- There is no checksum. The link layer has one, and an encrypted link also detects changes.
- Each side sends one message after the other in a characteristic, never two mixed.

## Messages

Each message starts with the same four bytes. Then come its fields.

| Byte | Holds |
|---|---|
| 0 | Group |
| 1 | Kind. 1 to 127 from the phone, 128 to 255 from the device |
| 2 to 3 | Number. The phone chooses 1 to 65535, not one that still waits for an answer. Anything else is `Malformed`. The reply repeats it. 0 means that nobody asked |

The cable has a format version in byte 0. Here the version is agreed once for each connection, and
the byte names the group.

| Group | Of | Holds |
|---|---|---|
| `00` | Auris | The start of a session |
| `01` | Auris | Device, proof of the label code, owner, name |
| `02` | Auris | State sync |
| `03` | Auris | Control leases |
| `04` | Auris | Update. Kinds and fields exactly as in `crates/ota-link`, for M7 |
| `05` to `3F` | Auris | Reserved |
| `40` | Product | Commands. The kind is the ID of the command, and its reply is that plus 128 |
| `41` | Product | State records. The kind is 128 plus the ID |
| `42` | Product | Telemetry. The kind is 128 plus the ID |
| `43` to `FF` | | Reserved |

IDs of the product are 1 to 126, because kind 255 is `Refused` in every group.

### The messages of Auris

| Group | Kind | Message | Fields | Role |
|---|---|---|---|---|
| `00` | 1 | Hello | Protocol version 2 × `u8`, schema version 2 × `u8`, largest message that the app takes `u16` | none |
| `00` | 129 | Welcome | The same three of the device, then the role that the device remembers for this phone `u8` | |
| `01` | 1 | Prove | `bytes` of the proof | none |
| `01` | 129 | Continue | `bytes` of the proof | |
| `01` | 130 | Proved | Role `u8` | |
| `01` | 2 | GetDevice | Nothing | user |
| `01` | 131 | Device | ID, 16 bytes. Product `text`, name `text`, firmware version 3 × `u16` | |
| `01` | 3 | SetName | `text`, up to 32 bytes | owner |
| `01` | 4 | ForgetOthers | Nothing. Removes every phone but this one | owner |
| `01` | 132 | Done | Nothing | |
| `02` | 1 | Sync | Start number `u32`, revision `u32` | user |
| `02` | 129 | Synced | Start number `u32`, revision `u32` | |
| `03` | 1 | Take | Scope `u8`, time in ms `u16` | user, or owner if only an owner can use that lease |
| `03` | 2 | Release | Scope `u8` | user |
| `03` | 129 | Given | Scope `u8`, time in ms `u16` | |
| `03` | 130 | Released | Scope `u8` | |
| `03` | 131 | Ended | Scope `u8`. Number 0 | |
| `04` | 1 to 4 | Hello, Offer, Part, Finish | See `crates/ota-link` | owner |
| `04` | 129 to 132 | Status, Ready, Done, Refused | See `crates/ota-link` | |
| any | 255 | Refused | [Reason](#errors) `u8`, wait in ms `u32` | |

## Versions

There are two, each with a major and a minor number. The **protocol version** covers this page. The
**schema version** covers the messages of one product.

| Change | Allowed with |
|---|---|
| A new message, or a new field at the end of one | A higher minor number |
| A new value of an enum | A higher minor number |
| Anything else: another type, order, meaning, limit, or a removed field | A higher major number |

Hello and Welcome come first in each connection. The bytes of their versions never move, in any
version.

| Phone and device have | Then |
|---|---|
| The same major, any minor | They talk. The lower minor counts: the app offers only what the device knows |
| Another schema major | Groups `40` to `42` are refused with `Version`. All others work, so the device can still be updated |
| Another protocol major | Only Hello works. Everything else is refused with `Version`, and the app says which side is too old. An update then goes over the cable, or with an app that speaks the old major too |

The first Hello with the right protocol major counts, and a later one is refused with `NotNow`. After
one with another major, the app may send Hello again, with an older version that it also speaks. A phone
takes messages of at least 128 bytes. Hello with less is `OutOfRange`. The app takes at least the
largest message of its schema, because the device does not send a longer one than Hello allows.

Both sides follow these rules when they read:

- **Longer than known:** the rest is from a newer minor version, and is ignored.
- **Shorter than known:** allowed only if the message ends exactly where an older minor version
  ended. The missing fields get the defaults of the schema. Any other length is `Malformed`.
- **Unknown group or kind:** the device answers `Unknown`. The app ignores it.
- **Unknown value of an enum:** the device answers `OutOfRange`. The app shows it as unknown and
  goes on.
- **Order:** the values are read one after the other, and the first that is wrong decides. The limits of
  the schema come after that. So a message with a wrong length is `Malformed`, even if a number in it is
  too large.

The last field of an update message fills the rest of the message, and any other length is no
message there. So group `04` cannot grow like this, and a change there needs new kinds.

## Encoding

| | Fixed, made from the schema | CBOR | postcard | protobuf |
|---|---|---|---|---|
| `SetLight { level: 40, fade_ms: 500 }` | 3 bytes | 8 as a map with numbers as keys, 6 as an array | 3 bytes | 5 bytes |
| Code on the device | Copies bytes. No table, no `alloc` | A reader with types and lengths | Small, through `serde` | The largest reader of the four |
| New crates | None | None if hand-made, as the manifest of updates is | `postcard`, `serde` | A Rust crate and a compiler for `.proto` |
| Dart | Generated, with `dart:typed_data` and `dart:convert` only | A package exists | We know of no package that is maintained | Official package and generator |
| Bytes explain themselves | No, the schema is needed | Partly | No | Partly |
| Reads newer messages | Only new fields at the end | Yes | No, only by rules of our own | Yes |

The sizes count only the fields. Code sizes are not measured. The other rows are judgement, not
measurement.

**Recommendation: the fixed encoding.** It needs no crate, the update messages already look like
this, and both sides are generated anyway. Its price is the rule that fields are only added at the
end. The manifest of an update stays CBOR, because it is a signed file and not a message.

| Type | Bytes |
|---|---|
| `bool` | 1 byte, `00` or `01`. Anything else is `Malformed` |
| `u8` `u16` `u32`, `i8` `i16` `i32` | 1, 2 or 4 bytes, the lowest first. Negative numbers in two's complement |
| `enum` | 1 byte, the number from the schema |
| `text` | Length in bytes, `u8`. Then UTF-8, without a zero at the end |
| `bytes` | Length `u16`, then the bytes |
| `[type; n]` | n values, without a length. The type is a number, `bool` or an enum |

There is no padding. There are no floating-point numbers: a value has a unit, such as `mV`. There
are no 64-bit numbers and no lists of changing length, until a product needs them. One encoding for
each value, so both sides can compare bytes.

## The schema

One TOML file for each product, such as `messages.toml` beside `auris.toml`. The messages of Auris
are in a file of the same format, inside Auris. TOML because board files use it, and `tools/`
already has a reader for it. It begins with `schema = 1`, the version of the format, as those do.

```toml
schema = 1
name = "lamp"
version = [1, 1]

[[enum]]
name = "Mode"
values = { off = 0, steady = 1, blink = 2 }

[[command]]
id = 1
name = "SetLight"
role = "user"
lease = "light"
repeat = true          # doing it twice is the same as once
fields = [
  { name = "level", type = "u8", unit = "%", max = 100 },
  { name = "fade_ms", type = "u16", unit = "ms", since = 1, default = 0 },
]

[[state]]
id = 1
name = "Light"
fields = [
  { name = "mode", type = "Mode" },
  { name = "level", type = "u8", unit = "%" },
]

[[telemetry]]
id = 1
name = "Supply"
fields = [
  { name = "voltage", type = "u16", unit = "mV" },
  { name = "temperature", type = "i16", unit = "0.1 C" },
]

[[lease]]
id = 1
name = "light"
```

- `since` is the minor version that added the field. It needs a `default`, and stands behind all
  older fields. A message can have a `since` too, without a default, so that an app knows which devices
  have it. A new major version starts again without any.
- `max` and `min` are checked before the program sees the message. For `text` and `bytes`, `max` is the
  largest length in bytes, and has to be there.
- A command without `role` does not pass. Nobody gets a permission by forgetting a line.
- `reply` lists the fields of the answer, in the same way as `fields`. Without it the answer is
  empty.
- `reasons = { too_hot = 128 }` names the reasons of the product, from 128 up.
- Messages and enums are named like `SetLight`. Fields, values, leases and reasons are named like
  `fade_ms`, and Dart gets `fadeMs`. Words that Rust or Dart keep for themselves are refused,
  and so are names that the generated code uses, such as `LampCommands`. Two names that Dart would write in
  the same way, such as `zone_a_1` and `zone_a1`, count as double.

`auris protocol generate` (PRD, M6) writes:

| File | Holds |
|---|---|
| Rust | One struct or enum for each message, read and write without `alloc` and without `unsafe`, the largest size as a constant, the role and lease of each command |
| Dart | The same classes, read and write, and one function for each command. No packages |
| Test messages | Values and their bytes, good and bad ones, as a test in Rust and one in Dart. Both sides run them, which is gate C-02. The bytes are made without the code that they test |

`auris connect validate` (PRD, M6) refuses double IDs and names, a `since` in the wrong place, a
message larger than the limit, and a command without a role. Given the released file, it also
refuses a change that needs a higher version.

Until these two commands exist, `auris-schema` in `tools/schema` does their work.

The files say in their first line that they are generated, and hold the schema version. The build
fails if the Rust file does not fit the schema. That is built only for the messages of Auris, whose test
compares them.

## Requests and replies

1. The phone sends a request with a new number.
2. The device checks, in this order: length of the message and its number, major versions, group and
   kind, Hello and proof, role, fields, lease, room in the queue. The first check that fails decides the
   answer. So a number that still waits is `Malformed`, whatever else is wrong with the message. For `Take`,
   the role is checked after the fields, because the scope says which role is needed.
3. A command goes into the queue. The program takes it, decides, and answers. **It gets a typed
   value and never a pin** (PRD).
4. The device sends exactly one reply or `Refused`. Replies may come in another order, and the
   number says which is which.

A write that Bluetooth has confirmed says only that the frame arrived. Only the reply says what the
program did.

**A lost connection leaves a question:** did the last command happen? The app sends it again by
itself only if the schema says `repeat = true`. For all others it syncs first and shows the state.
So commands should name a goal (“level 40”) and not a step (“10 more”).

### Errors

| Reason | Name | Meaning | Send again? |
|---|---|---|---|
| 1 | Unknown | No such group or kind here | No |
| 2 | Malformed | Wrong length, index, number or value of a type | No |
| 3 | TooLarge | Longer than Welcome allows | No |
| 4 | Version | The major versions differ | No |
| 5 | NotProved | The phone has not proved the label code, or no Hello came | After the proof |
| 6 | NotAllowed | The role is too low | No |
| 7 | Closed | Nobody pressed the button in the last 60 seconds | After the button |
| 8 | Blocked | Too many wrong codes | After `wait` |
| 9 | Busy | The queue is full | After `wait` |
| 10 | OutOfRange | A field is outside its limits | No |
| 11 | NeedsLease | This phone does not hold the lease | After Take |
| 12 | LeaseTaken | Another phone holds it, or has asked for it. [The holder gets this too](#when-another-phone-asks) | After `wait` |
| 13 | NotNow | The program says no in its present state | After a change |
| 14 | Failed | The device tried, and it did not work | The person decides |
| 15 | OwnersPlace | This phone, or its address, is that of the owner, and it came without the phone key. The label code does not give that place | [What the app says](connect-pairing.md#only-the-phone-key-keeps-the-owner) |
| 128 to 255 | | Reasons of the product, named in its schema | |

`wait` is in milliseconds. 0 means that time alone does not help. An app shows an unknown reason as
`Failed`. The update messages keep their own `Refused` (kind 132) for reasons about the update.

### Roles

| Role | Number | Who |
|---|---|---|
| none | 0 | Every phone until its proof in this connection |
| user | 1 | Proved the code while the device had an owner |
| owner | 2 | The first that proved the code, while there was no owner. It keeps the role [only with its phone key](connect-pairing.md#only-the-phone-key-keeps-the-owner) |

The role in Welcome is what the device remembers, 0 for a phone that it does not know. It gives no right yet: that
starts with `Proved`. **It is only a hint**, because nothing has proved it.

**An app with a phone key for this device always tries that key first**, whatever role Welcome says. After the person has
removed the device in the Bluetooth settings of the phone, Welcome says none, and the key is still right. The app asks for the label
code only if it has no key, or if the device refuses the key.

There is one owner. The first proof writes the owner to flash before the device answers `Proved`. After that, the label code
never makes another owner. If the app of the owner loses its phone key, only a factory reset helps. If the
connection breaks at the first pairing just before `Proved`, the app [comes back with that key](connect-pairing.md#a-first-pairing-that-breaks-off).

An app may be in that case when Welcome says owner and it has no key for this device. **It must not simply tell the person to
reset**: somebody between phone and device can write that role into Welcome, and a reset erases the real owner. [What the app
says](connect-pairing.md#only-the-phone-key-keeps-the-owner). Without the stored Bluetooth keys, Welcome says none, and the
device refuses when the phone asks to prove the code, if Bluetooth knows the address. That refusal is `OwnersPlace`.

## State

State is what the device is now. The product divides it into small **records** in the schema. All
records share one counter, the **revision**. Each change of a record adds one, and the record keeps
that number. A record that is set to the value that it has did not change. At each start the device makes a
random **start number**, and the revision begins again at 1.

A state message holds the revision of the record, `u32`, and then its fields.

1. After the proof, the app sends `Sync` with the last start number and revision that it knows, or
   two zeros.
2. If the start number is the same, the device sends the records with a higher revision. Otherwise
   it sends all of them. It also sends all if the app names a revision that is higher than its own.
3. `Synced` ends this, with the numbers to keep. It comes once everything that was missing at the `Sync` has
   gone, also if more changes wait by then. If the start number is a new one, the app forgets the records
   that did not come.
4. From then on, each change is sent as it happens, until the connection ends.

**The lowest revision always goes first**, during a sync and after it. The app keeps the revision of
the last state message as its own, once it has `Synced`. In any other order, a break could make it
skip a record that was still waiting.

- State is never dropped, but steps can be skipped. If a record changes twice before it is sent,
  only the newer value goes out. So one mark for each record is enough memory, for each phone, and a slow
  phone cannot fill a queue.
- **A record that changes while it waits keeps its place.** The mark is its first change that the phone does
  not have. If it went to the end each time, a record that changes often would never be sent to a slow phone.
- So its value can be newer than its place. If another record still waits for a change in between, the message
  holds the older revision, that of the mark. After a break, that record may come once more. In all other cases
  the message holds the revision of the record.
- **When the counter is full**, after 4,294,967,295 changes, the device goes on as after a restart. The
  start number rises by one, the records are numbered from 1 again, and every phone gets all of them. A
  connected phone hears of the new start number at its next `Sync`.
- **A second `Sync`** while one is running takes its place, and the first gets `NotNow`.
- **A phone with another major schema** gets `Version` for `Sync`, because it could not read the records.
- The app never writes state. It sends a command, and the change comes back as state. So two phones
  always see the same.
- Until `Synced`, the app shows its old values as old.

## Telemetry

Telemetry is a stream of readings where a missing one does no harm. A message holds a count, `u16`,
the time since the start in ms, `u32`, and then its fields.

The queue has a fixed length. When it is full, the oldest reading goes (PRD). The count rises with
each reading that the program publishes, also with a dropped one, so the app can show the gap. The
count and the time wrap. After a reconnect old readings are not sent again. Both phones read the same queue,
each at its own speed.

If a value matters, it is state and not telemetry. Only a phone with a role gets telemetry, also if
another one has subscribed.

## Leases

Two phones must not steer the same thing at once. A command with `lease` in the schema works only
for the phone that holds that lease.

- One phone holds a scope at a time. `Take` again renews it, [until another phone asks for
  it](#when-another-phone-asks). The app does so at less than half of the time.
- The device sets the time: what the app asked for, but at most the limit. The clock of the phone
  does not matter.
- It ends at `Release`, when its time is up, or **when the connection ends**. It never survives a
  reconnect.
- The program is told when it ends, and brings what it controls into its safe state. After a lost
  connection, an output stays off until someone acts on the device. The PRD asks this of the
  reference program, and here it holds for every lease. A new lease does not turn it on again.
- Nobody can take a lease away, not even the owner. But nobody can keep one for ever while another phone
  waits. A stop button on the device always works, with or without a lease.
- The program is told of each end exactly once. **Until it knows, nobody gets that lease**, and `Take` is
  `Busy`. So a new holder never finds an output that the old one left on.
- A command can wait in a queue while its lease ends. So the lease is checked again right before the program
  does the command. It has to be the same lease: a command that came under an earlier one is refused, also if
  the phone holds a new one. A renewed lease is the same one.
- `Ended` goes to the phone that held the lease, if the time was up. After `Release`, the reply is enough.
- `Release` from a phone that does not hold the lease gets `Released` too. So a phone can send it again after a
  lost reply. If it was waiting for the lease, it does not wait any more. Otherwise nothing changes. A scope
  that does not exist, or a time of 0, is `OutOfRange`.

A lease prevents confusion. It is not a safety function: that belongs in the device, and works
without any phone.

### When another phone asks

**A phone cannot renew its lease once another phone has asked for it.** The owner decided this on 28 December
2026. The details were chosen while building:

| | What happens | Why |
|---|---|---|
| The holder wants to renew | It gets `LeaseTaken`, and `wait` is the time that it still has. It keeps the lease for that time | The holder knows that it holds the lease, so for it this reason can only mean that another phone wants it. The app can say: “Another phone wants to steer. 4 seconds left.” `Busy` and `NotNow` have other causes too. An app that does not know this rule stops steering too early, and never too late |
| The other phone | It gets `LeaseTaken` as before, and `wait` until the lease ends. Then it has the **next turn** | |
| At the end | The output goes off first, and the program hears of the end. Until then, everybody gets `Busy` | As at each other end |
| The holder is faster than the phone that waits | It gets `LeaseTaken`, until the other one came or its turn is over | Both were told the same time. Otherwise the faster one would win each time, and the other one would never steer |
| How long a request counts | For the `wait` that the phone was told, and 2 seconds more. At least 2 seconds after the program has heard of the end | The phone may come at that time, and the way over the radio takes some time. A slow program must not cost it its turn |
| The holder lets go early, or its connection ends | The turn still lasts as long as that. The phone that waits can take the lease at once, but nobody tells it. If it does not come, the old holder waits for up to 12 seconds | The phone was told to come later. If its turn ended before that, a holder that lets go and comes back at once would always win |
| The phone that waits disconnects, or sends `Release` | It does not count any more, and the holder can renew | |
| It never asks again | The lease ends once. After its turn, everybody can get it, and the old request does not count for the new lease | |
| It asks twice | The same as once. The first request counts, and its turn does not get longer | Otherwise asking again and again would keep the lease from everyone while nobody steers |
| Several leases | Each has its own next phone | |
| No proof, another major version, a role that cannot use the lease, a time of 0, or an earlier connection | It does not count, and is refused with its own reason | Who cannot steer must not end the lease of someone who does |

**A role that cannot use the lease** is new here: `Take` is `NotAllowed` for a user if only an owner has commands
that need that lease. Before, a user could take such a lease and keep the owner from it. For the same reason,
`Take` is `Version` for an app with another major version of the product's messages.

**Two phones that both want to steer take turns.** The output goes off at each change, and the new lease does not
turn it on again. A phone waits at most for one lease of the other one, and before that for the rest of its turn, if
it asks again when it was told to. An app that wants the whole time has to ask for all of it at once, because it may
not get more.

**A phone can ask only to annoy the other one.** It cannot take the lease away. If it never uses its turn, the
holder loses 2 seconds after each lease that runs to its end, and up to 12 seconds if it lets go early. If it uses
each turn, and both ask for the longest time, each steers a little less than half of the time. An app that asks for a
short time gets much less: with 1 second instead of 10, it can be 7 % of the time. All this needs a proof and a role,
so it is someone who has the label code. What helps is that the owner removes that phone with `ForgetOthers`, which the
door of `auris::connect` answers. A phone that keeps asking is not slowed down.

An app does this:

- It asks again after `wait`, or a little earlier. `Take` can come as often as the app likes.
- If the holder gets `LeaseTaken`, it says that another phone wants to steer, and shows the time that is left. It
  can go on until `Ended`, or let go early with `Release`. The other phone is not told of that. If it does not ask
  again before the time that it was told, letting go early helps nobody, and the old holder does not get the
  lease back any sooner.
- If the person no longer wants to steer, the app sends `Release`, also while it waits.

There is one place for the next phone, because there are two phones. With three, the third one is refused and not
remembered, so it has no promise that its turn comes.

## Limits

Fixed at build time (PRD). These defaults are for `micro`. The sizes of telemetry, state and leases are
those of the code, from a test. The others are calculated.

| Limit | Default | Memory |
|---|---|---|
| Phones connected at once | 2 | |
| Largest message, each way | 512 bytes | 2 × 1,024 bytes |
| Hello, because both proofs cover it and the device keeps it until then | 64 bytes. That of today has 10 | 64 bytes for each phone |
| Commands that wait | 4, of at most 128 bytes | 512 bytes |
| Telemetry that waits | 8, of at most 64 bytes | 560 bytes |
| State records | 16, together 256 bytes | 536 bytes: the records, their revisions and lengths, and the marks of two phones |
| Leases | As in the schema | 8 bytes, and 36 for each |
| **Sum**, with one lease | | **3,700 bytes** of the 8 KiB that the PRD plans |
| Requests without a reply, for each phone | 4 | |
| Phones that the device knows | 4 | In flash |
| Name | 32 bytes | In flash |

The sizes are those of whole messages, with the four bytes of their header. Only the 256 bytes of the
records are their fields alone. The schema allows at most 488 bytes for a message, so that sealing has
room.

512 bytes hold the largest offer of an update, which takes 4 + 64 + 256 = 324. An update then goes
in parts of at most 500 bytes, or 476 if messages are sealed with 24 bytes more. Its message `Ready`
can already ask for that. The update service itself asks for 1,024 today, so M7 has to change it.
To move 704 KiB in 4 minutes (U-03), 3 KiB each second have to arrive. C5 decides whether the bulk
channel is needed for that.

| Full | What happens |
|---|---|
| Commands | `Busy`, with a time to wait |
| Requests without a reply | `Busy` |
| Telemetry | The oldest reading goes |
| State | Never full, one mark for each record |
| Replies | The device takes no new request until there is room, and Bluetooth lets the phone wait |
| Connections | The device stops advertising until one is free |
| Known phones | A new phone gets `NotAllowed`. The owner removes others with `ForgetOthers` |

| Time | Default | Then |
|---|---|---|
| Pairing after the button | 60 s (target, PRD) | `Closed` |
| Encryption, after the connection | 30 s | The device disconnects |
| Hello, after encryption | 5 s | The device disconnects |
| Proof, from Welcome to its last message | 60 s, with time to type the code | The device disconnects. If the share of the phone had come, it counts as a wrong try |
| Proof, from the share of the phone to its last message | 10 s | The same. Nobody has to type here |
| Between two frames of a message | 5 s | The message is dropped |
| Reply, seen by the app | 5 s | The app says “not known” and syncs. It does not say “failed” |
| Lease | At most 10 s | The lease ends |
| Turn of the phone that waits for a lease | 2 s after the time that it was told | Every phone can get the lease |

**The limits for encryption, Hello and the proof are built** in `crates/connect`, which disconnects the phone.
A phone that proves nothing is disconnected after at most 95 seconds. If the device works on a part of its proof just then, the
connection ends with the answer, because the device may be storing the phone. The place is free
when the controller confirms that. A phone that does not answer can delay it by its supervision timeout, which it
chooses and which Bluetooth limits to 32 seconds. The 10 seconds within the proof are built in `crates/pairing`. Two limits were
added:

| Time | Default | Then |
|---|---|---|
| The phone takes no packet, while one is there for it | 4 s | The device [disconnects this phone](#what-the-way-over-bluetooth-had-to-decide). This is so in every Bluetooth program |
| A frame or the confirmation of a write waits for the Bluetooth host to take it | 5 s | The same. It can happen if the device has no memory for packets, or if the phone takes only one packet every few seconds while several wait |

The supervision timeout of Bluetooth has to be at least four times the longest flash erase (PRD). 4
seconds are proposed. The phone has the last word on it.

## Identity and owner

| What | Made | Kept in | Factory reset |
|---|---|---|---|
| Device ID, 128 random bits | Once, by `auris provision identity` (PRD, M6) | Factory data | Stays |
| What the label code is checked against, [247 bytes](connect-pairing.md#what-is-stored-where) | Once, with the label | Factory data | Stays |
| Name | By the owner | Settings | Cleared |
| Owner and known phones, with their keys | By pairing | Pairing keys | Cleared |

- The ID says nothing about the serial number, the address or the code. The PRD forbids to make the
  code from them, and this holds for the ID too.
- A factory reset needs someone at the device. How, for example a long press at the start, is up to
  the product. No message does it.
- Factory data is a region of 16 KiB in the PRD (section 5.1), which names the label code
  secret in it. The device ID is added here. It is apart from the settings, so clearing those leaves it alone.
- Nothing encrypts this region or `auris-storage` (phase 4). Who can read the flash can read the
  keys, and can use what the label code is checked against to try codes on a computer.

## Pairing

The [proposal for pairing](connect-pairing.md) has the messages, records and steps. It is agreed since 28 December 2026.

1. Someone presses the button. The device allows pairing for 60 seconds, and shows that with its
   light.
2. The phone connects. Its first use of the service needs encryption, so the phone pairs with LE
   Secure Connections and both keep the keys.
3. Hello and Welcome. The role is `none`.
4. The app asks for the code on the label, or scans it. `Prove` and `Continue` go back and forth as
   SPAKE2+ needs.
5. The device writes the phone, and the owner if there is none. Then it answers `Proved`.

| Rule | Proposal |
|---|---|
| Button not pressed | New phones get `Closed`. Phones that the device knows connect at any time |
| Wrong code | 3 tries for each press of the button. After 10 in a row, `Blocked`: 1 minute, then twice as long each time, up to 5 minutes. A right code starts the count again |
| When a try counts | **Before the device answers the share of the phone**, and after the count is in flash. That answer already shows whether the code was right, so a power cut after it must not give the try back |
| What a failure shows | From the share on, each one gets the same answer and counts the same |
| Two phones at once | One proof at a time, and one count for the device |
| Restart in between | The count survives, or turning the device off and on would reset it. The whole wait starts again, because no clock goes on. The count is a setting and not a pairing key, because each change of those erases two sectors. It needs room of its own, so that full settings cannot stop it |
| A proof that breaks off | Counts as a wrong try |
| Bluetooth pairing without the proof | The device forgets the keys when the connection ends |
| The connection breaks before the first `Proved` arrives | The app has stored its key and the device ID before. It [comes back with them](connect-pairing.md#a-first-pairing-that-breaks-off) |
| The app of the owner was installed again | Only its phone key keeps the role. Without it, a [factory reset](connect-pairing.md#only-the-phone-key-keeps-the-owner) |

A phone that comes back proves itself with a key that it got at the first proof, without the label.
That is part of the same choice.

### The label code

Established ways to prove a shared code. **SPAKE2+ is agreed.** It still has to be tried on iPhone and
Android, and measured on the ESP32.

| Method | For | Against |
|---|---|---|
| The code as a fixed Bluetooth passkey, 6 digits | No code of ours. Phones ask for it themselves | **Not suitable.** Bluetooth wants a new random passkey for each pairing. With a fixed one, a listener to one pairing can work it out, because each of the 20 rounds shows whether one bit was right. TrouBLE 0.7.0 only offers a random one for display |
| Bluetooth out-of-band data in a QR code | Made for this | iPhone apps have no public call for it, according to [Apple's forum](https://developer.apple.com/forums/thread/111428) |
| **SPAKE2+**, RFC 9383, on P-256 | Made for a device that stores only a check value and not the code. Smart home devices with Matter pair like this. P-256 is in the image already for pairing | The crate [`spake2plus`](https://docs.rs/spake2plus/) cannot use that P-256 and brings a second one, 57 KiB in all. It says itself that nobody outside has reviewed it. Without it, the device side is code of our own |
| SRP-6a, RFC 5054 | Old and widely used | Large numbers of 2,048 or 3,072 bits: slow, and more memory |
| CPace | Simple and modern | Not an RFC yet. [The draft](https://datatracker.ietf.org/doc/draft-irtf-cfrg-cpace/) is in its last review by the RFC Editor. Both sides hold the code or something as good |
| J-PAKE, RFC 8236 | Thread uses a form of it | More steps and more data |
| Noise or TLS with a shared key | Reviewed, and protects the messages too | Safe only with a long code of about 128 bits, which nobody types. It needs a QR code |

**SPAKE2+ on P-256** is an RFC, it lets a short code be safe, and the device does not store the code. The
crate was [tested on 28 December](connect-pairing.md#the-test-of-the-library), on a computer and in the
emulator. It is correct as far as we could see, but large, and not constant time on the ESP32. So the owner chose
a small device side of our own on the P-256 that is there. [It is built](connect-pairing.md#step-4-the-check-of-the-label-code), and
no outside expert has reviewed it. The phone needs an implementation too, and we have not looked for one in Dart.

For the code itself: at least 40 random bits, for example 8 characters from an alphabet of 32
without `0`, `O`, `1` and `I`, printed as text and as a QR code. The app turns it into the values of SPAKE2+
with a slow hash and a salt of the device, because 40 bits can be tried on a computer by someone who has copied
the flash.

### Why the link alone is not enough

Without a passkey, Bluetooth pairing encrypts the link but does not prove who is at the other end.
Someone near can use the 60 seconds to sit in the middle: he pairs with the phone and with the
device, and passes the proof on. The proof succeeds, since the real phone knows the code. After
that, he can read and change every command. This breaks gate C-04: he gets access without the code.

An app cannot see the keys of the link, so it cannot tie the proof to them. The established answer
is that the proof also gives both sides a key, and all later messages are sealed with it. The bit
for that is in the first frame. Before the proof `C0` is refused, and after it `80`.

**Recommendation: seal every message after the proof**, with the key of the chosen method and an
established cipher such as AES-CCM. TrouBLE already brings AES. From then on, each side refuses
a message that is not sealed. This page plans up to 24 bytes for each message, inside its largest
length, and leaves the rest to the choice and its review. Without it, the documentation has to
say that a relay during pairing is possible.

## Never sent, never logged

| | Sent | Logged on the device or in the app |
|---|---|---|
| Label code | Never, not even encrypted | Never |
| What it is checked against, and all keys | Never | Never |
| Content of `Prove` and `Continue` | Yes | Never |
| Device ID | To a phone with a role. Also in the proof with the label code, not sealed: to anybody who asks [while pairing is open](connect-pairing.md#a-first-pairing-that-breaks-off), for one counted try | Never in full |
| Name | Only to a phone with a role | Never in full |
| Fields of messages | Yes | Never by Auris. A product may log its own |
| Group, kind, number, length, reason | Yes | Allowed |

This also holds for crash records (PRD). A label code in a bug report is as good as the label.

## Threats

| Someone who | Can | Cannot |
|---|---|---|
| Listens near by | See that a device of this product is there, and how much it sends | Read messages |
| Has a radio, but not the code | Connect, and occupy one of the two places for up to [95 seconds, and 32 more](#limits) each time, and come back at once. Try codes after the button was pressed | Send a command or become the owner. [Keep the other phone waiting](#what-the-way-over-bluetooth-had-to-decide) by taking no packets |
| Relays during pairing | Break it off. Read and change messages if they are **not** sealed. Get [his own Bluetooth key stored](connect-pairing.md#a-relay-in-the-60-seconds) in place of that of the phone, also if they are sealed, and then use the values marked `paired` without the button. See the device ID. Drop `Proved`, so that the new phone [has to come back with its key](connect-pairing.md#a-first-pairing-that-breaks-off). Refuse that key too, so that the owner is only a user while he is there. Write the role owner into Welcome, or a refusal, so that an app without a key [speaks of a reset](connect-pairing.md#only-the-phone-key-keeps-the-owner). If the person does it, the real owner is erased | Read or change sealed messages, get a role without the label, or [take over from an owner](connect-pairing.md#what-a-relay-can-still-do), also if he has the label later |
| Sees the label and can press the button | Become a user, or the owner if there is none. As a user, steer for as long as he is connected if nobody else wants to. Otherwise a little less than half of the time if both apps ask for the longest time, and [much more](#when-another-phone-asks) if the other app asks for a short one. Take the place of a user if he was a relay when that phone paired, and stay a user | Take over from an owner, without a factory reset. That also holds if he was a relay when the owner paired |
| Has the device in his hands | Reset it. Read the keys from flash, while flash is not encrypted | Install firmware through Connect without a signature |
| Has the unlocked phone of the owner | Everything that the owner can | |
| Sends wrong bytes | Get errors, and be disconnected | Fill the memory, since every size is fixed |

Not solved: a strong radio can always block Bluetooth. And if the device keeps the same address,
others can recognise it again.

**There was one exception to the table until 28 December 2026.** Somebody who relayed the first pairing of the owner, and later
had the label code while pairing was open, could take over from the owner. That is closed: no label code and no Bluetooth
keys give the place of an owner that exists. [What it costs an owner](connect-pairing.md#only-the-phone-key-keeps-the-owner): if the
app loses its phone key, or never gets the first `Proved`, only a factory reset helps. It was tested with a simulated device, not over Bluetooth, and no outside
expert has reviewed it.

## What the tests have to show

**C-01.** 200 times: disconnect, reconnect, and compare. The ways to disconnect take turns: the
phone, the device, the radio out of reach, and a restart of the device.

- Each time the state of the app is equal to that of the device, also after changes while it was
  away.
- With the same start number, only the changed records are sent. After a restart, all are.
- A lease and its output are gone after each break.
- A command whose reply was lost is not sent again, unless it may be.
- A break in the middle of a message, of a sync and of a proof leaves nothing behind. Memory use is
  the same after the first and the last time.
- An unpaired phone gets no notification. Each request without a proof is refused with its reason,
  for every group and kind.

| Gate | From this page |
|---|---|
| C-02 | Rust and Dart write the same bytes for every test message, and read them. Each message is cut at every length, has each byte changed, and is too long. The frames are tested with an MTU of 23, 185 and 247 |
| C-03 | The power goes at every write of the owner, name and phones. A reset keeps the ID and the label code |
| C-04 | A wrong code, no code, a known phone after a reset, and a relay in the 60 seconds |

Rust and Dart, the messages and the sync are tested on a computer first, without a radio. The way over
Bluetooth is tested there too, in `crates/auris/tests/connect.rs`, with the real host on both sides.

### What of C-01 is tested

A simulation in `crates/protocol/src/tests/simulation.rs` has one device and two phones, and moves every
message as frames. It makes 200 disconnects of the four kinds in turn, with changes from fixed random numbers,
and does this four times. Both phones want the same lease, ask for it at any time, and lose interest again. In two of them the clock wraps on the way. A third of the breaks is followed by
another one before all is well. A second test breaks the connection after each single frame of a Hello, a
sync, a lease and three commands, in each of the four ways.

| Of C-01 | Now |
|---|---|
| The state of the app is that of the device | Compared after each break, for both phones |
| Only changed records with the same start number, all after a restart | Compared with a count that the test keeps itself |
| A lease and its output are gone after each break | Checked in each step, also that each end comes once |
| [No renewal while another phone waits](#when-another-phone-asks) | Compared at each `Take` with a count that the test keeps itself, from the waits that the phones were told. Also that the output is off before the next phone gets the lease |
| A command is not sent again, unless it may be | Counted, also with lost replies |
| A break leaves nothing behind | In a message and in a sync. In a proof with the real Bluetooth host, [after each packet](connect-pairing.md#step-7-all-parts-together) |
| Memory use is the same | Every size is fixed. A place that is not given back would stop the third connection |
| An unpaired phone gets nothing | All 65,535 other groups and kinds are refused. No state and no telemetry go out |

This simulation has no Bluetooth, no chip and no proof. It gives the phones a role in a way that no program has.

**A second test has all parts together**, `crates/auris/tests/reconnect.rs`: the real Bluetooth host for the device and both phones,
the proofs, sealing, state and leases through `auris::connect::Shared`. Only radio, flash and phones are simulated. It makes at least
200 breaks at random moments and prints its seed. `AURIS_SEED` takes another one. The device restarts in between, also by a power cut.

| After each break | |
|---|---|
| The phone comes back | It proves its key, and has the same role |
| State | What the app has is what the device has, for both phones |
| Output | The motor never runs without a lease, looked at after each step |
| Old commands | None is done twice, and none after the end of its lease. An old message that is sent again ends the connection |
| A phone that is not paired | Each request is refused, also while the other phone is away, encrypts, says Hello, proves its key or the label code, syncs, or is ready. The test fails if one of these stages was never there |

Nine rules were broken on purpose, such as a lease that stays after the disconnect. Each time the test failed. For three of them only
after the test was improved.

The same file has a program that drops its sessions before their end, three times. The next phone at that place gets the state, and the lease of
the last one ends then. A third test, `crates/auris/tests/third_phone.rs`, has a device with `connections = 3`. State, leases and proofs have
places for two phones, so the third one gets its Welcome, and a refusal for everything else. The test looks that the lease of another phone
ends in time meanwhile. In the first version it did not: the program went round without waiting until the time for Hello was over.

`examples/esp32/connect-test` does it inside one chip, with one phone, and compares heap and stack. After each disconnect the phone comes back
once completely: it gets its role, and compares the state. It did so after 2,400 disconnects in the emulator and 900 on an ESP32, and the heap
stayed the same. [All numbers](../benchmarks/connect-reconnect-esp32.txt).

**With an iPhone over the radio**, 200 breaks [passed in one run](../benchmarks/connect-iphone-a824060a.txt): by the phone, by the device, and by a reset of the device.

Another 200 [without a reset](../benchmarks/connect-iphone-37b3d6fb.txt) left the memory of the radio as it was after the tenth. Five times
somebody carried the iPhone away until the connection timed out, and it came back with its key and the state.

**C-01 is reached**, in three runs together and not in one where all four ways take turns. Over the radio, five kinds of requests without a proof
were tried. All others were refused on a computer. iOS gives an app in the background answers only if it asks for that with `bluetooth-central` in its settings. Without it, the app misses sealed messages and has to connect again.
[An Android phone](../docs/android-as-phone.md) also passed 200 breaks, with the phone side of the protocol on a Mac.

## Examples in bytes

All numbers are hex. They follow the schema [above](#the-schema). None is sealed.

**Advertising:** the flags, then the UUID of the service with its lowest byte first.

```hex adv
02 01 06  11 07  1F 17 53 00 BA 3A 4F AD 72 43 FD 29 01 00 F3 69
```

**Hello**, number 1: protocol 1.0, schema 1.1, up to 512 bytes. `80 0A 00` is the frame: first,
length 10.

```hex hello
80 0A 00  00 01 01 00  01 00  01 01  00 02
```

**Welcome:** the same versions and limit. The device remembers this phone as the owner.

```hex welcome
80 0B 00  00 81 01 00  01 00  01 01  00 02  02
```

**SetLight**, number 7: level 40, fade 500 ms. Then its empty reply.

```hex set-light
80 07 00  40 01 07 00  28  F4 01
```

```hex set-light-reply
80 04 00  40 81 07 00
```

**The same from an app with schema 1.0**, which does not know the fade. The device uses the default,
0.

```hex set-light-old
80 05 00  40 01 07 00  28
```

**Refused:** number 8 asked for level 200, which is `OutOfRange` (10). Number 9 found the queue
full, `Busy` (9), and may come again after 100 ms.

```hex out-of-range
80 09 00  40 FF 08 00  0A  00 00 00 00
```

```hex busy
80 09 00  40 FF 09 00  09  64 00 00 00
```

**A long message with an MTU of 23.** SetName, number 10, with “Reading light by the door”: 30 bytes
in two frames.

```hex set-name-1
80 1E 00  01 03 0A 00  19  52 65 61 64 69 6E 67 20 6C 69 67 68
```

```hex set-name-2
01  74 20 62 79 20 74 68 65 20 64 6F 6F 72
```

**Sync after a break**, number 11. The app knows start number `E4913A5C`, revision 41. One record
has changed since: `Light` at revision 42 is steady, at 40%.

```hex sync
80 0C 00  02 01 0B 00  5C 3A 91 E4  29 00 00 00
```

```hex state
80 0A 00  41 81 00 00  2A 00 00 00  01  28
```

```hex synced
80 0C 00  02 81 0B 00  5C 3A 91 E4  2A 00 00 00
```

**Take the lease** `light` for 5 seconds, number 12. The device agrees.

```hex take
80 07 00  03 01 0C 00  01  88 13
```

```hex given
80 07 00  03 81 0C 00  01  88 13
```

**Telemetry:** reading 258, 60 seconds after the start, 3,712 mV and −0.5 °C.

```hex telemetry
80 0E 00  42 81 00 00  02 01  60 EA 00 00  80 0E  FB FF
```

**A part of an update**, number 13: release `CBF43926`, offset 4,096, and the bytes `DE AD BE EF`.
After the group, it is the message of `crates/ota-link`.

```hex update-part
80 10 00  04 03 0D 00  26 39 F4 CB  00 10 00 00  DE AD BE EF
```

## What C1 has to find out first

The first three have answers now, from the source of TrouBLE 0.7.0 and from tests with the real host on
the computer and in the emulator. No phone and no radio took part. The others need them.

**How to refuse a new pairing outside of the 60 seconds.** TrouBLE has no call for it, and answers each
request by itself. `set_bondable` only says whether keys are kept. To disconnect after a pairing would be too
late, because the link is encrypted by then. So our own package below the host does it, `crates/bluetooth`,
where every packet passes. A pairing can only begin with one message, the Pairing Request, of 7 bytes on
channel 6. Outside of the time, its kind is changed to one that does not exist. The host itself then answers
"Pairing Failed, Command Not Supported", and its state stays as it was. A test shows that a phone is refused
twice, then pairs within the time, and is refused again on the next connection.

- A pairing that began within the time may end after it.
- A phone with a key that the device still has does not send this message, so once keys are stored, it can
  come back at any time.
- A program says when, with `allow_pairing_until`. Before the first call, nobody can pair.
- What an iPhone and an Android phone show when they are refused was not tried.

**Private addresses.** TrouBLE can use them: `enable_privacy` takes an identity key, and the controller then
makes a new address from it, every 15 minutes if nothing else is set. Only a phone that has this key from an
earlier pairing recognises the device again. So the key has to outlive a restart, and so does the phone's.
We store neither yet, so this is not built: a paired phone would not find its device again. What stays open is
whether the controller of the ESP32, Bluetooth 4.2, does its part. One command that the host sends for
stored phones, Set Privacy Mode, came with Bluetooth 5.0, but the host goes on if it fails.

**Two connections and their memory.** They work in the test: two phones, connected at once, one paired and
one not. The host takes 896 bytes more for the second in the `bluetooth` example. They share the 16 packets
of 255 bytes. The controller is set up for 3 connections already, also in the hour with the iPhone. How much of
its heap of 48 KiB a second phone takes while it is connected needs the board. In that hour, one phone and the
rest took at most 11,328 bytes.

What is still open:

- That iPhone and Android ask to pair at the first use, and what they do after a factory reset, when
  only the phone has the old keys.
- The MTU that each phone really asks for, and the supervision timeout that it accepts. The device can take
  244 bytes in one notification, and the host cuts off what is longer without a word. So our interface
  refuses it.
- The heap of the radio with two phones, and private addresses on the real controller, as said above.

## What C4 had to decide

This page left these open. For the first six, the smallest safe answer is built, and is described in its
section. The owner can still change each of them. **The owner decided the seventh** on 28 December 2026.

| | Question | Built |
|---|---|---|
| 1 | "The lowest revision first" starves a record that changes all the time while the phone is slow. What then? | It keeps its place, and its message can hold the revision of the older change |
| 2 | What if the revision counter is full? | The same as a restart, with the start number raised by one |
| 3 | What if another `Take` comes before the program knows that the lease ended? | `Busy`, for 100 ms |
| 4 | Does `Release` need the lease? | No. It gets `Released` and changes nothing |
| 5 | What does `Sync` get from a phone with another major schema? | `Version` |
| 6 | What does a second `Sync` do while one is running? | It takes the place of the first, which gets `NotNow` |
| 7 | May a phone renew its lease for ever, while another one waits? | **No.** Once another phone has asked, the lease ends at its time, and that phone is next. [The details](#when-another-phone-asks) |

For the seventh, there were four ways, and the second was chosen:

- It stays. Then only a stop button and `ForgetOthers` help. The button gives the owner no lease. The door of
  `auris::connect` answers `ForgetOthers`, which also removes all other phones.
- **Chosen: no renewal once another phone was refused.** Then the wait is at most the limit, for everyone. Two phones
  that both want the lease take turns, and the output goes off at each change.
- A limit for the whole time. The wait has an end, but a long one, and the output goes off even if nobody
  else waits.
- The owner can end the lease of a user. It ends like any other: the output goes off first, and then the
  owner can take it. This needs a new message or a new meaning of `Take`.

## What the way over Bluetooth had to decide

`crates/connect` joins the messages with the Bluetooth of the `auris` package. It is a package of its own, so
that the messages need neither Bluetooth nor a clock, and that a program with only Bluetooth does not hold them.
The owner has not agreed to these answers yet:

| | Question | Built |
|---|---|---|
| 1 | When does the time of a stage start? | Encryption with the connection. Hello when the connection is encrypted. The proof with Welcome. Only the first time counts, so pairing again or a second Hello gives no more time |
| 2 | What if a phone takes no packets? | The device disconnects it after 4 seconds in which something was there for it. If it asks more and more, at once. The other phone notices nothing, if the controller has at least 3 places for each phone |
| 3 | What if the phone has not subscribed to the replies? | The device refuses the write, with the Bluetooth error 0xFD, and takes nothing. The app subscribes and can then say Hello |
| 4 | When does the device take the next write? | When the answer before it is with the Bluetooth host |
| 5 | What may a program send to a phone without a proof? | Nothing. Its code for writing a message is not even called |
| 6 | How long may a Hello be? | 64 bytes. A longer one gets `TooLarge` |

**A phone that takes no packets harms only itself.** Before, it stopped the one queue of the Bluetooth host for all
phones, and the good phone could be the one that was disconnected. The package for Bluetooth now counts the packets of
each phone, gives each a share, and [ends the one that takes nothing](bluetooth-api.md#when-a-phone-takes-nothing).
That also holds for a phone that has not paired.

**The end of a phone is noticed at once**, with its real reason, also while a frame or a write waits. So its place is
free, and it can come back.

**Nothing gets lost if the program gives up `next`.** Each write of the phone is confirmed or refused.

**Why the device looks whether the phone has subscribed.** Hello counts only once on a connection. Without a
subscription, Welcome went nowhere, the phone could not ask again, and heard nothing until it was disconnected after a
minute. The app has to subscribe first, but an app can get the order wrong, and a phone can lose its subscription.
So this was decided:

- The device checks it for each request frame, before anything else reads the frame. So a refused Hello is not used up.
- It refuses the write with an error that Bluetooth has for this: 0xFD, "Client Characteristic Configuration
  Descriptor improperly configured". The format of the messages does not change, and the app hears it at once.
- The value for requests is only for writes with an answer, so an app that follows this always hears the error.
- To keep Welcome until the phone subscribes was the other way. It needs memory and one more state for a mistake that
  the app can simply correct.
- Telemetry and state need no check. They are not sent to a phone that has not subscribed.

**The program and the phone take turns.** If the program always has something to send, one write of the phone is
taken after each time. If there was no room for something, the program is told when there is.

## Left out on purpose

More roles than two, handing over ownership, a list of the known phones, guests with an end date,
lists and 64-bit numbers in messages, several schemas in one device, and a way to reach a phone that
is not connected. Each can come later with a higher minor version. Wi-Fi and other links are M9.

## What the owner decided

Agreed on 28 December 2026, all eight as recommended.

| | Question | Decision |
|---|---|---|
| 1 | Which method proves the label code? | SPAKE2+ on P-256, after its review and a size test |
| 2 | May its crate be added? It is new, and has had no outside review | Only in a throwaway spike for now. Whether Auris uses it is decided after that. The spike is done: [its result](connect-pairing.md) |
| 3 | Are messages sealed between app and device as well? | Yes. Without it, C-04 does not hold against a relay |
| 4 | How long is the code? | 8 characters, 40 bits, and a QR code |
| 5 | Which encoding? | The fixed one, made from the schema |
| 6 | Are two roles enough for v0.1? | Yes, owner and user |
| 7 | How many phones at once? | 2, if the memory allows it. Otherwise 1, and leases stay for later links |
| 8 | Who does the security review, and when? | Someone outside, after the method is chosen and before M6 ends |

Later on 28 December 2026 the owner decided four more, about pairing and sealing. [The list with what is built](connect-pairing.md#what-the-owner-has-decided):

- An app of the owner that lost its phone key does not become the owner again with the label code. That needs a factory reset.
- A known phone may renew its Bluetooth keys without the label code. An owner who did that and later loses the data of the
  app needs a factory reset too.
- Messages are sealed with AES-CCM of our own, with AES-128.
- What the label code is checked against comes from the code as RFC 9383 recommends.
