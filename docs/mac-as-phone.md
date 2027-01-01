# A Mac plays the phone

There is no app for a product with Auris Connect yet. So a program on a Mac plays the phone, and talks over Bluetooth with a real ESP32 that runs the example `connect`. It is a **test tool**. It is no app, and no part of a product.

**A run over Bluetooth passed on 31 December 2026**, with all seven parts, on an ESP32 of revision 3.1. It was one Mac and one board. An earlier try had ended with "Encryption is insufficient". What the test does without Bluetooth is [below](#what-was-tested-without-bluetooth).

**No outside expert has reviewed the pairing or the sealing.** A run that passes shows that both sides understand each other. It does not show that somebody else cannot break in.

## Before you start

- A Mac with Bluetooth, and with `swiftc` from the command line tools of Apple. The Mac has to be unlocked, and you have to sit at it.
- An ESP32 on the USB cable, about a metre from the Mac. **Its program, its settings and its phones are erased.**
- No other device with Auris Connect that is switched on nearby. The Mac takes the first one that it finds.
- If you have run this before: open System Settings, Bluetooth. If `Lamp` is in the list, remove it there. The test removes all phones from the board, but only you can remove the board from the Mac.

The label code of the example is printed in its source, so everyone can know it. Use a board that is only for tests.

## The steps

1. Start this in a terminal:

   ```sh
   scripts/mac_phone_test.sh board
   ```

   If other programs use the same board, set `AURIS_AGENT` to your name before it. The script waits for its turn.
2. The first time, macOS asks whether **Auris Phone Bridge** may use Bluetooth. **You decide.** Without a yes, the test ends. By then, the script has already replaced the program on the board. The phones and the settings on the board are removed only after a yes, in part 1. You can take it back later in System Settings, Privacy & Security, Bluetooth.
3. macOS may show a window about pairing with `Lamp`. Accept it within 30 seconds, or the board ends the connection. The test then tries again, three times in all.
4. You do not have to press anything on the board. The USB cable has a line that pulls the same pin as the button BOOT. If that does not work, a line that starts with `>>> PLEASE` asks you to press or hold BOOT. It says how many seconds you have for a press. In part 4 that is less than 45, because the board ends a connection without a proof after 60.
5. Wait for the last line. Once the board has started, it is one of these:

   ```text
   phone test done over the radio, all passed
   phone test done, FAILED
   ```

   Before `FAILED`, a line that starts with `FAIL` has the reason. The last line counts: if the board crashes at the very end, `FAILED` comes after `all passed`. If neither line comes, the test has not begun, for example because the board could not be written. The lines before say why.
6. Remove `Lamp` in the Bluetooth settings of the Mac, if it is there.

Please keep the whole output, also after a failure. You can copy it from the terminal, or start the script with `2>&1 | tee target/phone-test.txt` behind it. The lines that start with `device |` are from the board. It has no secret of yours, but look through it before you publish it.

## What each part shows

| Part | What happens | What it shows if it passes |
|---|---|---|
| 1. A device that knows nobody | BOOT is held for 10 seconds, and the board restarts | Only that the board has restarted. The example restarts also after a reset that did not work, and often cannot print the result before. Parts 4 and 5 show whether the old owner and the name are gone |
| 2. The first connection, before any proof | The Mac finds the board, encrypts, reads the versions, and is refused twice | Advertising, encryption and frames work over the radio. Bluetooth pairing alone gives no access |
| 3. A wrong label code | The code is wrong in its last letter. The app sees that, and goes on all the same | A wrong code gives nothing |
| 4. The right label code | The board and the Mac prove the code to each other. The Mac becomes the owner | No older owner was left. The long calculation, the storing in flash and the radio work side by side. The first sealed message can be opened |
| 5. Read and write | The Mac reads who the device is, and that it has no name. It gives it a name and reads it back. A command for the light is refused, because the Mac has no lease | Sealed messages work in both directions |
| 6. The phone comes back | A new connection, without BOOT and without the label code | Bluetooth uses the stored keys, the key of the phone is proven, and the name is still there |
| 7. The owner's app has lost its key | The Mac tries the label code again | The board answers `OwnersPlace`. Such an owner needs a factory reset, as decided |

**The first run on a board says little about the factory reset**, because no phone and no name was stored before. The run after it does: the Mac was the owner then, and the board had a name.

If the board starts again at any other time than after the reset, the test fails, also without a message about a crash.

The wrong code comes before the right one for a reason: the board does not take a label code from a phone that it knows as its owner.

**What it does not show:** two phones at once, [Android](android-as-phone.md), somebody who changes messages on the way, and how far the radio reaches. [The test with an iPhone](iphone-as-phone.md) also has a restart of the board while it knows the phone, state and leases.

## If it fails

| The line has | What it can mean |
|---|---|
| `macOS does not allow this program to use Bluetooth` | Somebody has refused it. Only the owner of the Mac can change that |
| `no device with Auris Connect is near` | The board is too far away, or it does not advertise. Its own lines say more |
| `the device did not let this Mac in`, or an error of Bluetooth | The window of macOS was not answered in time, or the Mac still knows an older `Lamp`. Remove it in the Bluetooth settings and start again |
| `the device has not noticed that the phone is gone` | macOS may keep a connection open that this program has ended. Close the Bluetooth settings, and start again |
| `a restart that was not planned` | The board has started again by itself. The text after `rst:` says why. `RTCWDT_BROWN_OUT_RESET` means that the voltage was too low: try another cable or USB port |
| `factory reset: Err` | The board could not erase its phones or settings |
| `nobody has pressed BOOT in time` | The cable did not press it, and the person was too late. Start again |
| `the device does not know this phone` after `not so` | The reset did not remove the Bluetooth keys. That would be a fault of ours |
| `the device refused with Some(OwnersPlace)` in part 3 | An older owner is still stored, so the reset did not remove it. This is what it looks like if the Mac has forgotten `Lamp` and the board has not forgotten the Mac. That would be a fault of ours |
| `this phone is the owner` after `not so`, in part 4 | Another phone is still the owner. The reset did not remove it. That would be a fault of ours |
| `the device still has a name after the reset` | The reset did not remove the name. That would be a fault of ours |
| `a message is not what the device has to say here` | The two sides do not agree. That would be a fault of ours |

## How it is built

```text
auris-phone  <- lines of text ->  bridge  <- Bluetooth ->  ESP32
     |                                                       |
     +--- mac_phone.py  <-------- USB cable ----------------+
```

- `tools/phone` is the phone side in Rust: proofs, sealing and messages. The tests with a simulated radio use the same code. No program for a device can have it: it does not build for a chip, and `scripts/check.sh` fails if another package uses it for more than tests.
- `tools/phone/bridge` is the bridge in Swift. It passes frames on, and knows nothing of what is in them. macOS lets a program use Bluetooth only if it is an app with a text about it, so the script builds one.
- [`tools/phone/src/lines.rs`](../tools/phone/src/lines.rs) describes the lines between the two. A line that is not exactly right ends the test.
- `scripts/mac_phone.py` shows what the board prints, and presses BOOT. The program on the board is the normal example, without a change for this test.

The keys of the phone are only in memory. They are gone after each run, and never printed.

## What was tested without Bluetooth

`scripts/mac_phone_test.sh stand-in` runs all seven parts with a **stand-in** for the bridge and the board. `scripts/check.sh` does that too. The stand-in has the real Bluetooth host on both sides, and simulates the radio, the flash and the time. Its device knows an owner and has a name at the start, which the reset has to remove.

- Each of its 49 lines comes cut, one character shorter, changed, twice, or without an end. The phone noticed 238 of these 245. The other seven change nothing that it could notice: six are lengths that are also possible, and one is the answer to the wrong code.
- A factory reset that removes nothing, and one that leaves the name. The test fails for both.
- The lines in pieces of any size and with wrong text, in Rust and in Swift.
- An app of macOS that has the same code for the lines and no Bluetooth, started as the bridge will be.
- `mac_phone.py` with a simulated board that takes the button from the cable, does not take it, says that the reset failed, crashes, or restarts without a message at six different times. Also a press that comes too late, and connections that end before or after the one that counts.

**On a real ESP32**, without a phone: the example `connect` started, and the USB cable pressed BOOT and held it for the factory reset. That was before the example had state and leases. With them it has not run on a board yet.

**Not tested:**

- The bridge with Bluetooth, past the start of a connection.
- Everything between the Mac and the board over the radio. So nothing in the table above was seen on a real ESP32, except the button.
- The windows of macOS, what macOS does if it still knows an older `Lamp`, and whether it ends a connection at once when the bridge asks for that.
