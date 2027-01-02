# Proposal: from the label code to the keys

Status: **proposal of 28 December 2026.** The method was agreed that day: `w0` and `w1` come from the label code as RFC
9383 recommends, with `scrypt` and 64 MiB. This page fixes every byte of it. **No outside expert has reviewed it, so do not
rely on it, and print no label yet.** What has to happen first is [at the end](#before-the-first-label).

It belongs to the [proposal for pairing](connect-pairing.md). The device never does this calculation. The app does it for each
new pairing, and `auris provision` once for each device. [`auris provision`](../apps/docs/content/docs/cli/provision.md) is built, and
tested on a computer only. The app does not exist yet. There are [test values](#test-values) for both.

## The rule, version 1

`‖` joins bytes. `len` is a length in 8 bytes, the lowest first. Sections are those of [RFC
9383](https://www.rfc-editor.org/rfc/rfc9383).

| | Step | From |
|---|---|---|
| 1 | `code` is the 8 characters of the label, as [below](#which-characters) | Ours. Section 3.2 asks each application to say it |
| 2 | `password` = `len(code) ‖ code ‖ len(prover) ‖ prover ‖ len(verifier) ‖ verifier`, 53 bytes | Section 3.2. `len` is defined in section 3 |
| 3 | `prover` is `auris app` (9 bytes), `verifier` is `auris device` (12 bytes), without a zero byte | The names that the device puts into the transcript of section 3.3 |
| 4 | `output` = `scrypt(password, salt, N = 65536, r = 8, p = 1)`, **80 bytes** | Section 3.2 names `scrypt`, and wants at least 80 bytes for P-256 |
| 5 | `w0` = the first 40 bytes modulo `n`, `w1` = the last 40 bytes modulo `n`. **The first byte is the highest** | Section 3.2. It does not name the order of the bytes, so that is ours |
| 6 | If `w0` or `w1` is 0: [stop](#if-a-number-is-zero) | Ours |
| 7 | `L = w1*P`. `M` and `N` are the points of the RFC. `w0*M` and `w0*N` are calculated too | Section 3.2 for `L`, section 4 for `M` and `N`. The two products are ours, to save time on the device |

- `n` is the order of P-256, `ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551`. The RFC calls it `p`.
  This is another `p` than that of `scrypt`.
- `w0` and `w1` are stored with 32 bytes, the highest first. Points have 65 bytes: `04`, x, y.
- **The salt** is 16 random bytes, new for each record. They go into `scrypt` as they are, not as text. The RFC has no
  salt in its formula, but `scrypt` takes one. It must not come from the code, the device ID or an address.
- **The cost** is the RFC's own proposal with twice the memory: section 3.2 recommends `N` = 32768, `r` = 8, `p` = 1 where
  nothing else is agreed. Ours needs 64 MiB. As three bytes it is `10 08 01`: the exponent of `N`, `r`, `p`.

### Which characters

| | |
|---|---|
| On the label | `K7RM-4XPC`, and the QR code `AURIS:1:K7RM4XPC` |
| Into the calculation | `K7RM4XPC`, 8 bytes of ASCII: `4b 37 52 4d 34 58 50 43`. Capital letters, no hyphen, nothing of `AURIS:1:` |
| Alphabet | `ABCDEFGHJKLMNPQRSTUVWXYZ23456789`, 32 characters |

Typed text and scanned text have **two rules, and the app needs two functions**. What it does with **typed or pasted** text, in
this order:

1. It leaves out spaces, tabs, line ends, the two spaces that do not break (U+00A0, U+202F), the hyphen, and the dashes that
   a phone may put in its place (U+2010 to U+2015, U+2212).
2. It makes `A` to `Z` out of `a` to `z`, and of nothing else. It must not use the language of the phone for that: in
   Turkish, the capital of `i` is another letter.
3. If 8 characters of the alphabet are left, that is the code. Otherwise it is none, and the app says so without asking
   the device. That costs no try. With more than 8, it also says that the label may be newer than the app.

So the whole QR text `AURIS:1:K7RM4XPC` is no code here, because `:` and `1` are left.

**It repairs nothing.** `0`, `O`, `1` and `I` never occur, so the app can say which character is wrong, but not which one was
meant. `B` and `8`, `S` and `5`, `Z` and `2`, `G` and `6`, `U` and `V` can be mixed up too. All of these are in the
alphabet, so the app cannot notice it, and a wrong one costs a try. An app may show such pairs after a wrong code. It must not
try others by itself.

**A scanned text** gives one of three results. Nothing is left out or repaired:

| Text | Result |
|---|---|
| Exactly `AURIS:1:` and 8 characters of the alphabet | The code |
| `AURIS:`, a number from 2 up in the digits `0` to `9`, without a zero in front, then `:` and anything | The label is newer than the app, which says that it needs an update |
| Everything else, also `K7RM4XPC` alone or with small letters | Not a label of Auris |

### Two versions that are not the same

- **The number in the QR text** says only how the label is made: the alphabet, the length, and what follows.
- **The version of the record** says how the code becomes the keys. The app learns that only from the
  [first answer](#what-the-app-accepts) of the device, and never from the QR text.

So a new hash does not change the number on the label. If a factory writes a new record with a rule 2 for an old label, the label
still says 1, and the app follows the device.

**Typed text has no version.** So that an old app can notice a later label, this is fixed now: **a label with another number must
have more than 8 characters** after step 1. Then the old app refuses the typed text, and says that it may need an update. A
second kind of label with 8 characters is not allowed, because an old app would take its code as one of today.

### The names

The device puts `auris app` and `auris device` into its transcript (`CodeRecord::transcript` in `crates/pairing`, branch
`feature/pairing-code`). So the same two go in here. **They are not empty.** If a name is not known, section 3.2 wants a length of
zero and nothing after it. In section 3.3, the RFC says that the names should not be empty where it is not clear who the two
sides are, because of attacks in which somebody is taken for another.

**The names say which side somebody is, and not which device.** They are the same for all devices. What tells two devices
apart is the salt, which is in `scrypt` and in the transcript, and the code. The device ID is in the transcript too, since 29 December
2026. It is not a name of the verifier, because the app only gets it [with the share of the device](connect-pairing.md#a-first-pairing-that-breaks-off).

So this happens with the label of device A at device B:

- The app gets the salt of B and calculates with the code of A. The numbers are wrong, the proof fails, and **B counts a wrong
  try**. The app cannot say “this is the label of another device”, only “wrong code”.
- Only if both devices have the same code by chance does it work. For two devices that is 1 in 2⁴⁰. Among a million
  devices, two with the same code exist somewhere with a chance of about 36%. That does not help anyone who does not
  know which two.
- A successful proof says “this device has a record for this code”. It does not give the app the ID of the device.
- The record of A is worth nothing for trying codes of B, because the salts differ. So nobody can prepare one table for
  all devices. But the device tells its salt to anyone who starts a proof while pairing is open. So for one device, he can
  prepare a table before he has its record.

### If a number is zero

The RFC lets both be from 0 to `n - 1` (section 3.2), and does not say what to do with 0. We refuse it. With `w0` = 0 the
shares would not be hidden, and `w0*M` would be the point at infinity, for which there is no form with 65 bytes. With `w1` = 0
the same is true for `L`.

- `auris provision` takes a new salt and starts again.
- The app stops before it sends its share. It treats the device as one that it cannot pair with.
- The device already refuses a record with `w0` = 0, or with a point that is none.

By chance this happens once in about 2²⁵⁵ codes, so no test will ever meet it with real codes. The
[test values](#test-values) have the 80 bytes for it: 0, `n`, `2n` and the largest multiple of `n`.

## What can change, and what cannot

**The label has only the code.** Neither the hash nor its cost is printed. This is what is fixed, and for how long:

| Fixed | From when | Until |
|---|---|---|
| The 8 characters, the alphabet, the text `AURIS:1:`, and that there is [no check character](#a-check-character) | The label is printed | As long as the label exists |
| Salt, cost, names, the order of the bytes, 80 bytes, the reduction, `M` and `N` | The record is written | As long as the device has this record |

**Nobody can calculate the record again without the code, and the device does not have the code.** So an update of the
firmware cannot change the second line. The app has to know the rule of version 1 as long as one device with it is in use.
With the label in hand, a factory or a service could write a new record for the same label. No tool for that is planned.

**The record can carry other values for later devices.** It has a version (1 byte), the cost (3) and the salt (16) in front
of its secrets:

- **Salt:** different for each device already.
- **Cost:** a later device can have a higher one. The app gets it in the first answer. But an app of today
  [refuses it](#what-the-app-accepts), so the app has to be updated first.
- **Version:** any other change needs a new one, for example another hash or other names.

**One gap: the device does not send the version.** Its first answer is `00 ‖ cost ‖ salt`. So an app cannot see that a
device has a rule 2, would calculate with rule 1, and use up a try. Nothing has to change now if this is agreed: **a
device with another version than 1 gives its first answer with another first byte than `00`**, and an app that does
not know this byte says that it needs an update. The new byte must not be one that the messages use already (`00`, `01`, `02`,
`10`, `11`). This page does not change `crates/pairing`.

### What the app accepts

In version 1 only the cost `10 08 01`, and 16 bytes of salt. Everything else ends the pairing before anything is
calculated and before the app sends its share, so it costs no try. What the app says, checked in this order:

| First answer of the device | The app says |
|---|---|
| Another first byte than `00` | This app may be too old for this device. Look for an update |
| `00`, but not 20 bytes in all | The device gave a wrong answer |
| One of the three bytes of the cost is higher than ours | This app may be too old for this device. Look for an update |
| None is higher, but one is lower | A warning: this may not be a real device. Do not go on |

It says “may”, because a false device can send a higher cost too. The app cannot tell the two apart. This table follows the
recommendations for questions 3 and 4 [below](#to-decide).

Why there are limits:

- **Lower:** as far as we can see, a false device gains nothing from a cheap hash, because the app never confirms first. The
  limit is there in case we are wrong, or an app makes that mistake.
- **Higher** could make a false device fill the memory of the phone.

## A worked example

The code `K7RM4XPC` with the salt `a0a1…af`. **This code and all others on this page are public. Never print them on a
label.**

```text
code       4b37524d34585043
salt       a0a1a2a3a4a5a6a7a8a9aaabacadaeaf
cost       100801

password
  0800000000000000 4b37524d34585043             8, K7RM4XPC
  0900000000000000 617572697320617070           9, auris app
  0c00000000000000 617572697320646576696365     12, auris device

output, w0s
  123710a80208b058a5f694af20a61a18393d29636d0dac1a631c2aee119c38be
  6a84b353435f6b88
output, w1s
  3c3c21da4e21d9c42cbb53a74ed375fb74330eff3df2309c2054784bca87cc81
  5bb28e6154cc3c6c

w0
  a7ff45070c6659183e035a80fa0e6aa37539851b091b0cc6ad274a94014e5a88
w1
  7add2d6ac4757a5d83fcaefb4b57c269bf00438e87a4b920911de2782197c96e
L
  04dbf2bded56298132fbcd5f3f404336cb77959951b6f991518db0de6bd8eda4
  fc8c7b37aa59c55b21a17bfc1c4269df52126688f9f31a23b31deeffe4845b38
  54
w0*M
  041396351fb3b268d99562f77a569bd2fbb75c188f9e4a8fd41434688893c455
  06da59b2a75c6e4102c335059b027baa09c3a28eb15e1b10cd49ca0f88164ada
  1d
w0*N
  0453a4e6fbef9d497ff85ecaf09dfe717654b6290a956ceab05f4673757dbcb1
  f3bb0b9d25635d12361227cf76996cfe1b5d27162e8815db61f9b3aba3caeed4
  6a
```

The record is `01 100801`, the salt, `w0`, `L`, `w0*M` and `w0*N`, 247 bytes. `w1` is in no record. Only the app calculates it, and
`auris provision` for `L`.

Two more, to show what a change does:

| | `w0` | `w1` |
|---|---|---|
| `K7RM4XPC`, but the salt `1011…1f` of another device | `274dcc43c671587f05f9cda5795ef270a3424a8c784573c61fd8340c8484739a` | `13e3cee57077370a06626f4067f99d5aa5b4c73d628d0dc4f033c822918ba5a5` |
| The salt of the example, but the code `K7RM4XPD` from another label | `8887dfcdf2dcb78d8394d4f7a52c70f89f401a87bfbf467c52429d16de71f2a6` | `ee6e5e5762f9f613630e114a0f26a4a24c1691ca53b085b5826dc653c8a09ad6` |

## Test values

[`label_keys.txt`](../tools/cli/tests/label_keys/label_keys.txt) has one `name hex` in each line. A case begins with `kind`:

| Kind | Cases | What is in it |
|---|---|---|
| `code` | 4 with the real cost, 8 random ones with a cheap one | Everything from the code to the record of 247 bytes. The app must be able to calculate the cheap ones in its tests, but [refuse](#what-the-app-accepts) them from a device |
| `output` | 27: 8 random, 9 with a zero, 10 next to a limit | From the 80 bytes on. `refused` stands where a number is 0 |
| `typed` | 23 | What a person types or pastes, in UTF-8, and the code that comes out, or `refused` |
| `scanned` | 28 | The text of a QR code, and the code, `newer` or `refused` |
| `answer` | 18 | The first answer of a device, and `taken`, `newer` or `refused` |

They come from a [second version in Python](../tools/cli/tests/label_keys/label_keys.py), which has its own `scrypt` and P-256
and needs nothing but Python. `auris provision` does all steps too, and gets the same 12 records. These checked the Python:

| What | With |
|---|---|
| `scrypt` in it | Three test values of RFC 7914, section 12. The fourth, with 1 GiB, was not tried |
| `password`, all `output`, `w0`, `w1`, `L`, and the cases `typed`, `scanned` and `answer` | [A program for bun](../tools/cli/tests/label_keys/label_keys.js), whose `scrypt` and P-256 are not from us. The fixed file and 1,000 random cases |
| All `output` that come from a code | OpenSSL 4.1.1, by hand |
| `password`, `w0`, `w1`, all points, the record, and the cases `typed`, `scanned` and `answer` | [`label_keys.rs`](../tools/cli/tests/label_keys.rs), with `p256` 0.13.2, the package of the device. It runs with all other tests. It does not calculate `scrypt` |
| `w0`, `w1`, `L`, and what is refused | The package `spake2plus` 0.1.0, by hand, outside the repository |
| Whole proofs | By hand, outside the repository: the device side of `feature/pairing-code` at commit `779b346`, with `spake2plus` as the phone. Each of the 12 records took its own code. In the 132 other pairs the proof failed, and one try was counted |

Ten steps in the Python were made wrong on purpose, one at a time: the lengths, the names, the order of the bytes, the halves, the
hash, the reduction, the points and the order of the record. Each time at least one of the two programs noticed it. Nine more in
the rules for typed text, scanned text and the first answer were all noticed by the program for bun.

RFC 9383 has test values, but they begin with `w0` and `w1`. **So no published value checks steps 1 to 3 and 5.** That
is a question for the review.

The files are beside the tests of the `auris` command, because `auris provision` is there. The tests of `crates/pairing` can read
the same file.

## If someone has stolen the record

Then he does not need the device, no button and no counter. For each code he calculates `scrypt` once and compares `w0`. P-256 costs
him nothing.

**The number of codes** is 2⁴⁰, about 1.1 million million. On average he needs half of them.

**The time**, for all codes of **one** device. Only the first line was measured, the others are calculated:

| With | Codes in a second | All codes | Assumption |
|---|---|---|---|
| One core of our computer | 6.7 | 5,200 years | 0.15 s for each, OpenSSL |
| One graphics card, RTX 4090, program of 2022 | About 450 to 1,800 | 20 to 80 years | [A public measurement](https://gist.github.com/Chick3nman/32e662a5bb63bc4f51b847bb422222fd) with hashcat 6.2.6 of October 2022 gives 7,126 in a second with 16 MiB. With four times the memory, the work is four times as much. If its memory becomes the limit, it can be up to sixteen times |
| The same card, program of today | About 1,000 to 5,700 | **6 to 34 years** | [hashcat 8.1.0](https://github.com/hashcat/hashcat/releases/tag/v8.1.0) of 30 November 2026 says that it is 2.3 to 3.2 times as fast at `scrypt` on this card. It does not say than which version. We take the one of 2022. If it means a later one, the card is faster still |
| The same, at the limit of its memory | At most 7,500 | 5 years | It moves 1,008 GB in a second, and each code needs 128 MiB of that. Tricks that use less memory and more calculation are not counted |
| 100 such cards | | **3 weeks to 10 months** | 100 times as fast as both lines for one card |

At an assumed rent of 0.40 dollars for each card and hour, all codes cost about **20,000 to 270,000 dollars**, and half of that on
average. **Count with the lower end:** about 21,000 dollars for all, 11,000 on average. Chips made only for this would be cheaper to
run. We did not calculate them.

**This number falls during the life of a label.** Better software alone made the same card two to three times as fast. Nobody has
measured our cost of 64 MiB with a program of today. That should be done before the decision about the 8 characters.

The [proposal for pairing](connect-pairing.md#if-someone-copies-the-flash) says 5,300 years for one core. That is right, but it is not
the number that counts.

**What the 64 MiB give:** each try costs much more than with a quick hash. A plain SHA-256 would let one card try all codes
in about a minute. Twice the memory costs an attacker two to four times as much.

**What they do not give:** safety against somebody with money and patience. They only delay him. And they do nothing against
these, for which no code has to be tried:

- Who has the record can **pretend to be this device** to a phone that pairs. He needs only `w0` and `L`. Who has the
  code can do that [without any record](#a-label-that-was-photographed).
- Who can read the record from flash can read the keys of all known phones there too.
- Who holds the device can often just read the label.

**What the 8 characters give:** over Bluetooth, with 3 tries for each press and the long waits, a code is found with a
chance of about 1 in 10 million in a year, if somebody presses the button all year. For that, 40 bits are plenty. Against
a stolen record they are few. Each further character makes it 32 times as hard:

| Characters | Bits | One card, all codes | |
|---|---|---|---|
| 8 | 40 | 6 to 80 years | Agreed |
| 10 | 50 | 6,000 to 80,000 years | Two more characters to type |
| 12 | 60 | 6 to 80 million years | |

Once he has found the code, he can do all that is in the next part. Encrypted flash would protect the record itself. Auris does not
have that.

## A label that was photographed

Who knows only the code needs no record, no `scrypt` for many codes and no money. He can do this:

- **At once, without the real device and without its button: pretend to be this device** to a phone that pairs. The app takes the
  salt from whoever answers. So he invents one, and makes a record of his own from the code. We calculated this once with the
  Python of this page and a cheap hash, not over Bluetooth: the false device and the app got the same shared numbers, so the app
  would believe it. He has to be near when the person pairs, and the phone has to connect to him.
- **When somebody presses the button: pair with the real device** as a new phone.
- **Both together:** stand between the phone and the device during the pairing, and read and change everything. Sealing does not help
  then, because he has the keys of both sides.
- If he passed on the first pairing of the owner and learns the code later, he can take the place of the owner. The branch
  `feature/pairing-code` describes that in the [proposal for pairing](connect-pairing.md), under “Known weaknesses”.

It does not give him the keys of phones that have paired already without him. By their proof they still notice a false device.

**This lasts as long as the label.** A factory reset does not help, because the code stays. Only a new code with a new record and a
new label does, and the old label has to be destroyed. So the label should not be where strangers see it, and the app should say
that nobody should share a picture of it.

## A label that is lost or cannot be read

- Phones that are known go on working. They have keys of their own.
- **No new phone can pair**, and also no phone whose app was installed again. The device does not have the code and cannot show it.
- If the label file still has the code, the same label can be printed again.
- Otherwise the only way back is a new code, record and label, written over the cable: `auris provision --replace`. The
  program then has to remove the phones that were paired.

**Whether the label file is kept is open** ([question 6](#to-decide)). Kept, it is a list of the codes of all devices. Each of them is
enough to pretend to be that device. Deleted, a lost label means the cable.

## What `auris provision` needs

**Points 1 to 10 are built, and tested on a computer** with a stand-in for the board. Point 11 is missing. What was chosen while building:

- **The hash is our own**, in [`scrypt.rs`](../tools/cli/src/provision/scrypt.rs), about 100 lines on the `sha2` that is there. That goes against the
  rule that Auris writes no hash where a used one exists. The reason: no package was approved. It gives three test values of RFC 7914 and the 12
  cases of this page. It clears its buffers, but not the states of SHA-256 or what the compiler copied on the stack. [Question 2](#to-decide) stays open, and a package can take its place.
- **The factory data** is described in [`factory.rs`](../crates/pairing/src/factory.rs): a name, ID, record and checksum, 272 bytes, at the
  start of each of the first two sectors. Serial number and board are not in it, because nothing uses them. Another format gets another name.
- **The label file** has the ID, the code and the QR text. The QR code is not in it as a picture.
- **Numbers from the system** work on macOS and Linux. On Windows the command says that it cannot do it.
- **Ctrl-C** in the middle can leave a folder with the record behind, which only its owner can open.

The list as it was written before:

1. **The hash.** A package for `scrypt`, [below](#which-package-for-scrypt).
2. **Steps 5 to 7**, on `p256` 0.13.2, which the command already has. Then the record, checked against the test values.
3. **Random numbers:** 16 bytes for the ID, 5 for the code, 16 for the salt, each on their own. The command has a source for
   macOS and Linux in `ota/key.rs`, but only for 32 bytes, and none for Windows.
4. **The format of the factory data.** It does not exist. Two copies, each in a sector of its own and with a checksum, with room
   for more than the record: device ID, serial number, board. All profiles have at least 8 KiB, so two sectors.
5. **Reading it on the device**, with the choice of the good copy. It gives the 247 bytes to `CodeRecord`.
6. **Writing it over the cable**, reading it back, and comparing. A device that has a record keeps it, unless the
   person says otherwise: a new one makes the printed label worthless.
7. **The label file.** The only place with the code besides the label, readable only by its owner, with the text and the QR text. How long
   it is kept is [open](#to-decide). Whether
   it also has the QR code as a picture is open. That would need a package or code of our own.
8. **The order after a power cut or a break.** First the label file, then the device. Otherwise there can be a device whose code nobody
   knows.
9. **Silence:** no code, salt, `w0`, `L` or record on the screen, in `--json`, in an error or in a log, and nothing of it in the
   arguments of another program, because others on the computer can see those. Tests have to look for it.
10. **Clearing** of the code, the 80 bytes, `w0` and `w1` in the memory of the computer.
11. **One proof for each device** before it leaves: the app side against the device, with the code of the label file.

### Which package for `scrypt`

**None was added, downloaded or tried.** This is from the pages of crates.io, the advisories of RustSec and the list of open problems,
read on 28 December 2026. The owner decides.

**Recommendation: [`scrypt`](https://crates.io/crates/scrypt) 0.12.0 of RustCrypto**, without its extras, only in the `auris`
command and never in a device. First a trial outside the repository, with the values of this page.

| | |
|---|---|
| Who | RustCrypto. `p256` and `sha2` in Auris are from the same project |
| Age | The first version is from 2018. 0.12.0 is from 22 April 2026, the version before it from March 2023 |
| Licence | MIT or Apache-2.0, like Auris |
| Size | 25 KB packed, 830 lines, with what we do not need. It takes any length of output, a salt as bytes, and our cost |
| New packages | 8 on this branch: `scrypt`, `pbkdf2` 0.13.0, `salsa20` 0.11.0, `cipher` 0.5.3, `inout` 0.2.6, `hmac` 0.13.0, `ctutils` 0.4.9, `cmov` 0.5.4. Together 244 KB packed. `feature/pairing-code` brings the last three already, for its tests. It uses the `sha2` 0.11.3 that is there |
| Two versions of one package | `cipher`, `inout` and `hmac`, because TrouBLE and `p256` use older ones. Only the size of the build grows |
| Advisories | None for `scrypt`, `pbkdf2`, `salsa20`, `cipher`, `inout` and `hmac`. For `cmov` (RUSTSEC-2026-0003) and `ctutils` (RUSTSEC-2026-0385) there is one each, repaired in 0.4.4 of each, so before these versions |
| Known fault | [It does not clear its memory](https://github.com/RustCrypto/password-hashes/issues/938). Who reads that memory later can try codes without the 64 MiB. It is still open. The command ends soon after, and other programs get only empty memory from the system, but a copy on disk (swap) or of a crash is possible |
| Outside review | We found none that covers it |

The other ways: 0.11.0 has 268 lines, but wants the older `sha2` 0.10 and is from 2023. The `openssl` of the computer is no way,
because it takes the password as an argument that others can see, and the one of macOS has no `scrypt`. To write it
ourselves would be short, but Auris does not write a hash itself where a used one exists.

The app needs an implementation of its own. We have not looked for one in Dart.

## Before the first label

1. **The speed test on the oldest phone that we support.** Nobody has done it. If 64 MiB are too slow or too much there, the cost
   changes, and all fixed values on this page with it.
2. The outside review of this rule, together with the check on the device.
3. A decision about the [questions](#to-decide). Before the one about 8 characters, a measurement of the cost `10 08 01` with the
   newest hashcat on a rented card.
4. `auris provision` and the app both give the test values, and a real phone has paired with a real device by its label.

## A check character

Today the app cannot notice a letter that was mixed up inside the alphabet. The ten characters `B 8 S 5 Z 2 G 6 U V` are easy to mix
up, and about 95% of all codes have at least one of them. Each such mistake costs one of 3 tries, and the person only reads
“wrong code”.

A ninth character, calculated from the other eight, would change that. The app would notice **every single wrong character**
without asking the device and without using up a try. With the right formula, it would also notice two neighbours that changed places.
Two wrong characters would get through once in about 32 times.

- **It gives no safety against a stolen record or a photographed label**, because it is not random.
- **Its price:** one more character to type, and 17 characters in the QR code instead of 16. They still fit into the smallest one, but
  with less room to repair damage (level M instead of Q).
- **It cannot be added to labels that are printed.** If it comes, it comes before the first label, and this page, the test values
  and `crates/pairing/src/label.rs` change.

## To decide

| | Question | Recommendation |
|---|---|---|
| 1 | Do 8 characters stay, now that a stolen record may cost only about 20,000 dollars to break, and less each year? | First measure it on a rented card. Then yes, if a stolen record is a loss that the product can bear, because it needs the opened device. 10 characters make it 1,000 times as hard, for two more to type. It cannot change for printed labels |
| 2 | May the `auris` command use `scrypt` 0.12.0? | Yes, after a trial outside the repository |
| 3 | Does another version of the record get another first byte in the first answer? | Yes. It changes nothing for version 1 |
| 4 | Does the app of version 1 take only the cost `10 08 01`? | Yes |
| 5 | Does the label get a [check character](#a-check-character)? | Yes, if people will often type the code. No, if nearly all scan it. It cannot be added later |
| 6 | Is the [label file](#a-label-that-is-lost-or-cannot-be-read) deleted after printing, or kept? | Deleted, once the printed label was scanned and has paired with its device. The price is that a lost label needs the cable |

## Questions for the outside review

- Is the rule that of RFC 9383, and are the choices that the RFC leaves open right: salt, order of the bytes, zero?
- Is it enough that the names are the same for all devices, and only the salt tells them apart?
- Is the cost right for 40 bits?
- Who knows the code can [pretend to be the device](#a-label-that-was-photographed), with a salt of his own. Is it enough to say so, or
  should the app be able to notice it?
