# Proposal: pairing, permissions and ownership

Status: **proposal of 28 December 2026, not agreed.** Only step 1 and the start of step 2 are built, in
`crates/pairing`, which does not depend on the open questions. It follows the [protocol of
Auris Connect](connect-protocol.md), whose eight decisions are agreed, and answers what was left open
there: whether Auris uses the package `spake2plus`. [What the owner has to
decide](#what-the-owner-has-to-decide) is at the end.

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
| The app was installed again | Button and label. It keeps its role, if the connection uses the stored Bluetooth keys. In a new Bluetooth pairing anyone can claim an address, so that alone is not enough |
| The phone has forgotten the device in its Bluetooth settings | Button, but no label: the app still has its key |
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
| | `Event::Paired` | **It keeps no keys.** So a phone would have to pair anew on each connection, and that only works after the button. It needs a way to hand out the keys of a phone, take them back at the start, and say which phone has connected |

TrouBLE 0.7.0 has calls for the last one (`with_bond_information`, `add_bond_information`). We have not tried
them.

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
| 2 | `auris provision`: device ID, code, text of the QR code, factory data | A second version in Python gets the same values. A damaged copy is replaced by the other. The code is only on the label file, in no other output | **Now**: ID, code and QR text. After decisions 3 and 4: the rest |
| 3 | Stored Bluetooth keys in `auris::bluetooth` | Two hosts on a computer: after a restart, a known phone connects without the button, and a new one does not | **Once** `connect-bluetooth` is finished |
| 4 | SPAKE2+, device side | The values of the RFC, 200 random cases against Python, all bad points and shares, and both sides against `spake2plus`. In the emulator, no secret is left on the stack. Size, stack and instructions are in the roadmap | After **decisions 1, 2 and 3** |
| 5 | Proof with the phone key | Fixed test values from a second version. A replay, a changed byte and a swapped direction are refused | After decision 6 |
| 6 | Sealing | Published test values of AES-CCM. Every changed bit, repeated or missing message is refused. No request without a seal passes after the proof | After decision 5 |
| 7 | Joined with `crates/protocol` and Bluetooth | Two hosts on a computer: pair, become the owner, second phone, reconnect, reset. A relay in the middle cannot read or change anything | After 1 to 6, and both other parts |
| 8 | The app side | The same test values in the app. The hash takes less than 2 s on the oldest phone that we support | Looking for libraries: **now**. Building: after 4 to 6 |
| 9 | On the ESP32, with iPhone and Android | C-03 and C-04, and the measured size and time | After 7 and 8 |
| 10 | Outside review | Its findings are fixed. Until then, the documentation says that pairing is not reviewed | After 7, and before the format is frozen |

**Steps 1, 3 and the first half of 2 do not depend on the library.** Only step 4 does.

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
- What iPhone and Android do if only one side still has its Bluetooth keys.
- Whether the time differences are enough for an attack over Bluetooth. That is a question for the review.

## What the owner has to decide

| | Question | Recommendation |
|---|---|---|
| 1 | Our own device side, or the package `spake2plus`? | Our own, on `p256` 0.13.2, with the outside review before anyone relies on it |
| 2 | May `spake2plus` be in the repository for tests only? It never gets into an image, but into `Cargo.lock` | Yes |
| 3 | May the device store `w0*M` and `w0*N`? | Yes. It costs 130 bytes, which are as secret as `w0`, saves about 0.15 s, and takes `w0` out of the time differences |
| 4 | Which hash for the code? It cannot change once a label is printed | `scrypt` with 64 MiB, after a test on the oldest phone. RFC 7914, and OpenSSL can check it. The computer tool needs a package for it |
| 5 | A package for AES-CCM? Only AES itself is there, through TrouBLE | Try the package `ccm` outside the repository first, like this one. We have not looked at it |
| 6 | How does a known phone prove itself? | AKEP2 with HMAC, and show it to the reviewer. Noise with a shared key would also protect old messages, but needs P-256 each time and more code |
| 7 | The longest wait after wrong codes | 5 minutes instead of 1 hour. A stranger can then block a new phone for less long, and codes stay safe enough |
| 8 | Does the time problem of `p256` 0.13.2 get an item of its own on the roadmap? | Yes. It also concerns the Bluetooth pairing that Auris has today |
