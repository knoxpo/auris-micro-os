# Proposal: pairing, permissions and ownership

Status: **agreed on 28 December 2026**, all eight recommendations at the [end](#what-the-owner-has-decided), and four more
questions on the same day. On **29 December 2026** the owner agreed to one more:
[the device sends its ID one message earlier](#a-first-pairing-that-breaks-off). Built are step
1, the start of step 2, step 3 in `auris::bluetooth`, [step 4](#step-4-the-check-of-the-label-code), the check of the
label code, [step 5](#the-proof-of-a-known-phone), the proof of a known phone, step 6, [sealing](connect-sealing.md), and
[step 7](#step-7-all-parts-together), which joins them with the messages and with Bluetooth. **It ran on a computer, in the emulator
and, with a simulated phone and without the radio, [on the ESP32](../benchmarks/connect-test-esp32.txt)**. Not with a real phone. **No
outside expert has reviewed any of this, so do not rely on it.** It follows the [protocol of Auris Connect](connect-protocol.md).

## The test of the library

`spake2plus` 0.1.0 was tried outside the repository, on a computer and in the ESP32 emulator. **Nothing ran
on an ESP32.** Times are estimates: the emulator counts instructions, and an ECDSA check with 25.2 million of
them takes 159 ms on the ESP32.

**It is correct as far as we could see.** It gives the values of RFC 9383, and in 200 random cases the same as
a second version that we wrote in Python from the RFC. It refused every wrong code, bad point and replay that
we tried. It needs neither `std` nor `alloc`.

| Device side | `spake2plus` | Our own, a sketch |
|---|---|---|
| Flash, Bluetooth example | +57.0 KiB | +21.6 KiB |
| Flash, the same with the signature check of updates | +46.1 KiB | **+5.7 KiB** |
| Static memory | 0 | 0 |
| Stack in the emulator | 7,712 bytes | 4,620 bytes |
| Instructions | 67.9 million | 64.9 million, or 41.1 with two points stored |
| Time, estimated | 0.43 s | 0.41 s, or 0.26 s |

The sketch only passes the test values of the RFC. It has no steps, no error handling, and does not wipe
secrets. So the finished code will be larger.

What speaks against the package:

- **A second P-256.** It needs `p256` 0.14.0. Auris and TrouBLE have 0.13.2, and TrouBLE 0.8.0 asks for that
  too.
- **Secrets stay on the stack** after a good proof: `w0`, the shared key and both confirmation keys.
- **It is not constant time on the ESP32**, though it says so. The compiler makes branches out of carries.
  The number of cycles differs by about 0.03% between random secrets. **The same is true for `p256` 0.13.2**, so our own
  code would not cure it.
- One author, one release, no outside review.

## The way that was chosen

**Write the device side ourselves, on `p256` 0.13.2 and `sha2`, which Auris already uses. Take `spake2plus`
only as the partner in tests.** The method stays SPAKE2+ of the RFC, and P-256 stays that of the package.

**Its price:** protocol code of our own that needs the outside review before anyone relies on it. By estimate,
200 to 400 lines with tests. The old `crypto-bigint` 0.5.5 stays, for which there is an advisory about time
differences (RUSTSEC-2026-0387). [What it means here](#a-notice-about-the-library-for-p-256).

The other way is to use the package: less protocol code of ours, for 46 to 57 KiB of flash. The PRD expects 16
to 70 KiB to be left for the label code check and everything unforeseen. The try counter, the check of the random
numbers and the wiping would be our work there too.

## What the person does

**The first phone**

1. Press the button. The light shows that pairing is open for 60 seconds.
2. Choose the device in the app, and allow Bluetooth pairing when the phone asks.
3. Scan the QR code on the label, or type the 8 characters.
4. The app shows “You are the owner”.

**A second phone** does the same and becomes a user. **A phone that comes back** does nothing.

The label shows `K7RM-4XPC` and a QR code with `AURIS:1:K7RM4XPC`. Those 16 characters fit into the smallest
QR code. The alphabet is `A` to `Z` and `2` to `9` without `O` and `I`. The app takes small letters, and leaves out
spaces and the hyphen. It says at once that `0`, `O`, `1` and `I` never occur, which costs no try.

The QR code does not say which device it belongs to, because the device does not advertise anything that
others could recognise. If two devices are open at once, the light shows which is which.

## The messages

Hello and Welcome come first, as in the protocol. `Prove`, `Continue` and `Proved` stay as they are. The
first byte of the proof names the step. All sizes are those of the field `proof`.

**With the label code.** The phone is the prover of the RFC, and the device the verifier.

| | From | Message | Proof | Bytes |
|---|---|---|---|---|
| 1 | App | Prove | `00` | 1 |
| 2 | Device | Continue | `00`, cost of the password hash (3), salt (16) | 20 |
| 3 | App | Prove | `01`, shareP (65) | 66 |
| 4 | Device | Continue | `01`, shareV (65), confirmV (32), device ID (16) | 114 |
| 5 | App | Prove | `02`, confirmP (32) | 33 |
| 6 | Device | Proved | The role. The first sealed message | |

- The app makes `w0` and `w1` from the code and the salt with a slow hash. It **refuses a cost below a fixed
  limit**, or a false device could ask for a cheap one.
- The context of the RFC holds a fixed name with a version, the bytes of Hello and Welcome, the cost, the
  salt and the device ID. So nobody can change them unseen. [The exact bytes](#the-bytes). The app gets the ID in message 4, and
  [stores it with its key](#a-first-pairing-that-breaks-off) before message 5. The salt is different for each device too. The names are `auris app` and `auris device`.
- The app checks confirmV before it sends confirmP. It never confirms first, or a false device could try
  codes on a computer.

**With the key of a known phone.** The first proof gives both sides a shared key. From that, each calculates a
phone ID and a phone key with HKDF. The shared key and the phone key are never sent.

| | From | Message | Proof | Bytes |
|---|---|---|---|---|
| 1 | App | Prove | `10`, phone ID (16), random number (32) | 49 |
| 2 | Device | Continue | `10`, random number (32), HMAC over all so far (32) | 65 |
| 3 | App | Prove | `11`, HMAC (32) | 33 |
| 4 | Device | Proved | The role, sealed | |

This is the pattern AKEP2 of Bellare and Rogaway (1993), with HMAC-SHA256. HMAC covers Hello and Welcome too.
It takes no P-256. Its price: who gets the key later can also read older messages, if he recorded them and got past the
encryption of Bluetooth.

**Sealing.** Each connection gets two new keys, one for each direction. A sealed message holds a counter (4) and a
tag (16), so 20 of the 24 bytes that the protocol keeps free. The counter only goes up, separately for each
characteristic. After `Proved`, each side refuses what is not sealed.

**The nonce has to hold the characteristic as well as the counter.** Reply and Telemetry go in the same direction, so
they use the same key, and each counts from 1. With the counter alone, the first message of both would have the same key
and the same nonce. AES-CCM must never use that pair twice: whoever sees both messages learns how their contents
differ. So this is required. How the characteristic is written into the nonce is in [the page about sealing](connect-sealing.md).

## Rules for the device

The test showed that the first four are needed with any library:

1. **Count first.** The device stores the count plus one, and waits until it is in flash. Only then does it look at
   shareP. Its answer already tells the app whether the code was right, so a power cut must not give the try back.
2. **All failures look the same.** From shareP on, each one counts and gets `NotProved`: a wrong code, a
   point that is none, a break. In `spake2plus`, one special share gives another error exactly when a guess is right.
3. **No random numbers, no proof.** `random::fill` leaves zeros when it fails. With them, shareV would give away
   `w0`.
4. **Wipe.** The device clears its secrets and the stack that it used, also after a failure.
5. **One proof at a time**, for the whole device. The other phone gets `Busy`. A proof begins with shareP and has 10
   seconds up to confirmP. While a person types the code, nobody is kept out.
6. **The answer to shareP leaves after 0.5 s**, or after a multiple of that if the calculation takes longer. That hides
   most of the time differences.
7. The calculation runs in three pieces of at most 0.09 s (estimate), and Bluetooth goes on between them. So it needs
   no thread of its own.

### Limits on tries

| | Rule |
|---|---|
| For each press of the button | 3 tries. A right one closes the 60 seconds too |
| In a row | After 10, the device waits 1 minute, then twice as long after each further one, up to the longest wait |
| After a restart | The 60 seconds are over. The whole wait starts again, because the device has no clock that goes on |
| A right code | Stores the phone first, then sets the count to 0 |
| The settings are damaged or cannot be read or written | No pairing with the label. Never “0 tries”. Only settings that are really empty count as 0. The store remembers a loss through restarts, so this lasts until all settings are cleared. Who may do that, and how, is open |
| A known phone with a wrong key | Does not count. Nobody can guess 256 bits, and strangers could block the owner like that |

The longest wait is 5 minutes. So a year has room for about 105,000 tries, which find a code with a chance of
1 in 10 million, and only if someone presses the button all year.

**Its price:** someone near can use up the tries, and so keep a new phone out until the wait is over. Known phones
do not notice.

### If someone copies the flash

He has the keys of all known phones, and can try codes on a computer without a limit. A factory reset makes the
keys worthless, but the code stays as long as the label. So the hash has to be slow and need much memory.
`scrypt` with 64 MiB took 0.15 s of one core on our computer (OpenSSL, `N` = 65,536, `r` = 8, `p` = 1). All 2⁴⁰
codes would take one core about 5,300 years. Many computers together are faster, so **this delays, and does not
prevent**. Only encrypted flash does that.

Graphics cards are much faster than one core: [the calculation](connect-label-keys.md#if-someone-has-stolen-the-record), and the exact way from the code to the keys.

## What is stored where

Sizes are calculated from the format of `crates/storage`, not measured.

| What | Where | Bytes | Factory reset |
|---|---|---|---|
| Device ID | Factory data | 16 | Stays |
| Cost, salt, `w0`, `L`, and `w0*M` and `w0*N` | Factory data | 247 with a version | Stays |
| Each known phone: role, phone ID, phone key, and its Bluetooth keys and address | Pairing keys | 89, or 112 in flash. 448 for four | Cleared |
| Count of tries | Settings | 1, or 32 in flash | Stays |
| Name | Settings | Up to 32, or 48 in flash | Cleared |

- Factory data has [its own format](../crates/pairing/src/factory.rs). Each of the two copies has a sector of its own and a checksum. The program
  only reads it.
- **A phone is one record**, with its role. So a power cut leaves the whole phone or none, and never an owner
  without a key. The owner is the phone with that role.
- **`crates/storage` has room for this.** Of each kind, it keeps six keys and 496 bytes for the system. The lowest epoch of
  updates takes two keys and 64 bytes of the settings, Connect three keys and 112 bytes there, and five keys and 480 bytes
  among the pairing keys. So a program with full settings cannot stop the counter.
- If damage took one of the pairing keys and no owner is found, no new phone becomes the owner before a factory
  reset. The lost one may have been the owner.
- **On the phone:** the phone ID and key, in the key store of iOS or Android. The app stores them before it sends
  confirmP, together with the device ID. If the connection breaks before `Proved`, [it comes back with
  them](#a-first-pairing-that-breaks-off).

### Factory reset

Someone holds the button while the device starts, or whatever the product chooses. No message does it.

1. All phones are disconnected.
2. A mark takes the place of the name. From this write on, the reset is finished after a power cut, also if
   the device had no name.
3. All pairing keys are erased, then the settings of the product, and the mark last. Nothing of
   the mark stays in flash. Otherwise one wrong bit could bring it back, and the next start would erase all phones.
4. The device restarts. If it finds the mark, it does step 3 again. While the mark is there, no
   phone can pair and nobody can set a name.

The product uses `clear_owner` for its own settings, and not `clear`, which would also remove the count of tries.
Who knows the label can pair again after the button. The app has to say so to someone who sells the
device.

## What each role may do

| | none | user | owner |
|---|---|---|---|
| Hello, Prove | yes | yes | yes |
| Read the device, sync, telemetry | | yes | yes |
| Take and release a lease | | yes, if a user has a command that needs it | yes |
| Commands of the product with `role = "user"` | | yes | yes |
| Commands with `role = "owner"` | | | yes |
| Set the name, remove all other phones | | | yes |
| Install an update | | | yes, if it is signed |
| Open pairing, factory reset | Only at the device | Only at the device | Only at the device |

`Connection` in `crates/protocol` already checks the role of each request. The owner has no right to a lease that a user
holds. But once the owner has asked for it, the user [cannot renew it](connect-protocol.md#when-another-phone-asks), and
the owner is next. The same holds the other way round.

## Two phones, and coming back

- Each connection has its own `Joiner`, `Connection`, keys and counters. They share the leases, the state, the
  count of tries and the one proof.
- The device knows up to 4 phones. If all places are taken, a new one gets `NotAllowed` at step 1, before it can
  use up a try.
- `ForgetOthers` erases the other phones first, then ends their connections, then answers.
- **A phone that comes back** connects at any time: encryption with the stored Bluetooth keys, Hello, Welcome,
  the proof with its key, `Sync`. It gets no lease back.

| If | Then |
|---|---|
| The app was installed again | **A user:** button and label. He keeps his place, if the connection uses the stored Bluetooth keys. In a new Bluetooth pairing anyone can claim an address, so that alone is not enough. **The owner:** `OwnersPlace`. [He needs a factory reset](#only-the-phone-key-keeps-the-owner), unless the app still has its phone key |
| The phone has forgotten the device in its Bluetooth settings | Button, but no label: the app still has its key. The new Bluetooth key can only be stored after that proof. `auris::bluetooth` does not give it out yet |
| The same, and the data of the app is gone too | Refused, although the label code is right: [the address belongs to the old record](#what-a-failure-does). A user gets `NotAllowed`, and the owner can remove him with `ForgetOthers`. The owner gets `OwnersPlace`, and needs a factory reset. If the list is full, that is so only if the program [passes on what Bluetooth says](#only-the-phone-key-keeps-the-owner). Otherwise the owner gets `NotAllowed` too |
| The connection or the power breaks at a pairing, after the device has stored the phone and before the app has `Proved` | The app [comes back with its key](#a-first-pairing-that-breaks-off), as the owner or as a user. If the device had not stored it yet, button and label |
| The device was reset | Button and label. The person may have to remove the device in the Bluetooth settings of the phone first. To be tried |
| The owner has lost his phone | Factory reset |
| The owner has a new phone | With button and label, it becomes a user. It is the owner only after a factory reset, or if the phone key came along from the old phone. Whether a phone copies it was not tried |
| The device was bought used, and nobody has reset it | Factory reset first. Without it, the buyer becomes a user, and the owner is still the seller. If the list is full, the buyer gets `NotAllowed`, and there is no owner near who could remove phones. So the app has to name the reset there too |
| A phone was given away or sold | The phone of a user: the owner uses `ForgetOthers`. That removes all other phones, and those that stay in use pair again. The phone of the owner: factory reset |

## What the other two parts have to offer

Read on 28 December, while both were still being built. `connect-messages` was at commit `66e941a`.
`connect-bluetooth` was at `50d721c`, with changes that were not committed.

| Part | Is there | Missing |
|---|---|---|
| `crates/protocol` | `Prove`, `Continue`, `Proved`, roles, one answer for each request | `Prove` gets `Unknown`. It has to reach the pairing code, and be answered by `Continue` or `Proved` |
| | `Verified`, which a phone needs for its role. No program can make one now | A way to make one from a `Paired` and the keys of the connection, and from nothing else |
| | 24 bytes free for sealing | `Joiner` refuses `C0`, `Frames` only writes `80`. After `verify`, both have to use only `C0` |
| `auris::bluetooth` | `allow_pairing_until`, which is the button | |
| | Values with up to 244 bytes, `notify`, `longest`, two connections | |
| | `Event::Paired`, and since step 3 also `Phone::key`, `Device::know` and `Event::Known` | A way for the program to replace the key of a known phone after a proof. Until step 5 it has to forget the old one first |

## A notice about the library for P-256

`p256` 0.13.2 uses `crypto-bigint` 0.5.5. The notice
[RUSTSEC-2026-0387](https://github.com/rustsec/advisory-db/blob/main/crates/crypto-bigint/RUSTSEC-2026-0387.md)
says that some calculations of `crypto-bigint` can take a different time for different secrets, before 0.7.6. To
check the signature of an update, no secret is needed. The check of the label code does have secrets, so we looked at which
calculations it reaches: in the source, and in the program `pairing-test` for the ESP32, where the debug information
names the source of each instruction.

| What the notice names | Does our check reach it with a secret? |
|---|---|
| Subtraction | **Yes, for one purpose.** It compares a number with a fixed limit: `y`, `w0`, and the coordinates of stored points when they are read. In the program these are two branches for each word |
| Counting zeros, division, Montgomery multiplication, comparing numbers of variable length, `BoxedMontyForm::invert` | No. None of them is in the program |

**The comparisons of the package `subtle` become branches too.** On the ESP32, the compiler makes one branch for each byte
out of them, which depends on whether that byte was right. In the emulator, a wrong confirmation took one instruction more
for each further byte that was wrong. So the time said how many bytes were right. The check of the label code had this. The known phone did not, it already
had a comparison of its own. An attacker could do little with it, because each run takes one confirmation, and the right one
is different in every run.

**Both proofs now use one comparison of our own**, `are_same` in `crates/pairing/src/secret.rs`, for both proofs. In
the program for the ESP32 its only branches are for the lengths and the ends of the two loops. `pairing-test` counts the
instructions for 64 wrong values of each proof: one wrong bit in each of the 32 bytes, and from 1 to 32 wrong bytes. All
took the same, up to the one instruction by which the clock of the emulator rounds. With `subtle` in its place, that test
fails. [The numbers](../benchmarks/pairing-both-proofs.txt). Another compiler can change this, so the test has to run
again then. **Nobody has measured the time on a chip.**

These comparisons are in packages, and we cannot change them there:

| Where | What it compares |
|---|---|
| `p256` 0.13.2 and `crypto-bigint` 0.5.5 | Whether `y`, `w0` and the coordinates of points are below their limit, and whether a number is zero |
| `primeorder` 0.13.6 | Whether a point is on the curve, and whether a result is the identity. In the program, one branch of `subtle` is left there, and three where our code asks whether a number or point was valid |
| TrouBLE 0.7.0, pairing over Bluetooth | The confirm values and the last check of LE Secure Connections, with a plain `!=`. Each belongs to one pairing. They are part of the Bluetooth that Auris has today |

In our own code, these comparisons of keys are still plain ones, which stop at the first difference. They were not changed:

| Where | What it compares | Why it matters little |
|---|---|---|
| `auris-bluetooth-device` | Stored Bluetooth keys with each other | Nobody outside picks one side of that |
| `Storage::set` in `crates/storage` | The new record of a phone with the old one, so that the same value is not written again. `replace_bond` comes there when the Bluetooth keys differ. In the emulator, each byte at the start that was right cost 8 instructions more | It needs a right proof of that phone, and each try overwrites the old keys. So nobody can try twice against the same ones |
| `program` in `crates/storage` | What was written with what flash gives back | They only differ if flash is faulty |

**But the same problem is in `p256` itself**, which the notice does not name. It has its own additions, subtractions and
multiplications in `arithmetic/util.rs`. The compiler for the ESP32 makes branches out of their carries, a few hundred of them in
the program, and they run with every secret. In the first trial, the number of cycles differed by about 0.03%
between random secrets. So a newer `crypto-bigint` alone would not help, and `p256` 0.14 did not help in that trial.

What the device does about it: `y` is new for each try, `w0` is never multiplied, the answer leaves at a fixed
time, and tries are limited. **Nobody knows whether that is enough.** It is a question for the review, and an item
of the [roadmap](../docs/roadmap.md), because the Bluetooth pairing of TrouBLE 0.7.0 uses the same `p256`.

## Steps

The new code goes into `crates/pairing`. It knows neither Bluetooth nor a chip, so all of it runs on a computer.

| | Step | Done when | Can start |
|---|---|---|---|
| 1 | Rules and records: 60 seconds, tries, waits, one proof, phones, owner, reset. More room in `crates/storage` | With a simulated flash, the power goes at every write. No try comes back, there are never two owners, and no phone is there in part. The count also works with full settings | **Now** |
| 2 | `auris provision`: device ID, code, text of the QR code, factory data | A second version in Python gets the same values. A damaged copy is replaced by the other. The code is only on the label file, in no other output | **Built**, and tested like that on a computer, with a stand-in for the board. [How to use it](../apps/docs/content/docs/cli/provision.md). Not on the ESP32, and not reviewed. The cost can still change after the test of `scrypt` on the oldest phone |
| 3 | Stored Bluetooth keys in `auris::bluetooth` | Two hosts on a computer: after a restart, a known phone connects without the button, and a new one does not | **Built**, and tested like that. [What it does](#stored-bluetooth-keys). On the ESP32 [with a simulated phone, without the radio](../benchmarks/connect-test-esp32.txt) and without a restart. Not with a real phone |
| 4 | SPAKE2+, device side | The values of the RFC, 200 random cases against Python, all bad points and shares, and both sides against `spake2plus`. In the emulator, no secret is left on the stack. Size, stack and instructions are written down | **Built**, and tested like that. [What it does](#step-4-the-check-of-the-label-code). On the ESP32 [with a simulated phone and without the radio](../benchmarks/connect-test-esp32.txt), not with a real phone, and not reviewed |
| 5 | Proof with the phone key | Fixed test values from a second version. A replay, a changed byte and a swapped direction are refused | **Built**, and tested like that. [What it does](#the-proof-of-a-known-phone). On the ESP32 [with a simulated phone and without the radio](../benchmarks/connect-test-esp32.txt), not with a real phone, and not reviewed |
| 6 | Sealing | Published test values of AES-CCM. Every changed bit, repeated or missing message is refused. No request without a seal passes after the proof | **Built**, and tested like that. [What it does](connect-sealing.md). On the ESP32 [with a simulated phone and without the radio](../benchmarks/connect-test-esp32.txt), not with a real phone, and not reviewed |
| 7 | Joined with `crates/protocol` and Bluetooth | Two hosts on a computer: pair, become the owner, second phone, reconnect, reset. The place in `NoKey::Taken` goes to `check` and `start`, so an owner without the phone key hears `OwnersPlace` also with a full list. The connection of a phone [whose place another one took](#when-a-phone-takes-the-place-of-another-one) ends. A phone with the address of another known one is refused. A relay in the middle cannot read or change anything | **Built**, and tested like that. [What it does](#step-7-all-parts-together). On the ESP32 only [without the radio](../benchmarks/connect-test-esp32.txt), not with a real phone, and not reviewed |
| 8 | The app side | The same test values in the app. The hash takes less than 2 s on the oldest phone that we support | Looking for libraries: **now**. Building: after 4 to 6 |
| 9 | On the ESP32, with iPhone and Android | C-03 and C-04, and the measured size and time | After 7 and 8 |
| 10 | Outside review | Its findings are fixed. Until then, the documentation says that pairing is not reviewed | After 7, and before the format is frozen |

## Step 4, the check of the label code

`crates/pairing/src/spake.rs` has the calculation, `code.rs` the bytes and keys, and `Pairing` the rules around them.
**This is protocol code of our own that no outside expert has reviewed.**

A program gives [three calls](../crates/pairing/src/lib.rs) what the phone sends: `start` with shareP, `answer` until the
answer comes, and `finish` with confirmP. Only `finish` makes a `Paired`, with the role, and only after the right
proof and when the phone is in flash. No other code can make a `Paired` or the keys of a connection.

### The bytes

`‖` joins bytes. Lengths in the context have 4 bytes, the lowest first. Names in quotes end with a zero byte.

| | Value |
|---|---|
| Record of the factory data, 247 bytes | version `01` ‖ cost (3) ‖ salt (16) ‖ `w0` (32) ‖ `L` ‖ `w0*M` ‖ `w0*N` (65 each) |
| Cost | The exponent of `N`, then `r`, then `p`. For `scrypt` with 64 MiB: `10 08 01` |
| Points | `04`, x, y. No other form is taken |
| Context | "auris label code 1: context" ‖ length of Hello ‖ Hello ‖ length of Welcome ‖ Welcome ‖ cost ‖ salt ‖ device ID (16). The messages are whole, with their header and without frames |
| Names of the two sides | `auris app` is the prover, `auris device` the verifier, without a zero byte |
| Transcript, both confirmations, shared key | As in RFC 9383 for P256-SHA256-HKDF-SHA256-HMAC-SHA256 |
| Phone ID | The first 16 bytes of HKDF with "auris label code 1: phone id" |
| Phone key | HKDF with "auris label code 1: phone key" |
| `w0` and `w1` | As RFC 9383 recommends, decided on 28 December 2026. The exact bytes, with test values, are in [from the label code to the keys](connect-label-keys.md) |
| Keys of this connection | HKDF with "auris label code 1: key from auris device", and with "auris label code 1: key from auris app" |

HKDF uses SHA-256, the shared key of the RFC as its input, no salt, and 32 bytes of output. [Two cases with every
value](../crates/pairing/tests/label_code.txt) come from a second version in Python. The app can test itself with them.

### What a failure does

- **Before the count is in flash, nothing looks at shareP.** If there are no random numbers, or the count cannot be
  written, the phone gets `Failed`, and there is no answer.
- A shareP that is no point, or that gives the identity, does not stop the calculation. The device goes on with another
  point, and with `y` in place of `w0` in the last hash. So the answer has the same length, comes at the same time
  after the same pieces, and nobody can calculate its confirmation. It has the ID of the device in each case. Then `finish` says `NotProved`, also for the right confirmation.
- A last message that comes before the answer, or from another connection, or after 10 seconds, is `NotProved` too.
- If the right confirmation came but flash reports an error while the phone is stored, `finish` says `Failed`, and the
  phone has no role in this connection. As after a power cut, it may still be in flash. The app keeps its key, and [tries
  it](#a-first-pairing-that-breaks-off) before it asks for the label again.
- If the right confirmation came but another known phone has the same Bluetooth address, `finish` says `NotAllowed`, or
  `OwnersPlace` if that phone is the owner, and stores nothing. Otherwise two records would have one address, and the phone that had it first could never [get new
  Bluetooth keys](#new-bluetooth-keys-for-a-known-phone). The try stays counted. `Phone::key` of Bluetooth already says `Taken` for
  such an address with its place. The program gives that place to `check` and `start` as `taken`, and they refuse before the
  person types and before a try is counted. So while pairing is open, somebody who claims an address can hear without the
  label code whether it is that of the owner, of a user, or of nobody.
- The secrets are cleared after success, failure, the end of the connection, a reset, and when the `Pairing` is dropped.
  After each step, 5 KiB of the stack below it are cleared.
- **After the 10 seconds, the program has to say so.** `Pairing` has no clock. It clears the secrets at the next `tick`,
  `answer` or `finish`, or when another proof starts. `tick` is for a phone that falls silent and stays connected, and
  says when to call it again. `check` changes nothing, so it does not clear them.
- The keys of the stored phones are cleared from the stack too, after each call that reads them, also at the start. A
  program reads them with `read_phones`, and has to overwrite them itself, by writing `None` into each place.

### When a phone takes the place of another one

The app of a user that was installed again takes the place of its old record. The device does not know the old phone any
more. **But if the old one is still connected, its `Proved` stays as it was, with the role of a user.** Nothing in
`crates/pairing` can end a connection, so whoever uses it has to do that. `Paired::replaced` names the phone that is gone. After
`Failed` that connection has to end too, because the new phone may be in flash already. The `Door` of
[step 7](#step-7-all-parts-together) does both, and answers the new phone only when the old connection is gone.

### Only the phone key keeps the owner

The owner of Auris decided this on 28 December 2026. **The label code makes an owner only if there is none.** Whatever
Bluetooth keys come with it, it never takes the place of an owner that exists. Only the [proof with the phone
key](#the-proof-of-a-known-phone) gives him his role again.

**Why:** the Bluetooth keys in the record of the owner may be [those of a relay](#what-a-relay-can-still-do). With the label
code, he could become the owner and erase the real one.

**The price:** an owner whose app was installed again and lost its phone key needs a factory reset. So does an owner who
got new Bluetooth keys with `replace_bond` and later loses the data of the app. The app should keep its key so
that this is rare. Whether the key store of a phone keeps it when an app is removed was not tried.

**Until 29 December 2026, somebody who lost nothing could pay it too.** If the first pairing broke off just before `Proved`, the
app could not use its key, and somebody near could cause that on purpose. [That is closed](#a-first-pairing-that-breaks-off): the app
has the device ID and its key before the device stores it. If a relay dropped `Proved`, the next try with the label can make the person a user,
because the device knows the Bluetooth keys of the relay and not those of the phone. So the app tries its keys first. If that has
happened all the same, it still has the key of the owner, tries it [again at every start](#a-first-pairing-that-breaks-off), and can then remove the user with `ForgetOthers`.

A phone with the label code and the Bluetooth keys of the owner gets **`OwnersPlace`**, a refusal of its own. It does not
get the place of a user, for these reasons:

- Its address is that of the owner's record. Two records with one address are not allowed, because then the owner could
  not get new Bluetooth keys any more. To make room, the device would have to erase the owner or change his record.
- It would hide the problem. A person who was the owner would be a user of the own device, with no owner left who can
  remove phones or install updates.
- A list with four phones has no room for it anyway.

**With a full list, the program has to pass on what Bluetooth says.** `OwnersPlace` comes before `NotAllowed`, but only if
the device knows that this is the phone or the address of the owner. The phone uses the stored Bluetooth keys: then it is
`known`. It has paired anew: then `Phone::key` says `Taken` with the place, and that is `taken`. With neither, a full
list gives `NotAllowed`, and the person does not hear that a reset is the way out. [Step 7](#step-7-all-parts-together) passes
both on.

**`OwnersPlace` does not prove that this phone was the owner.** A relay who passes on `replace_bond` or the first pairing chooses
the address in the record of the owner. He can take that of another person's phone. That phone gets `OwnersPlace` then,
although it was never the owner. If the phone of the owner still works, a reset is not needed: it gets [new Bluetooth
keys](#new-bluetooth-keys-for-a-known-phone), and the address is free again.

What each side does:

| | |
|---|---|
| Device | `check` and `start` refuse before the person types and before a try is counted, if the program names the owner as the known phone, or his place as the one with this address. `finish` looks again, and also compares the address. The record of the owner stays, so his real phone goes on |
| App, with a phone key | It proves that key, and does not ask for the label |
| App, without one | It can see this early, if Welcome says that the role is owner. **But that is only a hint**, and so is a refusal: nothing has proved them. So it does not simply tell the person to reset. It says: “The device says that this phone is its owner, but the app has no key for it. Try again with no other devices near. If the phone of the owner still works, use that one. If you were the owner and the key is lost, only a reset of the device helps. It removes the owner, all other phones, the name and the settings of the device.” |
| Person | Has a way out at the device: the [factory reset](#factory-reset), then button and label. **Not if the settings are damaged.** Then the reset removes all phones, and nobody can pair afterwards, also not with the right label code. A device that still worked for its owner is of no use after that. What helps then is [open](#limits-on-tries) |

**Why only a hint:** somebody who sits between phone and device, or a false device, can change Welcome and any refusal. He needs no label
code for that. With the word owner he could talk a person into a reset. That erases the real owner, and the next one
with the label code becomes the owner. The app cannot tell a false message from a true one here. Careful words make
this harder, and do not prevent it.

In the messages, `OwnersPlace` is [reason 15](connect-protocol.md#messages). An app that does not know the number treats it like any refusal that it does not know.

**If a relay was there at the first pairing,** the device does not have the Bluetooth keys of the owner's phone. If its app
then loses the phone key too, that phone is a stranger, and becomes a user with the label. The app shows that role, and
a factory reset helps here too.

**If the owner's phone is gone for good,** nothing changes for the others: users stay users, and new ones can come
while there is room. Nobody becomes the owner before a factory reset.

Before this, the record of a phone had a mark for Bluetooth keys that came with `replace_bond`. It kept only those from
taking the owner's place. Now none can, so the mark is gone. The format of all other records is the same, so they stay
readable. A record with the mark would count as damaged. No device has one: at that time no program could use `replace_bond`,
and the two test programs kept their records in memory.

### Tests

- **On a computer:** the values of the RFC; 200 random cases of the calculation and 200 of the whole proof against Python;
  50 runs with `spake2plus` as the phone, which is also the phone in all tests of the rules; more than 1,000 bad points; the
  identity; `w0*M` as a share for a right and a wrong guess; replays; swapped and changed messages; a random generator that
  fails; two phones at once; and a power cut at every write, with six kinds of damage.
- **In the emulator:** `pairing-test` looks for its secrets in the whole data RAM after each way to end. [The
  results](../benchmarks/pairing-label-code-b289ccc8b317.txt) of step 4 alone, with 14 secrets, and [those with both
  proofs](../benchmarks/pairing-both-proofs.txt), with 19.
- **59 rules were broken on purpose**, one at a time. 51 made a test on the computer fail, and eight the one in the
  emulator. At first four of them were not noticed at all, so tests were added. A later review found more that no test
  had noticed: keys of a stored phone on the stack after a start, and secrets that stay after the 10 seconds.

| Measured in the emulator, or from the build | |
|---|---|
| Instructions for the answer | 38.9 million, about 0.25 s on the ESP32 by estimate |
| Stack | 5.2 KiB. The calculation itself needs 4.0 KiB |
| Memory | 768 bytes for the rules and the one proof |
| Flash, in the example `bluetooth`, before it was joined with the known phone | 23.1 KiB for the calculation, and 13.9 KiB for the rules, the records and the storage. [After the join](#both-proofs-together) it is more |

### Missing

- **The outside review.**
- **A run with a real phone.** The times in the table are estimates. In [step 7](#step-7-all-parts-together) the check ran on the ESP32, with
  a simulated phone and without the radio, and was measured there. Other chips were not measured, also not their stack.
- **An app that makes `w0` and `w1` from the code.** [The rule](connect-label-keys.md) is written byte by byte and has
  test values. `auris provision` uses it, and no app does yet.
- **The device cannot know whether random numbers are good.** It refuses an error, zeros, and what is too large. It does
  not notice a generator that repeats itself.
- **Time differences**, as [above](#a-notice-about-the-library-for-p-256).
- **A result can carry a secret out of the cleared stack**, in bytes that it does not use. For the label code that is
  repaired, see [the tests](#both-proofs-together). The proof of a known phone gives back such results too. The test found
  nothing there, but another compiler could change that.
- **The registers of the processor** were not searched for secrets. If the program moves the keys of a connection, a copy
  stays behind. The test found that, and the documentation says it.

### What a relay can still do

Somebody sits between a phone and the device while they pair. He has paired over Bluetooth with both, and passes the proof
on. The proof is right, but the device stores **his** Bluetooth keys in the record of that phone. The proof cannot
cover them, because no app can see them. Sealing does not help here either. Later he may learn the label code too, and
somebody may press the button.

| In the record of | Without the label code | With it |
|---|---|---|
| The owner | He can connect without the button, and use the values marked `paired`. No role | The same. As a phone that the device knows, he gets `OwnersPlace`. After another Bluetooth pairing he is a user, as everybody with the code |
| The owner, with the address of another phone in it | That phone gets `OwnersPlace` with the right label code, although it was never the owner. New Bluetooth keys for the owner's phone end that | The same |
| A user | The same | He can take the place of that user, and stays a user. The real user is erased, and has to pair again |

**He can also drop `Proved` at the first pairing.** Until 29 December 2026 the device had an owner then that no app could use. Now the
app [comes back with its key](#a-first-pairing-that-breaks-off). He sees the device ID in the message before, and cannot change it unseen. While he is
there, he can refuse that key, and make the person a user with the label. When he is gone, the app finds the key of the owner.

**The first line was a weakness until 28 December 2026.** An app that was installed again kept the role of the owner, so
the relay could become the owner and erase the real one. [That is closed](#only-the-phone-key-keeps-the-owner), at a price
for the owner.

**The last line stays.** Everybody with the code can become a user anyway. The relay gets two things more: he can do it when
all four places are taken, and the real user loses his place. The way out: that user pairs with the label again. If the list is
full then, the owner removes the others first. If the same rule held for users, everyone who installs the app again would need
the owner's help.

[A test](../crates/pairing/tests/relay.rs) tries the takeover with a simulated device: with his keys from the first pairing and
from `replace_bond`, in all orders of four steps out of six, after restarts, after a power cut at every write, and without
the owner's phone. It always failed. Nobody has tried it over Bluetooth, and **no outside expert has reviewed it**.

### Questions for the outside review

- Is the calculation right, and are the messages, names and derived keys?
- Are the time differences of [`p256` and `subtle`](#a-notice-about-the-library-for-p-256) enough for an attack?
- Is it right that stored Bluetooth keys and the label code keep the place of a user, but not that of the owner? [What a
  relay gets from that](#what-a-relay-can-still-do).
- Is [the rule for `w0` and `w1`](connect-label-keys.md) right?
- The device ID is in the context, but the app only learns it [together with the share of the device](#a-first-pairing-that-breaks-off). Is
  that right, or should the ID be the name of the verifier, or be covered in another way? We have not checked what RFC 9383 says about when both
  sides have to know the context.
- On the ESP32 the calculation ends [close to a multiple of 0.5 seconds](#a-first-pairing-that-breaks-off), at which the answer leaves. Can somebody
  learn something from which multiple it is?
- Is it right that an app keeps every key until the person removes the device, and that a share that is none also gets the ID?

## Stored Bluetooth keys

This is step 3. **A stored key says only that this is the same phone as before.** It is not allowed anything
because of that. The proof with the phone key, step 5, comes on top.

### One list

The record of a phone in `crates/pairing` stays the only list. It holds the 47 bytes that `Key::to_bytes` gives:
format, address, the key that resolves the changing address of a phone, the key of the encryption, and which layout of the
values the phone knows. Records from before have 40 bytes there, and still count.

1. After `Event::Paired`, the program gets the key from `Phone::key` and gives it to `Pairing::finish` with the proof.
2. When that is in flash, it reads all phones and hands them to `Device::know`, as at each start.
3. `Device::know` always takes the whole list, and the host then has exactly these keys. So the Bluetooth part has
   only a copy in memory, which cannot disagree for longer than one call.

`auris::bluetooth` does not write to flash itself, and has no interface for a store. A record needs the proof, about
which the Bluetooth part knows nothing. A store of its own would be the second list. The place in the list
is the number in `Event::Known`, and `known` in `Pairing::start`.

The program stores in another thread. Meanwhile the radio and other phones go on. Only the phone that is being stored
waits for its answers.

### What the host can do

From the source of TrouBLE 0.7.0, and from the tests:

| Question | Answer |
|---|---|
| Does it give out keys, and take them back? | Yes: `with_bond_information`, `add_bond_information`, `remove_bond_information` |
| The changing address of an iPhone | It finds the phone with the resolving key, itself or through the list of the controller. Tested with a simulated phone, in both ways |
| Can the device change its own address? | There is a call, `enable_privacy`. Not used and not tried. A phone needs our resolving key for that, so it has to come before the first devices are sold, or phones have to pair again |
| The phone has forgotten the device | It can use values without `paired`. While pairing is open, it can pair, but `Phone::key` gives `Taken`, and the known key stays. If the program called `take_new_keys`, `Taken` has the new key too, and the program decides |
| The device has forgotten the phone | The encryption fails, and the host disconnects. What an iPhone shows then is not known |
| Can a phone get in with an older, weaker pairing? | No. The host is built without it, and refuses. That is a rule of the host, so it could not be broken on purpose without changing the host |

These faults of the host mattered. `auris::bluetooth` works around them, except where the table says otherwise:

| Fault | Now |
|---|---|
| It has one state of pairing for all connections. If a phone encrypts while another one pairs, the host ends | One pairing at a time. A known phone that comes in the middle of one loses its connection, and has to try again |
| It believes the address that a phone claims while pairing. A stranger could name that of a known phone | The claim is checked before the host sees it. That of a known or connected phone makes the pairing fail |
| It ends if three events of security wait and a phone asks for its key | The controller waits for a turn of the host first |
| It ends if a phone encrypts while the device is ending that connection, for example because the program has dropped it | It hears nothing of encryption for a connection that ends |
| It ends if a phone encrypts in the middle of a message, together with our way around the first fault | It hears of the encryption when the message is whole |
| It ends if the controller refuses a key because the phone has just gone | The refusal is hidden, and the end of the connection follows. That a controller refuses then is from memory of the specification, and was only simulated |
| It keeps the pairing of a phone with a changing address that goes in the middle, and mixes it up with the next phone | The pairing is ended in the host first, and then the connection |
| It takes 30 seconds between any two messages, so a slow phone could go on for minutes | A whole pairing has 31 seconds |
| It disconnects a phone for the rest of a message whose start it did not take | The rest is dropped too |
| It ends if the controller refuses the list of addresses | The refusal is hidden. The host then finds phones itself |
| It pairs with a wrong address in the calculation if only the host has resolved it, so pairing anew fails | It is told the address that the phone shows |
| It gives subscriptions to an address, before any encryption | They are deleted on each connection. The one to Service Changed is set again from the stored key, once the connection is encrypted with it |

### Attacks and limits

- **A stranger with the address of a known phone** gets no encryption, and so no value with `paired`, while
  pairing is closed. While it is open, he can pair like anyone else, and then reads those values. In both cases he does
  not count as known, and cannot replace its key. But while he is connected, the known phone cannot get in.
- **More than four phones:** the fifth can pair for this one connection, but hears that it is not remembered. A phone
  that has paired and is not stored yet counts too, for as long as it is connected. If it goes before it is stored,
  another one can still hear that its key is kept, although no place is left.
- **A pairing keeps everyone else out**, also phones that are known: they are disconnected, and have to try again. It
  lasts at most 31 seconds from its first message, and then the device ends that connection. While pairing is open,
  a stranger can start one after the other, so known phones can be kept out until 31 seconds after the open time.
- **A connection can be encrypted without an event** for the rest of those 31 seconds, if the phone never says its address.
  It can use values with `paired` in that time, also when the open time is over. Then the program hears
  `PairingFailed`, and the connection ends.
- **A phone whose claim is refused** hears that pairing failed, but its link stays encrypted until it ends. The program
  hears `PairingFailed`.
- **A removed phone** that is connected stays so until the program drops its `Phone`. After that, and after
  a restart, it is gone.
- **Someone who reads the flash** has the keys, as with the others in the record.

### Tests

`crates/auris/tests/stored_keys.rs` runs the real host as the device and as the phones, with a simulated
controller and flash. The power goes at each write and each erase while a phone is stored and while others are
removed, with six kinds of damage. After each one, simulated phones with the real host try to come back: there was
always the old or the new state. 31 rules were broken on purpose, and each time a test failed.

Phones that go, stop or keep silent at a bad moment have [tests of their own](../crates/auris/tests/keys/faults.rs).
They were found by reading the code again, not with a real phone. Each of those tests fails with the code from before.

### Missing

- **A real phone, and the radio of the ESP32.** Without the radio, a simulated phone [came back there](../benchmarks/connect-test-esp32.txt) with its
  stored keys. It is not known whether the closed controller takes the commands
  for its list of addresses. If it refuses, the host does that work.
- **Subscriptions that stay.** They belong to an address in the host, and are given out before the encryption, so
  they would not be sound. A known phone has to subscribe again. The one exception is Service Changed: the stored
  key has the layout that the phone knows, so a phone that had subscribed is
  [told about a new one](bluetooth-api.md#when-the-layout-changes). A phone that had not subscribed is not told.
  Tested with simulated phones only.
- **An address of the device that changes.** So it can be recognised.
- **A new key for a known phone.** That is allowed only after a proof, step 5.
- An example and a storage for programs in the `auris` package. Only the test joins the two parts.

## The proof of a known phone

This is step 5, in `crates/pairing/src/known.rs`. **No outside expert has reviewed it.** It ran on a computer, in
the emulator and, with a simulated phone and without the radio, [on the ESP32](../benchmarks/connect-test-esp32.txt). Not with a real
phone. [Step 7](#step-7-all-parts-together) joins it with the protocol, with Bluetooth and with sealing. The phone key comes from the first
proof with the label code, step 4.

### The exact bytes

The messages are those in the table [above](#the-messages). All parts in these values have a fixed length, only Hello
and Welcome have theirs in front. `‖` puts them one after the other. Each name is ASCII and ends with one zero byte.

```
start   = SHA-256("auris known phone 1: start" 00
                  ‖ length of Hello (4, little-endian) ‖ Hello
                  ‖ length of Welcome (4, little-endian) ‖ Welcome)
said    = start (32) ‖ device ID (16) ‖ phone ID (16) ‖ role (1)
          ‖ number of the app (32) ‖ number of the device (32)

proof of the device = HMAC(phone key, "auris known phone 1: proof of auris device" 00 ‖ said)
proof of the app    = HMAC(phone key, "auris known phone 1: proof of auris app" 00 ‖ said)
key to the app      = HMAC(phone key, "auris known phone 1: key from auris device" 00 ‖ said ‖ 01)
key to the device   = HMAC(phone key, "auris known phone 1: key from auris app" 00 ‖ said ‖ 01)
```

- HMAC is HMAC-SHA-256. Nothing is cut short.
- Hello and Welcome are the whole messages with their header, without frames. It is the Hello that counts, and the
  Welcome to it. They hold the versions of the protocol and of the messages.
- The role is that in flash: 1 for a user, 2 for the owner. It is not in the messages of the proof. The app tries both,
  so it knows its role from the proof of the device. `Proved` has to say the same one. Welcome can already hold a role, if
  the device recognised the phone by its Bluetooth key, and that value alone allows nothing.
- The app checks the proof of the device before it sends its own.

`crates/pairing/tests/known_phone.py` is a second version, and `known_phone.txt` has four fixed cases. The last one is the
phone of the first case for the label code.

### Where each choice comes from

| Choice | From |
|---|---|
| Three messages, two random numbers, each side shows a MAC over them | AKEP2 in Bellare and Rogaway, *Entity Authentication and Key Distribution* (1993). The paper states that it is sound, with a proof for the same messages without a key, and leaves out the proof for AKEP2 |
| HMAC-SHA-256 as the function | RFC 2104 |
| Another name for each value, with a version | Basin, Cremers and Meier, *Provably Repairing the ISO/IEC 9798 Standard for Entity Authentication* (2013): attacks came from values that fit in more than one place |
| Both IDs in both proofs and in the keys | Cremers and Horvat, *Improving the ISO/IEC 11770 Standard for Key Management Techniques*. Else two sides can share a key and disagree on who the other one is |
| Hello and Welcome in all values | Our own choice, as in the proof of the label code. A changed version is noticed |
| The role in all values | Our own choice. Both sides agree on it, or the proof fails |
| The keys: the form of HKDF-Expand | RFC 5869, 2.3. The first step of HKDF is left out, which 3.3 allows for a key that is already random |

**It differs from the paper in three points**, and a reviewer should look at them first:

1. The paper has two keys for each pair, one for the proofs and one for the session key. We have one phone key, and the
   names keep the values apart.
2. In the paper, the last message covers only the ID of the first side and the number of the second. Here both cover
   everything.
3. In the paper, the session key comes from the number of the second side only. Here both numbers and all the rest
   go in.

### Known weaknesses, and what is done

- **Sending a proof back to its sender.** The names differ for the two directions, so it never fits. The device also
  never starts a proof.
- **Two proofs woven into each other.** Both random numbers are in each value, and each connection has its own state.
- **The same key for more than two sides** (RFC 9257, 4.1). Each pairing makes a key of its own. That a phone key is
  used for nothing else is a rule for steps 6 and 8.
- **A weak key.** The proof can be tried offline, so it is only for the 256-bit phone key, never for a code of a person.

### What it does not give

- **Old messages are not safe if the key is stolen later.** Who gets the phone key can calculate the keys of every
  recorded connection. He also had to get past the encryption of Bluetooth.
- **Who has the key can be either side.** That is so for a copy of the flash and for a copy of the app data.
- **The phone can be recognised.** It sends the same phone ID each time, before the device has shown anything. Whoever
  can read inside the link sees it, and so does a false device.
- **It is not tied to the Bluetooth link.** Someone who relays everything passes the proof on. He does not get
  the two keys, so he can read and change nothing that comes after it. But he can get [his own
  Bluetooth keys stored](#a-relay-in-the-60-seconds) in the record of the phone, which sealing does not stop.
- **It needs a good generator.** The device refuses one that fails, gives only zeros, or gives the same number twice in
  a row. It does not notice one that repeats after a restart. Then a recording gets the role again, though not the
  keys. A test shows that. With sealing, the same keys could come back too if the app repeats as well, and AES-CCM
  must never use a key and counter twice.
- **Not every difference in time is gone.** An unknown phone costs the same reads and the same HMACs. The time was not
  measured on a chip.

### Limits

- A connection has one proof and 10 seconds for it. It costs the device at most four HMACs and no write to flash.
  After an error, only a new connection helps.
- A wrong key is not counted, and there is no lock for the whole device. Otherwise a stranger could block the owner.
  Bluetooth limits how fast somebody can connect again.
- An unknown phone ID gets the same answers as a wrong key: a `Continue`, and then `NotProved`. For that, the device
  uses a fresh random key that nobody has.
- `Failed` says that flash or random numbers do not work, or that a factory reset is not finished. It is the same for
  every phone.
- The list of phones is read again at the second step. A phone that was removed in between is refused, also if its
  place has a new one.
- Only `KnownProof::finish` makes a `Proved`, and only that has the role and the keys. It cannot be copied.
- **The program ends it with `KnownProof::end`**, which clears both keys in the place where they are. To write `None` or a new one in
  its place does the same. `drop` and `Option::take` move it first, and then a copy of both keys stays in memory. The emulator
  shows that for `drop`.
- A `Proved` does not notice when the device forgets its phone. After `ForgetOthers`, a reset, and [when another phone took its
  place](#when-a-phone-takes-the-place-of-another-one), that connection has to end. The `Door` of
  [step 7](#step-7-all-parts-together) does that.

### New Bluetooth keys for a known phone

A person can remove the device in the Bluetooth settings of the phone. The app still has its phone key. After the
button, a new Bluetooth pairing and this proof, `Proved::replace_bond` stores the new Bluetooth keys. ID, phone key and
role stay.

- It needs a `Proved`, so the phone key was used in this connection. **That does not say that the Bluetooth keys are those
  of the phone**, as the next part shows. They have to come from the same connection. The rule cannot check that, so the
  program must.
- It refuses if another record has the same address, if Bluetooth says that the address belongs to another known phone, or
  if the phone was removed since its proof.
- **If an owner gets `NotAllowed` there**, a user has his address. That can be somebody with the label code who claimed it, after
  the first pairing was relayed. The owner still has his role with his phone key. So the app offers to remove the other
  phones with `ForgetOthers`, and then tries again. Tested with a simulated device.
- It is one record, so after a power cut there are the old keys or the new ones. With the old ones, the person pairs
  again with the button, but without the label.

#### A relay in the 60 seconds

Someone near pairs with the phone and with the device, each for itself, and passes Hello, Welcome and the proof on
unchanged. The proof is right, and it is in his connection. So `replace_bond` stores **his** Bluetooth keys. An app cannot
see the keys of Bluetooth, so neither the proof nor sealed messages can cover them.

| | |
|---|---|
| He gets | A stored Bluetooth key. He can come back without the button, take one of the connections, and read and write the values marked `paired` |
| He does not get | The phone key, a role, or the keys of the connection. So nothing that needs the proof |
| The real phone | Its Bluetooth keys do not fit the device, so it cannot come back. After the button and a new pairing without him it can, and then his keys are gone. Removing the phone or a factory reset clears them too |

Whoever also knows the label could use such a key to take the place of the owner. So [no Bluetooth key gives that
place](#only-the-phone-key-keeps-the-owner), whether it came from here or from the first pairing. The device looks at the start of
the label proof, and again at its end, because the keys can be replaced in between. A user's place [can still be
taken](#what-a-relay-can-still-do) like this.

**`replace_bond` stays.** The owner of Auris decided that on 28 December 2026. Without it, a phone that has forgotten the
device would need the label again. **Its price:** if an owner has paired anew like this and later loses the data of the
app, only a factory reset helps.

**In Bluetooth,** when a known address pairs again, `Phone::key` gives `NoKey::Taken` with the place and with the new key.
The program has to say with `take_new_keys` that it can do something with that key, because the phone is told then that its new key is
kept. Without that call the phone hears no, and the key is not given out. After `replace_bond`, the new list goes to `Device::know`.
Tested with two hosts, and not with a real phone.

### Tests

`crates/pairing/tests/known.rs` and `new_bond.rs`:

- Four fixed cases and 200 random ones agree between the device side, the app side of the tests and the version in
  Python.
- Each of 1,472 changed bits in Hello, Welcome, device ID and the three proofs is refused. So are messages that are cut
  or longer.
- Replays, a proof that goes back to its sender, swapped messages and keys, a removed phone, a factory reset, a reset
  that was not finished, two phones at once, flash that fails at each read, and generators that fail or repeat.
- Power cuts at every write while the Bluetooth keys change, in the settings of Micro and both sizes of Lite, with
  free and with full flash. There were always the old or the new keys, and no other phone changed.
- A relay that passes everything on: his keys are stored, and they do not give him the place of the owner, also after a
  restart. `relay.rs` shows the same with whole proofs of the label code.
- 53 rules were broken on purpose, and each time a test failed. One of them, the mark for replaced keys, is gone now. At first five were not noticed, and the tests were
  improved.

`examples/esp32/known-phone-test` looks for secrets on the stack, in the emulator. It found some at first, so the
device now clears more of the stack after each step. Before it was joined with the label code, the proof added 15,696 bytes to a
program. 12,975 of them are SHA-256, which the check of the label code needs too.
[The numbers](../benchmarks/known-phone-esp32.txt) are from the build and the emulator, not from a board. [Those after
the join](#both-proofs-together) are higher.

### Both proofs together

Steps 4 and 5 were built apart and then joined. **No outside expert has reviewed them, also not together.** What was tested:

- **On a computer**, `crates/pairing/tests/both.rs`. The package `spake2plus` is the phone for the label code, and the app
  side of the tests calculates the phone ID and key itself. That phone then comes back with its key:
  - after a restart, without the button and without a write to flash, also while new phones have to wait after wrong codes;
  - after a power cut at every write and erase of four steps, with six kinds of damage, in the settings of Micro and both
    sizes of Lite, with free and with full flash. The steps are the first phone, the second, new Bluetooth keys, and the
    app of a user that was installed again. Exactly the phones from before or from after came back, and always those from after if the
    phone had heard that it is done;
  - while another phone is at any point of its label code. Both proofs ended right;
  - while its old connection is still there and the app of a user that was installed again takes its place. The old role
    stays until that connection ends, and the program hears whose it is. The place of the owner is refused.
- A new phone with the address of another known one is refused, also if its label code is right.
- After an app was installed again, the old key is refused.
- **In the emulator**, `pairing-test` is one program with both proofs. The phone proves the label code, comes back, and
  gets new Bluetooth keys. No secret was left after any step. The app of the owner without its key is refused, before and after
  a right proof, and leaves nothing either.
- **That new test found two old faults.** In both, one word of a key of the connection stayed on the stack. The first 44 bytes of the
  cleared part were left out, where the ESP32 puts registers. And a refusal after a right proof carried a word in
  its unused bytes. Both are repaired. Such a word is an eighth of a key, and nothing read it. With the second repair
  alone the test passes too, so it would not notice if the first one were taken out now.
- 15 breaks on purpose of the comparison, of the mark that replaced keys had then and of the keys were each
  noticed by a test. So were seven later ones, of the address, of the replaced phone and of the end of a connection, and 13
  of the rule that only the phone key keeps the owner and what is around it. The one without that rule also failed in the emulator.
  Five more were about the place that Bluetooth says is taken, and a test noticed each of them.
- **The cases where the owner is lost or refused** are in `relay.rs` too, with a simulated device: a first phone that never
  gets the answer and comes back with its key, with and without a relay; `Failed` at the first pairing, with and without the owner in flash; an owner whose address is
  all that Bluetooth knows, with zero to three users; a phone that was never the owner; and a user with the address of the owner.

| Measured in the build or in the emulator, not on a board | |
|---|---|
| Both proofs, in the example `connect` | 34,960 bytes. Apart they cost 28,496 and 21,072 |
| SHA-256 | There once |
| Deepest stack | 6,196 bytes, for the first step of a known phone. The label code needs 5,304 |

[All numbers](../benchmarks/pairing-both-proofs.txt). They are the newest ones for the size. The older ones for each proof alone
are lower: 23,616 bytes for the label code, and 15,696 for the known phone. The label code was measured in another example then, and
the code was changed when the two were joined. How much each of that counts was not measured, so **the reason for the
difference is not known**. The rule about the address of another phone, `Paired::replaced` and `KnownProof::end` came after all of
these sizes.

### A first pairing that breaks off

**The device sends its ID with its share, and not only after `Proved`.** The owner of Auris decided this on 29 December 2026.
The context of the proof [has the ID](#the-bytes), so both confirmations and all keys cover it. If somebody changes it on the way,
confirmV is wrong, and the app stops.

**Why:** the device stores the phone before it answers `Proved`. If the connection broke in between, the app had no device ID, so it
could not use its key. The first phone was the owner then, and its app could not show it. Only a factory reset helped, and somebody
near could cause that on purpose, again and again.

**Now the app comes back with its key**, without the label and without a reset. The label code alone, and stored Bluetooth keys
alone, still make nobody the owner again.

What the app has to do:

1. **Take the ID out of `Continue` 01**, and check confirmV with that ID in the context. The message has 114 bytes. An app refuses
   every other length.
2. **Store the ID, the phone ID and the phone key**, marked as `maybe`. Only when they are safely stored does it send confirmP. A
   library that wants the whole context at the start has to be started twice with the same random number, because the app
   sends its share before it knows the ID. Then the app clears both.
3. **Mark the key as `sure` after a sealed `Proved`**, or when the device has shown in the [proof with the phone
   key](#the-proof-of-a-known-phone) that it has the key. No other message counts.
4. **Never delete a key by itself.** Silence and refusals prove nothing, because anybody in the middle can make them. Only the person
   removes the device from the app.
5. **Try the keys in this order:** first the one that was last marked as `sure`, then those marked `maybe`, the newest first, then the
   older ones. Each needs a connection of its own. **Only the role of the owner ends the round.** With a key of a user, the phone is in, and
   the app tries its other keys all the same, each once at every start. If none works, the app asks for the label.
6. **Try the keys once more after the label**, whatever the device says, unless the phone is the owner then. `NotAllowed`, `OwnersPlace` and `Closed` can all mean
   that the device has stored one of the keys. A relay can hold confirmP back until the app has tried its key, and pass it on after
   that. It is one round each time, so nobody can keep the app in a circle.
7. **Speak of a factory reset only after both rounds**, and say that it may not be needed: while the app has a key that is not `sure`, a later try, with
   nobody near, may help. A relay can refuse every key as long as he is there.
8. **Compare the ID** with that in the answer to `GetDevice`. They have to be the same. If not, the app stops.

**After every break, the phone got in without a reset.** Measured on a computer, with the real Bluetooth host, a simulated radio and
simulated phones, in `crates/auris/tests/secured_breaks.rs`. [All numbers](../benchmarks/pairing-id-first.txt):

| First pairing of a new device | Tried | The app had heard `Proved` | The key alone got it in | The key was not stored on the device yet, so button and label | The app had no key yet, so button and label | Only a reset helped |
|---|---|---|---|---|---|---|
| The connection breaks after one of the packets | 19 | 3 | 1 | 2 | 13 | **0**, before 4 |
| The power goes at one of the writes to flash | 45 | 0 | 11 | 16 | 18 | **0**, before 11 |

After a power cut, the test also reads the flash: the key got the phone in exactly when its record was there. No phone was left over that
nobody uses. A person may have to press the button again, and to remove the device in the Bluetooth settings of the phone.

**With a relay**, in `crates/auris/tests/secured/relay.rs`: he changes a bit of the ID, drops the last message of the app, drops `Proved`, or answers
in its place with one of four refusals or with a `Proved` that is not sealed. The first phone always got in as the owner afterwards. In `crates/pairing/tests/relay.rs` he also holds the last message of the app back until the
app has tried its key. The second try with the key gets the phone in, the first one and also a later one that hears `NotAllowed`. That was tested without Bluetooth.

**A relay can push the owner down to a user, but only while he is there.** He drops `Proved`, refuses the key in place of the device, and passes the label
on in another Bluetooth pairing. He needs no label code for that, but the person has to press the button and type the label again. Then the app has a
`sure` key of a user. Until a check of our own on 29 December 2026, rule 5 stopped at that key, so the app never tried the key of the owner again. Now it does, and in the test the phone is the
owner at the first start without him, and removes the user with `ForgetOthers`. The person had to press the button for that, because the device did not
know the Bluetooth keys of the phone.

**What the rules cost:** a phone that is only a user and has other keys makes one more connection for each of them at every start. A phone that paired
once has only one key.

`relay.rs` also tests a refused label for three reasons, two broken pairings in a row, the order of the keys, and a phone of which only an older key works.

**Fifteen faults were made on purpose**, one at a time, and each time a test failed. Eight are about the ID and when the app stores its key: the ID is not in the context, the device sends another ID or
none, the two proofs use different IDs in two ways, and the app stores its key too late, before it has checked confirmV, or deletes it after a refusal. Seven are
about rules 5 and 6: any key that works ends the round, no round after the label, that round only for some answers, and four wrong orders or missing keys.

**What it costs:**

- The message is 16 bytes longer: 114 in place of 98, and 123 with both headers. That is still one packet at the usual sizes, and 7 in place of 6
  at the smallest.
- **More people can learn the device ID.** Before, only a phone with a role got it. Now also somebody who has no label code, if
  pairing is open and he pairs over Bluetooth in a way that the device can store. Any `Prove` that begins with `01` is enough, also with a share that is none.
  It costs one counted try. Somebody in the middle of a pairing sees it too. The ID is random and says nothing about the code, but it stays the same
  after a factory reset. So who has it can recognise the device later, if he can connect and pairing is open.
- **On the ESP32 the answer leaves 0.5 seconds later**, after 1.5 in place of 1. The answer waits for the next multiple of 0.5 seconds, and
  the calculation is now a little longer than 1 second in this test. Its longest step takes 355 ms in place of 348, although the emulator counts the same instructions.
  We have not found out why. Being so close to that line has a second side: small differences in time could then decide between two answers half a
  second apart. That is a question for the review.
- 708 bytes of program in the example `connect`, 96 bytes of RAM, and 848 bytes more of the stack of the door.
- An app of before cannot pair with a device of now, and the other way round. There is no released app or device.

**What still needs a factory reset:** the app of the owner has lost its key, or has never stored it. The app has to be sure that the key
store has really written it before it sends confirmP. Whether the key stores of iPhone and Android can say that was not checked.

## Step 7, all parts together

`crates/connect` joins Bluetooth, the messages, both proofs and sealing. In a program it is `auris::connect`, with the feature
`connect`. [How to use it](../docs/connect-messages.md#over-bluetooth). **No outside expert has reviewed it.** It ran on a
computer, in the emulator, and [on the ESP32](../benchmarks/connect-test-esp32.txt) with a simulated phone and without the radio. Not with a real phone.

### Three parts in two threads

The calculation for the label code takes about 0.4 seconds, estimated, and erasing flash takes time too. Neither may keep Bluetooth, the other
phone or the supervisor waiting. So the work is divided:

| | Thread | Does |
|---|---|---|
| `Session`, one for each phone | That of Bluetooth | Reads and sends messages, seals and opens them. It has the keys of its connection. It calculates nothing long and never touches flash |
| `Desk` | None. It is a `static` | A question and an answer for each phone, the role of each known phone, and the time until pairing closes |
| `Door`, one | One that is less urgent | Has the rules, the proofs and the settings in flash. It takes a question, works on it, and puts the answer on the desk |

The door stops after each piece of the calculation, so that threads that are as urgent as it is get their turn. Everything that is
more urgent interrupts it at any time.

### The order of the messages

It is in **one place**, the function `prove` in `crates/connect/src/door.rs`. The [frame of the messages](connect-protocol.md#frames) did
not change. The device ID in `Continue` 01 came on 29 December 2026.

| From the app | From the device |
|---|---|
| **With the label code:** `Prove` 00 | `Continue` 00, cost, salt. Or a refusal, before the person types |
| `Prove` 01, shareP | `Continue` 01, shareV, confirmV, device ID. After 0.5 seconds, or a multiple of that if the calculation takes longer |
| `Prove` 02, confirmP. The app has stored its key and the ID before | `Proved` with the role, sealed |
| **With a phone key:** `Prove` 10, phone ID, random | `Continue` 10, random, HMAC |
| `Prove` 11, HMAC | `Proved` with the role, sealed |

After `Proved`, the app asks with `GetDevice` for the name, the product and the firmware, and compares the device ID with the one from the proof.

### The keys for sealing

Each proof gives a key of 32 bytes for each direction. Sealing uses AES-128, which takes 16. **It takes the first 16.** No page said
which ones before, so this is [a choice that the owner and the review should look at](#still-to-decide).

`Proved` is the first sealed message. From then on the device refuses every frame that is not sealed, and the app has to do the same. Before it, a
sealed frame is refused.

### What ends a connection

There is **one place**, `Session::end`. It ends both directions of sealing, clears the keys, the buffers and the question on the desk, and
lets go of the phone. It is used for:

- a message that does not open, a frame that is not sealed after the proof, or a sealed frame that does not fit;
- a phone that was removed, that lost its place to another one, or a reset;
- the time limits, a phone that takes no packets, and the end of the connection itself;
- `Proved` for a phone that has not subscribed to the replies. It would not count what follows.

`Session::next` then says why.

**What “done” means.** When another phone takes the place, or after `ForgetOthers`, the old phone is removed from flash first, and it
cannot come back. The answer then waits until its session has ended the connection. That is at once if the program calls `Session::next` for it, also
while the old phone takes no packets. **After 2 seconds the answer leaves anyway.** Then the old phone can still be connected, but only if the
program does not call its session. The connection ends with the next call, before anything else of that phone is read.

**The time limits wait for the door.** While the door works on a question of a phone, the connection of that phone does not end by its time limit.
The door may be storing it just then. If the connection ended there, a phone would be stored without knowing it, and would have to come back with its key. After the
answer the limit counts again. This gives no phone much more time, because the door gives a proof up 10 seconds after shareP.

**The door takes turns.** It answers one question, and then does one piece of the calculation. The next question comes from the other phone, if it
has one. So a phone that asks again and again cannot stop the pairing of another one. It can slow it down, and more than one piece may then not
fit into 0.5 seconds.

### What the rest does

- **Roles count.** Each message has a role in the schema, and a user who sends one of the owner gets `NotAllowed`.
- **A phone that has forgotten the device** gets `Taken` with its place and the new key. The door gives the place to `check` and `start`,
  and stores the key with `replace_bond` after the right proof with the phone key. If that fails, the phone is in all the same, but
  has to pair in Bluetooth the next time. **The app is not told.** The program gets `News::CameBackWithoutKeys`.
- **A phone whose new Bluetooth keys cannot be stored** may not start the label code. It could not come back.
- **`Refusal::OwnersPlace`** is reason 15.
- **`GetDevice`, `SetName`, `ForgetOthers` and the end of a lease at a break** belong to the program or to the door, as
  [the page about the messages](../docs/connect-messages.md#over-bluetooth) says. With `Shared`, the end of a lease reaches the program by itself.
- **Hello may be 64 bytes long.** It is kept until the proof is over, because both proofs cover it. The one of today has 10.

### Tests

**On a computer**, with the real Bluetooth host as the device and as every phone, and a simulated radio. The phones calculate their
side themselves, for the label code with the package `spake2plus`. That code is in `tools/phone`, and only tests have it.

- `crates/auris/tests/secured.rs`: pair and become the owner; a second phone as a user; come back with the stored key, also after a
  restart; reset; a user who tries what only the owner may; the wrong code, no button, and after 60 seconds; an app that was
  installed again, whose old connection ends first; an owner without the phone key with a full list, who hears `OwnersPlace`; a phone
  with the address of another known one, in both ways; new Bluetooth keys for a known phone; and a phone that is served while the
  other one is at the long calculation.
- **A relay.** It passes everything on, and reads and changes nothing. It changes each of 14 frames in 9 ways. Each change
  was noticed, and the connection ended or the proof failed. He also changes the device ID, drops the last messages of the first pairing, or answers
  in place of the device. The first phone [got in all the same](#a-first-pairing-that-breaks-off).
- `crates/auris/tests/secured_breaks.rs`: the connection breaks after each packet, and the power goes at each write and erase, in five
  stories:

| Story | Breaks after a packet | Power cuts | Only a reset helped |
|---|---|---|---|
| The first phone | 19 | 45 | 0. [Before 29 December 2026](#a-first-pairing-that-breaks-off) 4 and 11 |
| The second phone | 19 | 27 | 0 |
| A phone whose app was installed again pairs with the label | 19 | 57 | 0 |
| A phone comes back with its key, and new Bluetooth keys | 13 | 39 | 0 |
| The owner removes the others | 16 | 30 | 0 |

  Until 29 December 2026 this page had one break more in each story. That was the last run, in which nothing broke.

- **After a check of our own**, which is not the outside review, these were added, and each fails without its repair: the time of a phone ends while flash stores it; a
  stranger asks without a pause while another phone pairs; a share that comes after the time of the one before it; several requests at once over a
  slow radio; and the session of a removed phone, which waits for the radio. `crates/connect/src/tests.rs` has the turns at the desk, a wake-up that
  a new phone took from the other one, and Bluetooth keys that stayed on the desk. The last one can only fail in an optimised build, so
  `scripts/check.sh` runs these tests like that too.
- **44 rules of the joining were broken on purpose**, one at a time: which phone has to go, what waits for what, the place and the new
  key in `Taken`, roles, seals, the end of a connection, and the desk between two connections. A test noticed 42. Seven of them only after the
  tests were improved. The other two change nothing, because a second place does the same: a message that does not open also ends the
  connection inside `crates/protocol`, and `Proved` for a phone that does not listen also fails when it is sent.

**In the emulator**, `examples/esp32/connect-test` runs the device and a phone on one ESP32, each with the real host, and without a radio. It
measures the stack and the times, and looks for secrets in the whole memory. [The numbers](../benchmarks/connect-secured-esp32.txt):

| In the emulator, not on a board | |
|---|---|
| Stack of the Bluetooth thread | 12,444 bytes |
| Stack of the thread of the door | 11,660 bytes |
| `Desk` and `Door` in memory | 992 and 1,520 bytes |
| The longest that the door works without a stop | 58 ms |
| Longest wait of a thread between the two, during the calculation | 0.2 ms |
| Answer to another question of the same phone, during the calculation | 0.2 ms at most |
| Example `connect` | 506,796 bytes of program. Step 7 cost 83,428 when it was built, and [the device ID one message earlier](#a-first-pairing-that-breaks-off) 708 |

**On the ESP32**, the same test [passes](../benchmarks/connect-test-esp32.txt) too, without the radio. There, the longest step of the door takes 355 ms, another question is
answered within 9.7 ms, and the answer to the share leaves after 1.5 seconds and not after half a second. Before the device ID was in that answer, it left
after 1 second. A thread between the two once waited 19.1 ms. Nobody has looked yet at why.
A build with the [200 disconnects](../benchmarks/connect-reconnect-esp32.txt) but without the device ID in that answer measured up to 0.41 seconds
for the door and 21 ms for that wait. The two changes together have not run on the ESP32.

Nothing secret was left after a phone was gone in the calculation, before `Proved`, after pairing, and after it came back. While
it is connected, only its keys inside AES are there.

**What that search does not see:** single words of the keys inside AES. `seal-test` looks for those.

**The keys of Bluetooth stay in memory.** The host has to keep them while it knows the phone, and the desk only passes them on. The test looks
for the key of its phone on the desk, and it is not there, neither while the phone is known nor after a factory reset. In the whole memory it was in 32 places
before the reset and in 25 after it. Those are the stacks, the memory of the Bluetooth host, and the simulated phone, which shares this memory and still
has its key. The test cannot tell them apart. So a removed Bluetooth key can stay in RAM until the next start. A factory reset asks for a
restart, `ForgetOthers` does not.

### Missing

- **The outside review.**
- **An Android phone that has the whole phone side.** With the example `connect`, [a Mac](../docs/mac-as-phone.md) passed over Bluetooth on
  31 December 2026, and [an iPhone](../docs/iphone-as-phone.md) on 1 January 2027, both with a test tool. So did
  [an Android phone](../docs/android-as-phone.md), but only its radio was part of that.
- **The app for a product.** Only the tools and phones of the tests know the other side.
- **The factory data in a program.** `read_factory_data` reads what `auris provision` wrote, tested on a computer only. The example `connect` still
  has a fixed record.
- **Values in the stack of another thread**, [as with sealing alone](connect-sealing.md#what-it-does-not-do).

## Tests

Beside those in the steps, for C-03 and C-04:

| Attack or accident | Has to happen |
|---|---|
| Power cut right after confirmV, 20 times | 20 tries are counted |
| `w0*M` as a share, for a right and a wrong guess | The same answer, the same count |
| Two phones start a proof at the same moment | One gets `Busy` |
| The random generator fails | No share leaves the device |
| The device asks for a cheap hash | The app stops |
| A recorded proof is sent again, or sent back to its sender | Refused |
| A known phone after a factory reset | `NotProved`, and no notification |
| Right code without the button, or after 60 seconds | `Closed` |
| Restart during a wait | The whole wait again |
| The connection breaks before `Proved` at the first pairing | The app comes back with its key, as the owner. The label code still gives `OwnersPlace`. [What was measured](#a-first-pairing-that-breaks-off) |
| A relay drops `Proved`, refuses the key and passes the label on | The phone is a user. At the first start without him, the app finds the key of the owner |
| The device ID in `Continue` 01 is changed | confirmV is wrong. The app stores nothing and sends no confirmP |
| Welcome says owner to an app without a key | The app gives no plain advice to reset |

## Not known yet

- The time of the check on the ESP32 with the radio running, and on RISC-V chips. Without the radio it is [measured](../benchmarks/connect-test-esp32.txt).
- Whether there is a good implementation for the app. Dart is not installed here, and we have not looked.
- What iPhone and Android do if only one side still has its Bluetooth keys. The device's side of it [was tested](#what-the-host-can-do) with
  simulated phones.
- Whether the time differences are enough for an attack over Bluetooth. That is a question for the review.

## What the owner has decided

On 28 December 2026 the owner agreed to all eight recommendations.

| | Question | Decided |
|---|---|---|
| 1 | Our own device side, or the package `spake2plus`? | Our own, on `p256` 0.13.2, with the outside review before anyone relies on it |
| 2 | May `spake2plus` be in the repository for tests only? It never gets into an image, but into `Cargo.lock` | Yes |
| 3 | May the device store `w0*M` and `w0*N`? | Yes. It costs 130 bytes, which are as secret as `w0`, saves about 0.15 s, and `w0` is never multiplied |
| 4 | Which hash for the code? It cannot change once a label is printed | `scrypt` with 64 MiB, after a test on the oldest phone. RFC 7914, and OpenSSL can check it. The computer tool needs a package for it |
| 5 | A package for AES-CCM? Only AES itself is there, through TrouBLE | Try the package `ccm` outside the repository first, like this one. We have not looked at it |
| 6 | How does a known phone prove itself? | AKEP2 with HMAC, and show it to the reviewer. Noise with a shared key would also protect old messages, but needs P-256 each time and more code |
| 7 | The longest wait after wrong codes | At most 5 minutes, instead of 1 hour. A stranger can then block a new phone for less long, and codes stay safe enough |
| 8 | Does the time problem of `p256` 0.13.2 get an item of its own on the roadmap? | Yes. It also concerns the Bluetooth pairing that Auris has today |

Later on 28 December 2026 the owner decided four more:

| | Question | Decided |
|---|---|---|
| 9 | May an app that was installed again keep the role of the **owner**, with the stored Bluetooth keys and the right label code? | No. [Only the phone key keeps it](#only-the-phone-key-keeps-the-owner). Without that key, a factory reset is needed. Built |
| 10 | Does [`replace_bond`](#new-bluetooth-keys-for-a-known-phone) stay, so that a known phone renews its Bluetooth keys without the label code? | Yes. An owner who did that and later loses the data of the app needs a factory reset. Built |
| 11 | What seals the messages? | AES-CCM of our own, with AES-128, in [`crates/seal`](connect-sealing.md). [Step 7](#step-7-all-parts-together) uses it |
| 12 | How do `w0` and `w1` come from the label code? | As RFC 9383 recommends, [byte by byte](connect-label-keys.md). `auris provision` uses it, and no app does yet |

On 29 December 2026 the owner decided three more:

| | Question | Decided |
|---|---|---|
| 13 | Does the device send its ID one message earlier, so that a broken first pairing does not lock the owner out? | Yes. [With its share](#a-first-pairing-that-breaks-off), and in the context of the proof. Built, and tested without a real phone. No outside expert has reviewed it |
| 14 | May an app keep every saved key until the person removes the device in the app? | Yes. Without that, a relay could [push the owner down to a user](#a-first-pairing-that-breaks-off) for good. The price is one more connection for each other key at every start, only for a phone that is a user. A rule for the app, and there is no app yet |
| 15 | May somebody nearby learn the device ID without the label code? | Yes. Only while pairing is open, after pairing over Bluetooth, and it costs one counted try. The ID gives no access |

## Still to decide

| | Question | Now |
|---|---|---|
| 1 | Is it right that a phone which takes no packet is disconnected after 4 seconds? | It is built like that in `auris::bluetooth` |
| 4 | Is it right that AES takes the [first 16 of the 32 bytes](#the-keys-for-sealing) of each key? Nothing said so before step 7 | It is built like that |
| 5 | What does an app hear if its new Bluetooth keys were not stored, although its proof was right? | [Nothing](#step-7-all-parts-together). It is in, and has to pair again the next time. Only the program hears it |
| 3 | What helps a device whose settings are damaged? A factory reset removes its phones, but [the count of tries is still lost](#limits-on-tries), so nobody can pair afterwards. More owners are sent to the reset now | Nothing helps. All settings would have to be cleared, and that also sets the count to 0 |
