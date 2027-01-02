# An Android phone plays the phone

A small test app on an Android phone talks over Bluetooth with a real ESP32 that runs the example `connect`. It is a **test tool**, and no app for a product. The app has only the radio. The phone side of the protocol runs on the computer and talks with the app over the USB cable, and its keys are only in the memory of the computer. It is the same Rust code as in [the test with an iPhone](iphone-as-phone.md).

**No outside expert has reviewed the pairing or the sealing.** A run that passes shows that both sides understand each other. It does not show that somebody else cannot break in.

## Before you start

- A Mac. Nobody has tried it on Linux.
- From the Android SDK: `platform-tools`, `build-tools` and a platform, in the folder that `ANDROID_HOME` names. And a JDK of version 17 or newer, in `JAVA_HOME`.
- A phone with Android 12 or newer on the USB cable, with USB debugging turned on. The phone asks whether it may trust this computer. **Turn USB debugging off again after the tests,** because a trusted computer can control the phone.
- An ESP32 on the USB cable, for tests only. **Every test erases its program and its phones,** except `user` and `absent`, which keep both, and `hour`, which keeps the phones.
- No other device with Auris Connect that is switched on nearby.

## The steps

The app shows a notification while it runs, so that Android does not stop it in the background. Keep the phone unlocked and beside the board. Nobody has to touch it: the script presses "Pair" in the question of Android about `Lamp`, and nothing else.

```sh
scripts/android_phone.sh install
scripts/android_phone.sh pair
scripts/android_phone.sh codes
scripts/android_phone.sh breaks 200
```

`pair` ends with a second factory reset. The phone then comes with its old key, which has to be refused.

With an owner on the board, for example after `scripts/iphone_test.sh pair`, the Android phone can join as a user:

```sh
scripts/android_phone.sh user
```

It may use the light, but must not give the device a name or remove other phones. At the end it tries the right code 63 seconds after the button, which has to be refused. The owner stays.

This one joins as a user too. Then it **turns flight mode on and off, and restarts the phone**. Unlock the phone when it is back, within 5 minutes:

```sh
scripts/android_phone.sh absent
```

This one joins as a user too. Then it holds three connections of an hour, one after the other, with **the app in the background and the screen off**. That is how a real app is used. It writes the program again, and the phones on the board stay:

```sh
scripts/android_phone.sh hour | tee hours.log
```

Keep the phone unlocked until its screen turns off, after about a minute. Then do not touch it. The phone stays on the cable, because its app gets its orders over it. Until the end, the script makes Android **believe that it is on battery**, so Android saves power as it does then. If the script was killed, `adb shell dumpsys battery reset` ends that, and so does a restart of the phone. Each line has the time of day. A lost connection is a line with `LOST`, and the next hour starts anyway. `hour 300 1` is a short try of 5 minutes.

`user`, `hour` and `absent` begin as a phone that has lost all its keys. If the board still knows it from an earlier run, it refuses with `NotAllowed`. Then `scripts/iphone_test.sh others` removes it.

For both phones at once there is [`scripts/iphone_test.sh both`](iphone-as-phone.md#the-steps).

[The page about the iPhone](iphone-as-phone.md#what-each-test-shows) says what each test shows. Here `breaks` also pairs first, and restarts the board after every eighth break.

On 1 January 2027 all of them passed with one phone. [The numbers](../benchmarks/connect-android-4fd6dc92.txt), and [those of `user`](../benchmarks/connect-two-phones-27d552e8.txt). [`absent` passed](../benchmarks/connect-phones-away-e6b593c2.txt) on 2 January. **`hour` has not run with a real phone yet.**

## What an app for Android has to do

The test found these. They hold for each app, and not only for this one:

- **Connect to a known device without a search.** Android allows an app 5 searches in 30 seconds. After that it finds nothing, and does not say why.
- **Try again after status 133.** It came at 59 of about 200 connections, and never more than three times in a row.
- **Remove old Bluetooth keys.** After a factory reset of the device, Android offers its old keys and waits for half a minute. Android has no public way for an app to remove them, so a real app has to send the person to the Bluetooth settings. This test uses a way that is not public.

## If it fails

| The line has | What it can mean |
|---|---|
| `the app came back to the front` | In `hour`, somebody opened the test app. Start the test again |
| `asks whether this computer may use USB debugging` | Unlock the phone, and answer its question |
| `no device with Auris Connect is near` | The board is not there, or the app has searched too often. Wait for half a minute |
| `wrong code 1: the device refused with Some(Blocked)` | The board still refuses because of a run that stopped before its end. Neither a restart nor a factory reset changes that. Wait for the time in the line, or erase the settings of the test board |
