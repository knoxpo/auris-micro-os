# Proposal: pairing, permissions and ownership

Status: **agreed on 28 December 2026**, all eight recommendations at the [end](#what-the-owner-has-decided). Built are step
1, the start of step 2, step 3 in `auris::bluetooth`, and [step 5](#the-proof-of-a-known-phone), the proof of a known
phone. No program uses them together yet. **No outside expert has reviewed any of this, so do not rely on it.** It
follows the [protocol of Auris Connect](connect-protocol.md).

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

## Recommendation

**Write the device side ourselves, on `p256` 0.13.2 and `sha2`, which Auris already uses. Take `spake2plus`
only as the partner in tests.** The method stays SPAKE2+ of the RFC, and P-256 stays that of the package.

**Its price:** protocol code of our own that needs the outside review before anyone relies on it. By estimate,
200 to 400 lines with tests. The old `crypto-bigint` 0.5.5 stays, for which there is an advisory about time
differences (RUSTSEC-2026-0387). Whether Auris reaches the functions that it names was not checked.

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
| 4 | Device | Continue | `01`, shareV (65), confirmV (32) | 98 |
| 5 | App | Prove | `02`, confirmP (32) | 33 |
| 6 | Device | Proved | The role. The first sealed message | |

- The app makes `w0` and `w1` from the code and the salt with a slow hash. It **refuses a cost below a fixed
  limit**, or a false device could ask for a cheap one.
- The context of the RFC holds a fixed name with a version, the bytes of Hello and Welcome, the cost and the
  salt. So nobody can change them unseen. The device ID is not in it, because the phone only gets it after the proof.
  The salt is different for each device too. The names are `auris app` and `auris device`.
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
6. **The answer to shareP leaves after a fixed time**, for example 0.5 s. That hides most of the time
   differences.
7. The calculation runs in three pieces of about 0.09 s (estimate), and Bluetooth goes on between them. So it needs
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

With a longest wait of 5 minutes, a year has room for about 105,000 tries, which find a code with a chance of
1 in 10 million. With 1 hour it is 1 in 125 million. Both only if someone presses the button all year.

**Its price:** someone near can use up the tries, and so keep a new phone out until the wait is over. Known phones
do not notice.

### If someone copies the flash

He has the keys of all known phones, and can try codes on a computer without a limit. A factory reset makes the
keys worthless, but the code stays as long as the label. So the hash has to be slow and need much memory.
`scrypt` with 64 MiB took 0.15 s of one core on our computer (OpenSSL, `N` = 65,536, `r` = 8, `p` = 1). All 2⁴⁰
codes would take one core about 5,300 years. Many computers together are faster, so **this delays, and does not
prevent**. Only encrypted flash does that.

## What is stored where

Sizes are calculated from the format of `crates/storage`, not measured.

| What | Where | Bytes | Factory reset |
|---|---|---|---|
| Device ID | Factory data | 16 | Stays |
| Cost, salt, `w0`, `L`, and `w0*M` and `w0*N` | Factory data | 247 with a version | Stays |
| Each known phone: role, phone ID, phone key, and its Bluetooth keys and address | Pairing keys | 89, or 112 in flash. 448 for four | Cleared |
| Count of tries | Settings | 1, or 32 in flash | Stays |
| Name | Settings | Up to 32, or 48 in flash | Cleared |

- Factory data has no format yet. Each of the two copies gets a sector of its own and a checksum. The program
  only reads it.
- **A phone is one record**, with its role. So a power cut leaves the whole phone or none, and never an owner
  without a key. The owner is the phone with that role.
- **`crates/storage` has room for this.** Of each kind, it keeps six keys and 496 bytes for the system. The lowest epoch of
  updates takes two keys and 64 bytes of the settings, Connect three keys and 112 bytes there, and five keys and 480 bytes
  among the pairing keys. So a program with full settings cannot stop the counter.
- If damage took one of the pairing keys and no owner is found, no new phone becomes the owner before a factory
  reset. The lost one may have been the owner.
- **On the phone:** the phone ID and key, in the key store of iOS or Android. The app stores them before it sends
  confirmP. If the connection breaks before `Proved`, it tries them the next time.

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
| Take and release a lease | | yes | yes |
| Commands of the product with `role = "user"` | | yes | yes |
| Commands with `role = "owner"` | | | yes |
| Set the name, remove all other phones | | | yes |
| Install an update | | | yes, if it is signed |
| Open pairing, factory reset | Only at the device | Only at the device | Only at the device |

`Connection` in `crates/protocol` already checks the role of each request. The owner has no right to a lease that a user
holds, and a user can renew it again and again. [Whether that stays](connect-protocol.md#what-c4-had-to-decide) is
open.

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
| The app was installed again | Button and label. It keeps its role, if the connection uses the stored Bluetooth keys. In a new Bluetooth pairing anyone can claim an address, so that alone is not enough. An owner whose Bluetooth keys [were replaced](#new-bluetooth-keys-for-a-known-phone) before gets `NotAllowed`, and needs a factory reset |
| The phone has forgotten the device in its Bluetooth settings | Button, but no label: the app still has its key. The new Bluetooth key can only be stored after that proof. `auris::bluetooth` does not give it out yet |
| The device was reset | Button and label. The person may have to remove the device in the Bluetooth settings of the phone first. To be tried |
| The owner has lost his phone | Factory reset |

## What the other two parts have to offer

Read on 28 December, while both were still being built. `connect-messages` was at commit `66e941a`.
`connect-bluetooth` was at `50d721c`, with changes that were not committed.

| Part | Is there | Missing |
|---|---|---|
| `crates/protocol` | `Prove`, `Continue`, `Proved`, roles, one answer for each request | `Prove` gets `Unknown`. It has to reach the pairing code, and be answered by `Continue` or `Proved` |
| | `Verified::new(role)`, which anyone can call | It should also take the keys of the connection. Then nobody can give a role without a proof |
| | 24 bytes free for sealing | `Joiner` refuses `C0`, `Frames` only writes `80`. After `verify`, both have to use only `C0` |
| `auris::bluetooth` | `allow_pairing_until`, which is the button | |
| | Values with up to 244 bytes, `notify`, `longest`, two connections | |
| | `Event::Paired`, and since step 3 also `Phone::key`, `Device::know` and `Event::Known` | A way for the program to replace the key of a known phone after a proof. Until step 5 it has to forget the old one first |

## A notice about the library for P-256

`p256` 0.13.2 uses `crypto-bigint` 0.5.5. The notice
[RUSTSEC-2026-0387](https://github.com/rustsec/advisory-db/blob/main/crates/crypto-bigint/RUSTSEC-2026-0387.md)
says that some of its calculations can take a different time for different secrets, before 0.7.6. We have not
looked at which of them `p256` uses. To check the signature of an update, no secret is needed, so that is not
affected. SPAKE2+ does calculate with secrets. So before step 4, this has to be looked at, or a newer `p256`
taken. TrouBLE 0.7.0 uses the old one too.

## Steps

The new code goes into `crates/pairing`. It knows neither Bluetooth nor a chip, so all of it runs on a computer.

| | Step | Done when | Can start |
|---|---|---|---|
| 1 | Rules and records: 60 seconds, tries, waits, one proof, phones, owner, reset. More room in `crates/storage` | With a simulated flash, the power goes at every write. No try comes back, there are never two owners, and no phone is there in part. The count also works with full settings | **Now** |
| 2 | `auris provision`: device ID, code, text of the QR code, factory data | A second version in Python gets the same values. A damaged copy is replaced by the other. The code is only on the label file, in no other output | **Now**: ID, code and QR text. The rest after the test of `scrypt` on the oldest phone |
| 3 | Stored Bluetooth keys in `auris::bluetooth` | Two hosts on a computer: after a restart, a known phone connects without the button, and a new one does not | **Built**, and tested like that. [What it does](#stored-bluetooth-keys). Not on the ESP32, and with no real phone |
| 4 | SPAKE2+, device side | The values of the RFC, 200 random cases against Python, all bad points and shares, and both sides against `spake2plus`. In the emulator, no secret is left on the stack. Size, stack and instructions are in the roadmap | **Now** |
| 5 | Proof with the phone key | Fixed test values from a second version. A replay, a changed byte and a swapped direction are refused | **Built**, and tested like that. [What it does](#the-proof-of-a-known-phone). Not on the ESP32, not with a phone, and not reviewed |
| 6 | Sealing | Published test values of AES-CCM. Every changed bit, repeated or missing message is refused. No request without a seal passes after the proof | After the trial of `ccm` outside the repository |
| 7 | Joined with `crates/protocol` and Bluetooth | Two hosts on a computer: pair, become the owner, second phone, reconnect, reset. A relay in the middle cannot read or change anything | After 1 to 6, and both other parts |
| 8 | The app side | The same test values in the app. The hash takes less than 2 s on the oldest phone that we support | Looking for libraries: **now**. Building: after 4 to 6 |
| 9 | On the ESP32, with iPhone and Android | C-03 and C-04, and the measured size and time | After 7 and 8 |
| 10 | Outside review | Its findings are fixed. Until then, the documentation says that pairing is not reviewed | After 7, and before the format is frozen |

**Steps 1, 3 and the first half of 2 do not depend on the library.** Only step 4 does.

## Stored Bluetooth keys

This is step 3. **A stored key says only that this is the same phone as before.** It is not allowed anything
because of that. The proof with the phone key, step 5, comes on top.

### One list

The record of a phone in `crates/pairing` stays the only list. It holds the 40 bytes that `Key::to_bytes` gives:
format, address, the key that resolves the changing address of a phone, and the key of the encryption.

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
| The phone has forgotten the device | It can use values without `paired`. While pairing is open, it can pair, but `Phone::key` gives `Taken`, and the known key stays |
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
| It gives subscriptions to an address, before any encryption | They are deleted on each connection |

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

- **Anything on the ESP32 and with a real phone.** It is not known whether the closed controller takes the commands
  for its list of addresses. If it refuses, the host does that work.
- **Subscriptions that stay, Service Changed and the hash that each phone has seen.** They belong to an address
  in the host, and are given out before the encryption, so they would not be sound. A known phone has to
  subscribe again. After an update that moves values, the program should forget its phones.
- **An address of the device that changes.** So it can be recognised.
- **A new key for a known phone.** That is allowed only after a proof, step 5.
- An example and a storage for programs in the `auris` package. Only the test joins the two parts.

## The proof of a known phone

This is step 5, in `crates/pairing/src/known.rs`. **No outside expert has reviewed it.** It ran on a computer and in
the emulator, not on an ESP32. Nothing uses it yet: it is not joined with the protocol or with Bluetooth, and
messages are not sealed. The phone key comes from the first proof with the label code, step 4.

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

`crates/pairing/tests/known_phone.py` is a second version, and `known_phone.txt` has three fixed cases.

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
  the two keys. But until messages are sealed, he can change what comes after the proof. And he can get [his own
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
- Only `KnownProof::finish` makes a `Proved`, and only that has the role and the keys. It cannot be copied. It is
  cleared when the connection drops it.

### New Bluetooth keys for a known phone

A person can remove the device in the Bluetooth settings of the phone. The app still has its phone key. After the
button, a new Bluetooth pairing and this proof, `Proved::replace_bond` stores the new Bluetooth keys. ID, phone key and
role stay.

- It needs a `Proved`, so the phone key was used in this connection. **That does not say that the Bluetooth keys are those
  of the phone**, as the next part shows. They have to come from the same connection. The rule cannot check that, so the
  program must.
- It refuses if another record has the same address, if Bluetooth says that the address belongs to another known phone, or
  if the phone was removed since its proof.
- The record remembers that its Bluetooth keys were replaced, with one bit in the byte of the role. A new proof of
  the label code stores a record without it.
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

Whoever also knows the label could use such a key to take the place of the owner, as an app that was installed again. So
the device refuses the place of the owner to Bluetooth keys that were replaced, with `NotAllowed`. A user's place can
still be taken like this, by someone who could become a user anyway. That user then needs the label again.

**Its price:** if an owner has paired anew like this and later loses the data of his app, only a factory reset helps.

**The first pairing has the same gap, and it is still open.** `Pairing::finish` stores the Bluetooth keys of a relay in the
same way. They have no mark, so with the label he can take over from the owner later. To close it, no stored Bluetooth
key may keep the place of the owner. Then each owner who installs the app again needs a factory reset. The owner of Auris has
to decide that, and also whether `replace_bond` stays at all. Without it, a phone that has forgotten the device needs the
label again and becomes a new phone.

**What is missing in Bluetooth:** when a known address pairs again, `Phone::key` gives only `NoKey::Taken` with the
place. The new key is held back, so the program cannot pass it on. It has to give out the key together with the place.
After `replace_bond`, the program gives the new list to `Device::know`. Both have to be tested with two hosts, and
with a real phone.

### Tests

`crates/pairing/tests/known.rs` and `new_bond.rs`:

- Three fixed cases and 200 random ones agree between the device side, the app side of the tests and the version in
  Python.
- Each of 1,472 changed bits in Hello, Welcome, device ID and the three proofs is refused. So are messages that are cut
  or longer.
- Replays, a proof that goes back to its sender, swapped messages and keys, a removed phone, a factory reset, a reset
  that was not finished, two phones at once, flash that fails at each read, and generators that fail or repeat.
- Power cuts at every write while the Bluetooth keys change, in the settings of Micro and both sizes of Lite, with
  free and with full flash. There were always the old or the new keys, the new ones always with their mark, and no other
  phone changed.
- A relay that passes everything on: his keys are stored, and they do not give him the place of the owner, also after a
  restart. The proof of the label code was not part of this test.
- 53 rules were broken on purpose, and each time a test failed. At first five were not noticed, and the tests were
  improved.

`examples/esp32/known-phone-test` looks for secrets on the stack, in the emulator. It found some at first, so the
device now clears more of the stack after each step. The proof adds 15,696 bytes to a program. 12,975 of them are
SHA-256, which the check of the label code needs too.
[The numbers](../benchmarks/known-phone-esp32.txt) are from the build and the emulator, not from a board.

### Still open

**The app gets the device ID only after `Proved`.** If the connection breaks between the last message of the label proof
and `Proved`, the phone is stored on the device. But the app has no device ID, so it cannot do this proof, and needs the
label again. The device could send its ID one message earlier, with its own proof of the label code. That
changes step 4, and the owner has to decide it.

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

## Not known yet

- The time on the real ESP32, also with the radio running, and on RISC-V chips.
- Whether there is a good implementation for the app. Dart is not installed here, and we have not looked.
- The size of steps 1, 5 and 6.
- What iPhone and Android do if only one side still has its Bluetooth keys. The device's side of it [was tested](#what-the-host-can-do) with
  simulated phones.
- Whether the time differences are enough for an attack over Bluetooth. That is a question for the review.

## What the owner has decided

On 28 December 2026 the owner agreed to all eight recommendations.

| | Question | Decided |
|---|---|---|
| 1 | Our own device side, or the package `spake2plus`? | Our own, on `p256` 0.13.2, with the outside review before anyone relies on it |
| 2 | May `spake2plus` be in the repository for tests only? It never gets into an image, but into `Cargo.lock` | Yes |
| 3 | May the device store `w0*M` and `w0*N`? | Yes. It costs 130 bytes, which are as secret as `w0`, saves about 0.15 s, and takes `w0` out of the time differences |
| 4 | Which hash for the code? It cannot change once a label is printed | `scrypt` with 64 MiB, after a test on the oldest phone. RFC 7914, and OpenSSL can check it. The computer tool needs a package for it |
| 5 | A package for AES-CCM? Only AES itself is there, through TrouBLE | Try the package `ccm` outside the repository first, like this one. We have not looked at it |
| 6 | How does a known phone prove itself? | AKEP2 with HMAC, and show it to the reviewer. Noise with a shared key would also protect old messages, but needs P-256 each time and more code |
| 7 | The longest wait after wrong codes | At most 5 minutes, instead of 1 hour. A stranger can then block a new phone for less long, and codes stay safe enough |
| 8 | Does the time problem of `p256` 0.13.2 get an item of its own on the roadmap? | Yes. It also concerns the Bluetooth pairing that Auris has today |
