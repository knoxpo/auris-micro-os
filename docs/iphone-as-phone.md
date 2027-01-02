# An iPhone plays the phone

A small test app on an iPhone talks over Bluetooth with a real ESP32 that runs the example `connect`. It is a **test tool**, and no app for a product. It has the same phone side in Rust as [the test with a Mac](mac-as-phone.md), so that page explains the seven parts of the pairing test and most failures.

**No outside expert has reviewed the pairing or the sealing.** A run that passes shows that both sides understand each other. It does not show that somebody else cannot break in.

## Before you start

- A Mac with Xcode, signed in with an Apple account. A free one is enough, but iOS stops the app after 7 days. Then install it again.
- An iPhone with Developer Mode turned on, which trusts this Mac. The first time it has to be on a cable. Later, the same Wi-Fi is enough. Only one iPhone may be within reach of the Mac.
- An ESP32 on the USB cable, for tests only. **`pair` erases its program, its settings and its phones.** The label code of the example is printed in its source, so everyone can know it.
- No other device with Auris Connect that is switched on nearby.
- If the iPhone knows an older `Lamp`, remove it in the Bluetooth settings of the iPhone.

## The steps

1. Install the app. `TEAM` is the ID of your Apple team. It is needed only the first time, and stays in `target/ios/team`, which is not part of the repository.

   ```sh
   TEAM=<your team> scripts/iphone_test.sh install
   ```

2. Trust your own certificate, the first time: on the iPhone, Settings, General, VPN & Device Management. Without that, iOS refuses to start the app.
3. Start the pairing test. Keep the iPhone unlocked and beside the board. Allow Bluetooth for `Auris Test`, and accept the pairing with `Lamp` within 30 seconds.

   ```sh
   scripts/iphone_test.sh pair
   ```

4. Then the others, in any order. They need the key that `pair` has stored on the iPhone.

   ```sh
   scripts/iphone_test.sh light
   scripts/iphone_test.sh breaks 200
   scripts/iphone_test.sh steady 200
   scripts/iphone_test.sh away 5
   scripts/iphone_test.sh others
   scripts/iphone_test.sh flight
   ```

   `flight` needs the iPhone on a cable, because flight mode also ends the Wi-Fi to the Mac. To see a restart of the iPhone, restart and unlock it, and run `light`.

5. Two phones at once, if you have [an Android phone](android-as-phone.md) with its test app too. Put it on a cable, and keep both phones unlocked beside the board. The iPhone has to be the owner. This writes the program again and **removes all other phones from the board**. Then the Android phone joins as a user, and both are connected for 10 minutes. The script opens the settings on the iPhone and the home screen on the Android phone, because **this tests both apps in the background**. Do not open the apps again before the end. The screens may turn off.

   ```sh
   scripts/iphone_test.sh both
   ```

6. One connection for an hour, with the app in the background and **the iPhone on battery**. That is how a real app is used. Take the iPhone off every cable, and keep it in the same Wi-Fi as the Mac. Unlock it, lay it near the board, and start this. It writes the program again, and the phones on the board stay.

   ```sh
   scripts/iphone_test.sh hour | tee hour-1.log
   ```

   After a few seconds the script opens the settings on the iPhone, and a line that starts with `>>>` tells you to lock it. Do not open the test app before the end. After the hour, the script gets the log of the app over the Wi-Fi. If that takes more than two minutes, unlock the iPhone. Each line has the time of day. `hour 300` is a short try of 5 minutes.

7. The test of wrong codes, if you want it. **It removes all phones of the board.** First remove `Lamp` in the Bluetooth settings of the iPhone. When a line that starts with `>>> PLEASE` asks for it, remove `Lamp` once more and open the app again, within 25 seconds. Accept the pairing both times. At the end, the iPhone is the owner again.

   ```sh
   scripts/iphone_test.sh codes
   scripts/iphone_test.sh late
   ```

   `late` needs nobody, and no phone is removed.

Each ends with `phone test done over the radio, all passed` or `phone test done, FAILED`. A line that starts with `FAIL` has the reason. If other programs use the same board, set `AURIS_AGENT` to your name.

## What each test shows

| Test | What happens |
|---|---|
| `pair` | The [seven parts](mac-as-phone.md#what-each-part-shows) of the test with a Mac, from a factory reset on. The iPhone keeps its key in the key store of iOS |
| `codes` | Three wrong codes for each press of the button, ten in a row. Then the board refuses the right code too, for a minute. The board starts again in the middle of that, and the whole minute has to begin anew. After it, the right code works |
| `late` | The right code 63 seconds after the button. The board has to refuse it, although it knows the phone |
| `reset` | After a factory reset, the key from before. The board has to refuse it. With the label code, the iPhone is the owner again. Remove "Lamp" in the Bluetooth settings first |
| `light` | The app starts new and comes back with its stored key. The light needs a lease. It goes off when the lease ends by itself, and when the phone leaves |
| `breaks` | The connection breaks again and again: by the phone, by the board, and by a restart of the board. In six of eight, something is being sent or changed. After each, the phone comes back, a request before its proof is refused, and the state is compared |
| `others` | The iPhone as the owner removes all other phones from the board, and is still the owner |
| `flight` | The same as `away`, but you turn flight mode on, and then off. iOS can keep Bluetooth on in flight mode. Then turn it off too, in the settings |
| `both` | An iPhone and an Android phone are connected at the same time and take turns with the light, with both apps in the background. It has to be off before each turn. In every tenth turn, a phone leaves with its light on and comes back. Each line says which phone it is from. [It passed](../benchmarks/connect-two-at-once-c60d909a.txt) on 2 January 2027 |
| `hour` | One connection, in which the phone asks the board something once in a second. The Mac does not stay connected to the app: the board says whether the connection holds, and the app keeps a log of its own. Both have to agree. The board prints [the signal and the pauses of its radio](lost-connections.md#what-the-board-prints), to explain a loss. **No full hour has run with a real iPhone yet.** In [a try of 5 minutes](../benchmarks/connect-iphone-try-939e76d1.txt) the connection held, but the app did not write its result. That is repaired, and was not run again with success |
| `steady` | The same without a reset of the board. So a small loss of memory at each break would add up, and show |
| `away` | The same, but each time you carry the iPhone away until the connection is lost. A line that starts with `>>> PLEASE` says when to go and when to come back. The iPhone shows it too |

After each connection the board prints how much memory the radio uses.

**What they do not show:** [Android](android-as-phone.md), an app that says nothing for minutes, an app that the system or the person has closed, and somebody who changes messages on the way.

**Deleting the app does not take its access away.** iOS keeps the key of a deleted app, and after installing it again the iPhone was still the owner. That was seen [on 1 January 2027](../benchmarks/connect-two-phones-27d552e8.txt).

## If it fails

- **No connection in three tries after a factory reset:** "Lamp" is probably still in the Bluetooth settings. Remove it there.

| The line has | What it can mean |
|---|---|
| `not been explicitly trusted by the user` | Step 2 is missing |
| `iPhones can be reached, and it has to be one` | The iPhone is locked, or neither on a cable nor in the same Wi-Fi |
| `Some(Failed)` in part 3 | The settings of the board are damaged, for example by a test of the flash. **Then the board refuses every new owner, also after a factory reset.** On a test board, erasing the settings helps. What a product does then is [open](../proposals/connect-pairing.md#limits-on-tries) |
| `app was not in the background until the end` | In `both`, somebody opened a test app again, or the script could not hide it. Start the test again |
| `so take it off the cable` | `hour` is about an iPhone on battery. The script sees only a cable to this Mac, not a charger |
| `the app does not say that it has held` | In `hour`, the board was connected for the whole time, but the log of the app has no good end. Look at the lines above it. If its last line is old, iOS has probably let the app sleep |
| `it took too long until the phone was back` | In `codes`, the minute was over before the iPhone had connected again. Start it again |
| `no stored key` | `pair` has not passed on this iPhone yet |

The others are in [the page about the Mac](mac-as-phone.md#if-it-fails).
