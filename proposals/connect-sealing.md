# Sealed messages

Status: **built on 28 December 2026 in `crates/seal`, and used by `crates/protocol` for every message after the proof.** This is step 6 of the
[proposal for pairing](connect-pairing.md#steps). **No outside expert has reviewed it**, so nobody should rely on it.
The owner agreed to our own AES-CCM on the condition that the outside security review covers it. It was tested on a
computer, in the ESP32 emulator and, with a simulated phone and without the radio, [on the ESP32](../benchmarks/connect-test-esp32.txt). Not with a
real phone. How it is joined with the rest is
[step 7](connect-pairing.md#step-7-all-parts-together).

After the proof, the device and the app have two new keys for this connection. From then on they seal each message:
nobody between them can read it, change it, leave one out or send one again without being noticed. The keys come from the
proof, which gives 32 bytes for each direction. [The first 16 are the key here](connect-pairing.md#the-keys-for-sealing).

## A sealed message

| Counter | Text | Tag |
|---|---|---|
| 4 bytes, lowest first | The message, 1 to 488 bytes, encrypted | 16 bytes |

It is AES-128 in CCM, from NIST SP 800-38C and RFC 3610, with a nonce of 13 bytes and a tag of 16. The
[frames](connect-protocol.md#frames) stay as they are, with `C0` as the first byte instead of `80`. The length in
the first frame is that of the whole sealed message, so 20 more than the text and at most 508.

**The nonce**, which is not sent as a whole:

| Characteristic | Always 0 | Counter |
|---|---|---|
| `02` request, `03` reply, `04` telemetry | 8 bytes | 4 bytes, as in the message |

| Choice | Reason |
|---|---|
| The counter is in the message, though both sides know it | It costs 4 bytes, and a missing message is found before any calculation. It was planned that way |
| Lowest byte first | As all numbers of the protocol. Only CCM itself has its lengths the other way round |
| It starts at 1, and 0 is never used | In the memory, 0 then says that all are used up. A cleared counter cannot seal |
| After `FF FF FF FF`, the connection ends | A nonce must never come twice with one key. With one message each millisecond, that takes 49 days |
| The characteristic is in the nonce | Each one has its own counter, because Bluetooth keeps the order only inside one. So the three never share a nonce, and a message does not open in another one |
| The direction is not in the nonce | Each direction has its own key |
| 8 zeros | They are free. A later version can use them, with new keys |
| A tag of 16 bytes | The longest of CCM. Nobody guesses it |
| 20 bytes in all | The protocol keeps 24 free, so 4 stay free |

**Nothing else goes into the tag.** CCM can also protect bytes that it does not encrypt. We leave that empty, because
all of these are covered already:

- The characteristic and the counter are in the nonce, and the direction in the key. The length is part of CCM.
- `C0` needs no protection, because after the proof nothing else may be accepted.
- The frames only cut the message. If somebody cuts it in another way, the same message comes out, or none.
- The versions of Hello and Welcome belong into the calculation of the keys. That is for the step that makes them.

It would cost one more block for each message, about 5,000 instructions.

## Rules

The package has one type for a connection. It seals what this side sends with one key and opens what the other side
sends with the other. Both directions start together and end together.

1. **Only the next message opens.** A repeated, missing, swapped or old one, one from another characteristic, from the
   other direction or from another connection, a wrong length and any changed bit end the connection.
2. **After one fault, nothing opens again, and nothing is sealed.** Both keys are cleared and the buffer is zero. The
   caller hears only that the connection has to end, not why.
3. **The counters only go up.** The only way back to 1 is a start with keys, and that clears the keys that it was given.
   So the same variables cannot start twice. A copy of the keys still could: the program has to make new ones each time.
4. **Equal keys or a key of zeros are refused.**
5. **A mistake of the program does not end the connection:** an empty or too long message, or a characteristic
   where this side never sends. Nothing is used up.
6. **The keys are cleared** at the end and when the value is dropped, also those that AES makes from them. After each
   call, the registers and the stack of the same thread are cleared. **The stacks of other threads are not**, see
   [below](#what-it-does-not-do).

For whoever uses this. `crates/protocol` and `crates/connect` do all of it:

- `Proved` is the first sealed message, so it has the counter 1 in the reply.
- If sealing or opening says that the connection has ended, disconnect. The package has then ended both directions.
- Seal a message only when it will be sent, and send in the order of sealing. If old telemetry is dropped
  after sealing, the other side ends the connection.
- After the proof, refuse every frame with `80`.
- Do not move the value while it has keys. Rust leaves a copy in the old place.
- The device opens a message in its buffer. The program has to clear that buffer, if the text is secret.

## What it does not do

- **It hides neither** the length, the counter, the characteristic nor the time of a message.
- **The last messages can be missing.** If somebody breaks the connection, each side only knows what came before.
- **Anybody between the two can end the connection**, with one wrong byte. He can do that without sealing as well.
- Who gets a key of a connection can read all of its messages, also earlier ones.
- **A switch to another thread in the middle of a calculation can leave values of it in the stack of that thread.** The
  kernel saves the registers, but does not clear them. Calls in the other thread can then write them to its own stack,
  where the package cannot clear them. They stay there after the connection has ended, until that thread uses the place
  again. In the emulator, this happened in [66 of 200 connections](../benchmarks/seal-esp32.txt) with a thread made for it. The values
  come from the middle of AES. No whole word of a key or a text was found there, but nobody has tried to calculate a key
  from them. **The security review has to look at this.** To close it, the kernel could clear the registers at each switch,
  or interrupts could wait during each AES call. Both cost time, and neither is built.
- An interrupt also puts registers on the stack of the thread that seals. They are cleared together with it, but until
  then they are there. Somebody who can read the memory at that time gets the keys anyway.
- Current, radio waves and faults made on purpose were not looked at.

## Examples

All numbers are hex. They were made with Python and not with the package, and a test compares them with it.
**These keys are only for examples.** The two of a connection:

```hex from-app
A0 A1 A2 A3 A4 A5 A6 A7 A8 A9 AA AB AC AD AE AF
```

```hex from-device
D0 D1 D2 D3 D4 D5 D6 D7 D8 D9 DA DB DC DD DE DF
```

**A request**, the first of the connection. The [text](connect-protocol.md#examples-in-bytes), its nonce, and the sealed message:

```hex request-text
40 01 07 00 28 F4 01
```

```hex request-nonce
02 00 00 00 00 00 00 00 00 01 00 00 00
```

```hex request-sealed
01 00 00 00 C7 7F F0 AC 79 02 D1 01 1D 4E E7 A6
69 CF F1 B5 50 5D E3 17 7A 99 71
```

For comparison: the first block of CCM is `39`, the nonce and `00 07`. The block that hides the text is `01`, the nonce
and `00 01`. With an MTU of 23, the message needs two frames:

```hex request-frame-1
C0 1B 00 01 00 00 00 C7 7F F0 AC 79 02 D1 01 1D
4E E7 A6 69
```

```hex request-frame-2
01 CF F1 B5 50 5D E3 17 7A 99 71
```

**Its reply**, in one frame:

```hex reply-text
40 81 07 00
```

```hex reply-nonce
03 00 00 00 00 00 00 00 00 01 00 00 00
```

```hex reply-sealed
01 00 00 00 61 2C 82 6C 88 AE 58 31 F6 5E 72 D9
D5 87 0B B7 B1 B4 27 25
```

```hex reply-frame-1
C0 18 00 01 00 00 00 61 2C 82 6C 88 AE 58 31 F6
5E 72 D9 D5 87 0B B7 B1 B4 27 25
```

**Telemetry**, with a counter of its own:

```hex telemetry-text
42 81 00 00 02 01 60 EA 00 00 80 0E FB FF
```

```hex telemetry-nonce
04 00 00 00 00 00 00 00 00 01 00 00 00
```

```hex telemetry-sealed
01 00 00 00 50 9F FC 2B CD 13 90 71 C0 7F 9C 14
9B B0 AE 12 C0 6C 10 1D DF F9 F5 7C 31 C3 96 93
50 6C
```

```hex telemetry-frame-1
C0 22 00 01 00 00 00 50 9F FC 2B CD 13 90 71 C0
7F 9C 14 9B B0 AE 12 C0 6C 10 1D DF F9 F5 7C 31
C3 96 93 50 6C
```

**The next reply** has the counter 2:

```hex second-reply-text
40 81 08 00
```

```hex second-reply-nonce
03 00 00 00 00 00 00 00 00 02 00 00 00
```

```hex second-reply-sealed
02 00 00 00 3B 09 4A 15 29 4F B2 F4 35 5E A0 C6
07 F7 11 AD BF DF 38 E3
```

```hex second-reply-frame-1
C0 18 00 02 00 00 00 3B 09 4A 15 29 4F B2 F4 35
5E A0 C6 07 F7 11 AD BF DF 38 E3
```

## What it costs

From the build and the emulator, **not from an ESP32**. [All numbers](../benchmarks/seal-esp32.txt).

| | |
|---|---|
| Flash, in the Bluetooth example | 3,200 bytes |
| Memory for a connection, both directions | 744 bytes |
| Stack | 1,392 bytes to start, 1,144 for each message |
| Instructions to start | 17,239 |
| Instructions for a message of 100 bytes | 43,335 to seal, 43,699 to open |
| Instructions for the longest message, 488 bytes | 166,046 to seal, 166,843 to open |

`aes` clears its keys only with its feature `zeroize`. That brings no new package. It is 480 of the 3,200 bytes, about
1,000 instructions at the start and 900 at the end, and nothing for a message or for the stack. **It is also on for the
keys of Bluetooth in a program that has both**, because Cargo turns a feature on for the whole program. Without
sealing, no program changes: all 26 examples from before have the same bytes.

## What was tested

- **Published values:** 660 of NIST with these sizes of key, nonce and tag, 40 of which have to be refused. 24 of
  RFC 3610, whose tags have 8 and 10 bytes, so only the tests take those. The text of one example of SP 800-38C.
  And 271 random cases against a second version in Python.
- **Each rule above**, every changed bit of messages, and every other length.
- **The longest message on the ESP32 code.** `aes` uses other code there than on a computer. So the emulator compares three
  sealed messages with those from Python, one of them with 488 bytes. All other values are only compared on a computer.
- **The tests themselves.** On the computer, the code was broken on purpose in 57 ways, one at a time. 56 times a test failed, and once it did not
  build. In the emulator, clearing, the check of the tag, the end of both directions and a compared value were broken in
  9 ways. 8 times the program failed. Once nothing was noticed: without clearing the right tag after the check, the
  clearing of the stack still removes it.
- **What stays in the memory of the emulator:** after messages, a wrong tag, the end and a drop without an end, none of the round
  keys, texts, tags and hidden bytes were found. For messages, that was also so with interrupts at different times and
  another thread that uses all registers. That is a search for words of 4 bytes without a zero byte. It does not find a
  secret that was changed by a calculation.
- **Values that a calculation has changed:** two more tests look for these. One compares what 16 other keys and texts leave. There was
  no difference, but it runs **without interrupts and looks only at the stack of the same thread**. The other one knows 3,845
  values from the middle of AES for one message and searches all memory, with interrupts. It found none in the stack
  of the same thread, but some in that of the other one, as [above](#what-it-does-not-do). It reports that and does not fail.
- **Time:** 160 wrong tags took the same number of instructions, wherever the wrong byte was, and so did 64 keys and texts. An
  emulator does not show what the memory and the cache of the real chip do.

## What is missing

- The outside security review.
- A decision about the values that a switch can leave in the stack of another thread.
- The time and the stack of sealing alone on an ESP32. Sealed messages [ran there](../benchmarks/connect-test-esp32.txt), but nobody measured them apart
  from the rest.
- The app side in Dart, and a phone.
- What stays on the stack of a RISC-V processor. It builds for one, but nobody has measured how much has to be cleared.
