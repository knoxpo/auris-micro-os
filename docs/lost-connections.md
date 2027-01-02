# Lost connections

Two connections between the `bluetooth` example and an iPhone were lost. **The cause is not known.** This page says what is left as a cause, and how a person with an iPhone can find out more in a few runs.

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
- **Reported, not proven:** at about the time of the loss of 7a1b427, nRF Connect was in the background and a video was playing on the iPhone.
- **Reported on 2 January 2027, not proven:** the tester says that the iPhone had been taken to another place, and that this ended the connection. That fits reason 8, and it is the first cause in the table below. The logs cannot confirm it, because the signal was not measured. It is also not known whether it is true for both losses.
- Not known: how far away the iPhone was, whether the video came over Wi-Fi or mobile data, and whether headphones were used. For the loss of 7647d94 and the good hour of phase 2, nothing about the iPhone is known.
- These are too few runs to say that the newer versions are worse. If all versions were equal, both losses would still fall into the newer runs in about 28 of 100 cases. That is a rough sum.

## What is left as a cause

| Cause | How likely | Why |
|---|---|---|
| The signal was too weak or disturbed | High | It was very weak on another day, and a gap of 720 ms may be enough |
| The iPhone went silent: carried away, Bluetooth or flight mode switched, busy with something else, such as Wi-Fi or sound for a video | Medium | It looks the same to the board. Nothing in our code can rule it out. A video was reported for one loss, but nobody has shown that it matters |
| The board held up its own radio, or the thread of its controller, for hundreds of milliseconds | Low | Nobody had measured it. No code was found that does this |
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
| `signal` | -50 is strong, below -90 is weak. `?` means that the controller did not know. It is probably the value of the last packet that arrived, so it would not fall during the silence itself. That was not checked on the ESP32. A lost packet has no value, so a weak connection can look better than it is |
| `last heard` | When the phone last took a number or sent something. The board sends one number each second to a phone that has subscribed. So up to one second more than the time in `timing` is normal at a loss. Without a subscription, it says little |
| `timing` | How often the two meet, and after how much silence the connection is lost. Only changes that the board has heard and made are printed. Changes of the radio channels are never printed |
| `longest pause of the radio` | The longest time without an interrupt of the radio. **Compare it with run 1.** We do not know yet what is normal while nothing arrives |

The pause only covers interrupts. It does not show a controller thread that is held up while the interrupts go on. It also does not show a radio that is served in time, but listens at the wrong moment, on the wrong channel or on a wrong frequency.

| What you see right before the loss | What it points to |
|---|---|
| The signal is weak or falls | The distance, or something between the two |
| The signal is strong, and the pauses are as in run 1 | The phone went silent, there was a sudden disturbance, or the board listened at the wrong time, on the wrong channel or frequency, or with a controller thread that was held up. These lines cannot separate them. Go to run 5 |
| A pause of hundreds of milliseconds that run 1 does not show | The board probably held up its own radio |
| A new `timing` one or two seconds before, with a strong signal | The change of the timing |
| No new `timing` | Nothing. If the board missed a change, it prints nothing. Only a sniffer can show that |
| The signal gets weaker for many minutes, though nothing moves | Perhaps the frequency of the board, because it gets warm |

## The plan

**First, the way a real app is used:** `scripts/iphone_test.sh hour`, three times, with [the test app](iphone-as-phone.md#the-steps) in the background and the iPhone on battery. It needs no notes, because each line has the time of day. The example `connect` prints the timing, the signal and the pauses too, but not when the phone was last heard. No full hour was run yet, only [a try of 5 minutes](../benchmarks/connect-iphone-try-939e76d1.txt), in which the connection held with a signal down to -104 dBm.

The same with an Android phone is `scripts/android_phone.sh hour`, three hours in a row. It tests the board and its radio for that long, but says nothing about iOS. It was not run yet either.

If the connection is lost in one of them, the five runs below help to find out why.

You need the board, an iPhone with nRF Connect, a clock and a note. Write down the time of everything that you do with the phone.

Start each run like this, with a new file for each run: `run-1.log`, `run-2.log` and so on. The same name again would delete the run before, and run 1 is needed to compare. Without a last word in the command, it does not stop after an hour:

```bash
scripts/run.sh bluetooth 11000 | tee run-1.log
```

The log has no clock times, only seconds since the start of the board. So write down the clock time at which the first line `after 60 s` appears. Then your notes can be matched with the log.

Then connect, read the value, allow the pairing and subscribe, as in [Connect an iPhone](../apps/docs/content/docs/connect/first-connection.md). Check that `numbers sent` grows.

In runs 2 to 4, plug the iPhone in, and set Auto-Lock to Never. Do not touch, move or cover the phone or the board. No calls, no headphones, no other Bluetooth. Write down whether Wi-Fi is on, and leave it like that in all runs. If the connection is lost, write down the time, connect and subscribe again, and go on.

### Run 1: losses on purpose, 20 minutes

Put the phone 0.5 to 1 m from the board, with nothing in between. Do one thing after the other, and write down the time and the reason that the board prints. After each end, connect and subscribe again.

1. Leave the phone alone for 3 minutes.
2. Lock the screen for 3 minutes.
3. Open another app for 3 minutes. Then play a video in it for 3 minutes.
4. Walk away with the phone until the board prints an end. Then come back.
5. Switch Bluetooth off in the Settings app, not in the Control Center.
6. Switch flight mode on. Check that this also switches Bluetooth off.
7. Force the iPhone to restart, next to the board: press volume up, press volume down, then hold the side button until the Apple logo appears.

This shows which of these things give reason 8. After steps 5 and 6, the phone may say goodbye first. Then the board prints `ended` and reason 0x13, there was no silence, and the step is no use for comparing. Step 7 probably gives no time for a goodbye. None of this was tried yet.

- **Reason 8 in step 5, 6 or 7:** that is how the lines look when the phone goes silent with a strong signal. Compare later losses with it.
- **Reason 8 only in step 4:** compare only the pauses with it, not the signal, which is weak there.
- **Reason 8 nowhere:** there is nothing to compare the pauses with. Then a long pause at a later loss proves nothing.

Also look whether the last values of `signal` stay the same when the phone goes silent. With 720 ms until the loss, there is at most one value in the silence, so this may stay open.

### Run 2: near and still, 3 hours

Same place, 0.5 to 1 m. Leave nRF Connect open in front.

- **A loss:** the signal is not the likely cause any more, if it was strong. Look at the second table above, and go to run 5.
- **No loss:** go to run 3. If losses came as often as so far, 3 hours without one would happen by chance in about 1 of 200 cases. That is rough, because it comes from two losses. It also only holds if the use of the phone does not matter, and at one of the losses the phone was probably used differently. So this run alone does not clear anything.

### Run 3: near and still, with a video, 3 hours

Everything as in run 2, with one change: nRF Connect is in the background, and a video plays in another app. Check now and then that it still plays, and that `numbers sent` grows.

- **A loss with a strong signal, and none in run 2:** the use of the phone may matter. One run each does not prove it. Repeat runs 2 and 3 in turn, then go to run 5.
- **No loss:** go to run 4.

### Run 4: the old place, with a video, up to 3 hours

Everything as in run 3, with one change: put the phone where it was when the connection of 7a1b427 was lost. Stop after the first loss.

- **A loss with a weak signal, and none in run 3:** the signal is very likely the cause.
- **A loss with a strong signal:** go to run 5.
- **No loss:** nothing is shown.

### Run 5: only after a loss with a strong signal

Record a loss with a Bluetooth sniffer near both. Only that can show whether the iPhone stopped sending or the board stopped hearing. To find out whether the newer version is worse, run 227fd1c and the newest version in turn, at the same place, several times each. The old one does not print the new lines.

## What the measurement costs

- The controller gets one short question each second, "Read RSSI". It does not go over the air. The test program of phase 0.5 asked the same question of the same controller.
- The pauses cost one look at the clock in each interrupt of the radio.
- The program for the board is about 7.6 KiB larger, and 832 bytes more of the memory are in use. `main` needs about 12,330 of its 24,576 bytes of stack, 350 more than before. That is calculated, not measured.
- The question about the signal is only in programs with the feature `bluetooth-signal`, because it makes the Bluetooth part 432 bytes larger in memory. The `bluetooth` example has it.
- Without it, a program sends no question. The `connect` example has it too, since its test of an hour.

**Tested** on a computer with simulated phones: signals of two phones, questions that are given up, changes of the timing, losses, and an hour with one question each second. The callbacks of the radio were tested in the emulator, which has no radio. **Not tested:** all of this on the ESP32 with a phone. How long the controller needs for the question is not known either.
