# Lost connections

Two connections between the `bluetooth` example and an iPhone were lost. **The cause is not known.** This page says what is left as a cause, and how a person with an iPhone can find out more in two or three runs.

## What is known

| Version | Connection | Lasted | Ended by |
|---|---|---|---|
| [227fd1c](../benchmarks/bluetooth-hour-iphone-227fd1c.txt), phase 2 | second | 3600 s | nobody, the test ended |
| [7647d94](../benchmarks/bluetooth-iphone-7647d94.txt) | second | 95 s | lost, reason 8 |
| [7a1b427](../benchmarks/bluetooth-iphone-7a1b427.txt) | first | 3048 s | lost, reason 8 |
| the same | second | 734 s | nobody, the test ended |

- Reason 8 means: the radio of the board heard nothing from the phone for too long. It does not say who is to blame.
- In phase 2, that time was 720 ms, with a meeting every 30 ms. For the two losses it was not printed.
- The strength of the signal was not measured in these runs. In [another run](../benchmarks/bluetooth-reference-iphone.txt) on the day of phase 2 it was -82 to -99 dBm, which is very weak.
- Nobody wrote down what the iPhone was doing at the two losses.
- These are too few runs to say that the newer versions are worse. If all versions were equal, both losses would still fall into the newer runs in about 28 of 100 cases. That is a rough sum.

## What is left as a cause

| Cause | How likely | Why |
|---|---|---|
| The signal was too weak or disturbed | High | It was very weak on another day, and a gap of 720 ms may be enough |
| The iPhone went silent: carried away, Bluetooth or flight mode switched, busy with something else | Medium | It looks the same to the board. Nothing in our code can rule it out |
| The board held up its own radio for hundreds of milliseconds | Low | Nobody had measured it. No code was found that does this |
| The radio of the board drifted away from the right frequency | Low | We calibrate only at the start. Phase 2 did the same and held for an hour |
| The phone changed the timing, and the board missed that | Low | The example did not show changes. The good hour had none |

## What was ruled out

As far as the source and the saved reports show:

- **Our rule that ends a phone after 4 seconds without taking a packet.** It always gives reason 0x22, and 7647d94 did not have it.
- **A normal end by the phone or by the program.** That gives 0x13 to 0x16.
- **A crash or a lasting hang.** The board could be used again after both losses, without a restart.
- **Sleep of the radio.** It is switched off in all these versions.
- **Writes to flash.** This example does none so late.
- **A change of the radio driver since phase 2.** None was found that matters for a running connection.

Very unlikely, but not ruled out: too little memory, a clock that is not exact enough, and a counter that starts again.

No fault of ours was found that is certainly the cause. So nothing was repaired. The example only measures more now.

## What the board prints

At the start of a connection, and again at each change of the timing:

```text
timing after 0 s: a meeting every 30.00 ms, latency 0, lost after 720 ms of silence
```

Every minute, one more line:

```text
  signal: -74 to -61 dBm in 60 s, now -66. Longest pause of the radio: 31 ms
```

At the end of each connection. This is an example with invented numbers:

```text
the connection was LOST after 95 s: Reason(8)
  last heard 1480 ms before. The timing changed 1 times, and was the last one for 93 s
  signal in each second, the newest last, in dBm: -84 -86 -85 -91 -93 -94 -96
  longest pause of the radio in each second, in ms: 31 31 30 31 32 31 31. In the whole connection: 34. After the last second: 31
```

| Line | What it means |
|---|---|
| `signal` | -50 is strong, below -90 is weak. `?` means that the controller did not know. It belongs to the last packet that arrived, so it does not fall during the silence itself |
| `last heard` | When the phone last took a number or sent something. The board sends one number each second to a phone that has subscribed. So up to one second more than the time in `timing` is normal at a loss. Without a subscription, it says little |
| `timing` | How often the two meet, and after how much silence the connection is lost |
| `longest pause of the radio` | The longest time without an interrupt of the radio. **Compare it with run 1.** We do not know yet what is normal while nothing arrives |

| What you see right before the loss | What it points to |
|---|---|
| The signal is weak or falls | The distance, or something between the two |
| The signal is strong, and the pauses are as in run 1 | The phone went silent, or a sudden disturbance. These lines cannot separate the two |
| A pause of hundreds of milliseconds that run 1 does not show | The board held up its own radio |
| A new `timing` one or two seconds before, with a strong signal | The change of the timing |
| The signal gets weaker for many minutes, though nothing moves | The frequency of the board, perhaps because it gets warm |

## The plan

You need the board, an iPhone with nRF Connect, a clock and a note. Write down the time of everything that you do with the phone.

Start each run like this. Without a last word in the command, it does not stop after an hour:

```bash
scripts/run.sh bluetooth 11000 | tee run.log
```

Then connect, read the value, allow the pairing and subscribe, as in [Connect an iPhone](../apps/docs/content/docs/connect/first-connection.md). Check that `numbers sent` grows.

In runs 2 and 3, plug the iPhone in, and set Auto-Lock to Never. Leave nRF Connect open in front. Do not touch, move or cover the phone or the board. No calls, no headphones, no other Bluetooth. If the connection is lost, write down the time, connect and subscribe again, and go on.

### Run 1: losses on purpose, 20 minutes

Put the phone 0.5 to 1 m from the board, with nothing in between. Do one thing after the other, and write down the time and the reason that the board prints. After each end, connect and subscribe again.

1. Leave the phone alone for 3 minutes.
2. Lock the screen for 3 minutes.
3. Open another app for 3 minutes.
4. Walk away with the phone until the board prints an end. Then come back.
5. Switch Bluetooth off in the Settings app, not in the Control Center.
6. Switch flight mode on. Check that this also switches Bluetooth off.

This shows which of these things give reason 8, and how the lines look when a silent phone is certainly the cause.

### Run 2: near and still, 3 hours

Same place, 0.5 to 1 m.

- **A loss:** the signal is not the likely cause any more, if it was strong. Look at the second table above, and go to run 4.
- **No loss:** go to run 3. If losses came as often as so far, 3 hours without one would happen by chance in about 1 of 200 cases. That is rough, because it comes from two losses.

### Run 3: the old place, up to 3 hours

Put the phone where it was when the connections were lost. Stop after the first loss.

- **A loss with a weak signal:** the signal is very likely the cause.
- **No loss:** nothing is shown. The person who had the phone at the old losses should say what they did with it then.

### Run 4: only after a loss with a strong signal

Record a loss with a Bluetooth sniffer near both. Only that can show whether the iPhone stopped sending or the board stopped hearing. To find out whether the newer version is worse, run 227fd1c and the newest version in turn, at the same place, several times each. The old one does not print the new lines.

## What the measurement costs

- The controller gets one short question each second, "Read RSSI". It does not go over the air. The test program of phase 0.5 asked the same question of the same controller.
- The pauses cost one look at the clock in each interrupt of the radio.
- The program for the board is about 7.6 KiB larger, and 832 bytes more of the memory are in use. `main` needs about 12,330 of its 24,576 bytes of stack, 350 more than before. That is calculated, not measured.
- The question about the signal is only in programs with the feature `bluetooth-signal`, because it makes the Bluetooth part 432 bytes larger in memory. The `bluetooth` example has it.
- Without it, a program sends no question. The `connect` example got 496 bytes larger, and 128 bytes more of its memory are in use.

**Tested** on a computer with simulated phones: signals of two phones, questions that are given up, changes of the timing, losses, and an hour with one question each second. The callbacks of the radio were tested in the emulator, which has no radio. **Not tested:** all of this on the ESP32 with a phone. How long the controller needs for the question is not known either.
