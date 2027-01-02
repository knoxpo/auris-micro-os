#!/bin/bash
# An Android phone on the USB cable plays the phone for examples/esp32/connect. The test app on it, tools/phone-app/android,
# has only the radio. Everything else, also the keys, is in `auris-phone` on this computer.
#   android_phone.sh install    builds the app and installs it. It may use Bluetooth, and nothing else
#   android_phone.sh pair       pairs, with a wrong code first, reads, writes and comes back. ERASES the phones on the board
#   android_phone.sh breaks 200 the same, and then breaks the connection so many times
#   android_phone.sh codes      tries many wrong codes, and restarts the board in the wait after them
#   android_phone.sh user       joins as a user. The board needs an owner already, for example from iphone_test.sh pair.
#                               Its program and its phones stay
#   android_phone.sh hour [3600] [3]  joins as a user too, and then holds so many connections of so many seconds, one after
#                               the other, with the app in the background and the screen off. Writes the program again,
#                               and the phones on the board stay. The phone is on the cable, but TELLS ITS APPS THAT IT
#                               IS ON BATTERY until the end
#   android_phone.sh absent     joins as a user too, and comes back after flight mode and after a restart of the phone.
#                               TURNS FLIGHT MODE ON AND OFF, AND RESTARTS THE PHONE. Its owner has to unlock it then
#   android_phone.sh restart    restarts the phone, and waits until it is unlocked. `auris-phone` starts this
#   android_phone.sh hide       shows the home screen, so that the app is in the background
#   android_phone.sh behind     the same, says that the phone is on battery, and turns the screen off. For `hour`
#   android_phone.sh bridge     connects its input and output with the app. `auris-phone` starts this
# ANDROID_HOME has platform-tools, build-tools and platforms. JAVA_HOME has a JDK of version 17 or newer.
set -euo pipefail
cd "$(dirname "$0")/.."
fail() { echo "FAIL $*" >&2; exit 1; }
export ANDROID_HOME=${ANDROID_HOME:-$HOME/Library/Android/auris-test}
[ -n "${JAVA_HOME:-}" ] || [ ! -d "$ANDROID_HOME/jdk/Contents/Home" ] || export JAVA_HOME=$ANDROID_HOME/jdk/Contents/Home
adb=$ANDROID_HOME/platform-tools/adb
app=dev.auris.test.phone
[ -x "$adb" ] || fail "there is no adb in ANDROID_HOME"

# The one phone on the cable. Its serial number is never printed.
phone() {
  local list
  list=$("$adb" devices | sed 1d | grep . || true)
  [ "$(grep -c . <<<"$list")" -eq 1 ] || fail "one Android phone has to be on the cable"
  case $(cut -f2 <<<"$list") in
    device) ;;
    unauthorized) fail "the phone asks whether this computer may use USB debugging. Its owner has to allow it" ;;
    *) fail "the phone does not answer. Unlock it, and plug it in again" ;;
  esac
}

case ${1:-} in
  install)
    work=$PWD/target/android
    tools=$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -1)
    platform=$(ls -d "$ANDROID_HOME"/platforms/* | sort -V | tail -1)/android.jar
    source=$PWD/tools/phone-app/android
    rm -rf "$work/build"
    mkdir -p "$work/build"
    "$JAVA_HOME/bin/javac" -Xlint:all -Werror --release 17 -cp "$platform" -d "$work/build/classes" "$source/Bridge.java"
    "$tools/d8" --min-api 31 --lib "$platform" --output "$work/build" "$work"/build/classes/dev/auris/test/phone/*.class
    "$tools/aapt2" link -I "$platform" --manifest "$source/AndroidManifest.xml" -o "$work/build/app.apk"
    (cd "$work/build" && zip -q app.apk classes.dex)
    "$tools/zipalign" 4 "$work/build/app.apk" "$work/build/aligned.apk"
    # A key of this computer only, as Android Studio makes one for tests. It names nobody and protects nothing.
    [ -f "$work/test.keystore" ] || "$JAVA_HOME/bin/keytool" -genkeypair -keystore "$work/test.keystore" -storepass android \
      -alias test -keyalg RSA -validity 10000 -dname "CN=Auris test" 2>/dev/null
    "$tools/apksigner" sign --ks "$work/test.keystore" --ks-pass pass:android --out "$work/auris-test.apk" "$work/build/aligned.apk"
    phone
    "$adb" install --no-incremental -r -g "$work/auris-test.apk"
    ;;
  restart)
    phone
    "$adb" reboot
    echo ">>> PLEASE UNLOCK THE ANDROID PHONE when it has started again, within 5 minutes"
    for _ in $(seq 60); do [ "$("$adb" get-state 2>/dev/null)" = device ] || break; sleep 0.5; done
    [ "$("$adb" get-state 2>/dev/null)" != device ] || fail "the phone does not restart"
    for _ in $(seq 150); do
      # Until somebody has unlocked it, no app has its settings.
      if [[ $("$adb" shell am get-started-user-state 0 2>/dev/null) == *RUNNING_UNLOCKED* ]] &&
        "$adb" shell dumpsys window 2>/dev/null | grep -q 'mDreamingLockscreen=false' &&
        [ "$("$adb" shell settings get global bluetooth_on 2>/dev/null)" = 1 ]; then
        echo "the phone is unlocked again"
        exit
      fi
      sleep 2
    done
    fail "nobody has unlocked the phone"
    ;;
  hide)
    phone
    "$adb" shell input keyevent KEYCODE_HOME </dev/null
    ;;
  behind)
    phone
    "$adb" shell dumpsys battery unplug </dev/null
    "$adb" shell input keyevent KEYCODE_HOME </dev/null
    sleep 2
    "$adb" shell input keyevent KEYCODE_SLEEP </dev/null
    sleep 2
    "$adb" shell dumpsys power </dev/null | grep -q 'mWakefulness=\(Asleep\|Dozing\)' || fail "the screen does not turn off"
    echo "     the app is behind, the screen is off, and Android believes that it is on battery"
    ;;
  bridge)
    phone
    was=$("$adb" shell settings get global airplane_mode_on </dev/null)
    "$adb" shell input keyevent KEYCODE_WAKEUP </dev/null
    "$adb" shell am start -W -n "$app/.Bridge" </dev/null >/dev/null
    port=$("$adb" forward tcp:0 localabstract:auris-phone-test </dev/null)
    # adb tells neither side that only one direction has ended, so this closes both a second after its input.
    /usr/bin/python3 -I -c '
import os, re, socket, subprocess, sys, threading, time
port, adb = int(sys.argv[1]), sys.argv[2]
def accept():
    # Presses "Pair" in the window of Android about "Lamp", and nothing else on this phone.
    for _ in range(12):
        window = subprocess.run([adb, "exec-out", "uiautomator dump /dev/tty"], stdin=subprocess.DEVNULL, capture_output=True).stdout.decode(errors="replace")
        nodes = re.findall(r"<node [^>]*>", window)
        asks = any("com.android.settings:id/message" in node and "Lamp" in node for node in nodes)
        for node in nodes:
            place = re.search(r"bounds=.\[(\d+),(\d+)\]\[(\d+),(\d+)\]", node)
            if asks and place and "android:id/button1" in node and "com.android.settings" in node:
                left, top, right, bottom = map(int, place.groups())
                subprocess.run([adb, "shell", "input", "tap", str((left + right) // 2), str((top + bottom) // 2)], stdin=subprocess.DEVNULL)
                return
        time.sleep(0.5)
for _ in range(50):
    link = socket.create_connection(("127.0.0.1", port))
    # Without a listening app, adb takes the connection and closes it.
    data = link.recv(4096)
    if data: break
    time.sleep(0.2)
else: sys.exit("the app on the phone does not answer")
def send():
    rest = b""
    while data := os.read(0, 4096):
        *lines, rest = (rest + data).split(b"\n")
        for line in lines:
            # The app may not change this, but adb may.
            if mode := {b"flight on": "enable", b"flight off": "disable"}.get(line):
                subprocess.run([adb, "shell", "cmd", "connectivity", "airplane-mode", mode], stdin=subprocess.DEVNULL, capture_output=True)
            else: link.sendall(line + b"\n")
    link.sendall(rest)
    time.sleep(1)
    link.shutdown(socket.SHUT_RDWR)
threading.Thread(target=send, daemon=True).start()
while data:
    os.write(1, data)
    if b"note if the system shows" in data: threading.Thread(target=accept, daemon=True).start()
    try: data = link.recv(4096)
    except OSError: break
' "$port" "$adb" || code=$?
    "$adb" forward --remove "tcp:$port" </dev/null
    # Also after a failure, the phone does not stay in flight mode.
    [ "$was" != 0 ] || "$adb" shell cmd connectivity airplane-mode disable </dev/null >/dev/null
    exit "${code:-0}"
    ;;
  hour)
    phone
    . scripts/env.sh
    seconds=${2:-3600} times=${3:-3}
    cargo build --locked -p auris-phone --target-dir target/host
    echo ">>> Keep the phone unlocked beside the board until its screen turns off. Then do not touch it."
    # Also after a failure, the phone says the truth about its battery again.
    trap '"$adb" shell dumpsys battery reset </dev/null' EXIT
    HOST=mac_phone.py caffeinate -i scripts/run.sh connect $((times * (seconds + 120) + 600)) \
      "$PWD/target/host/debug/auris-phone" --android --stay "$seconds" "$times" "$PWD/scripts/android_phone.sh" bridge |
      /usr/bin/python3 -I scripts/background_log.py
    ;;
  pair | breaks | codes | user | absent)
    phone
    . scripts/env.sh
    cargo build --locked -p auris-phone --target-dir target/host
    which=(--android)
    [ "$1" != codes ] || which+=(--codes)
    [ "$1" != breaks ] || which+=(--breaks "${2:?how many breaks}")
    echo ">>> Keep the phone unlocked beside the board. This accepts the question of Android about pairing with \"Lamp\"."
    play=(scripts/run.sh connect 2400)
    [ "$1" != user ] || { which+=(--user); play=(scripts/listen.sh 300); }
    [ "$1" != absent ] || { which+=(--absent); play=(scripts/listen.sh 900); }
    HOST=mac_phone.py exec "${play[@]}" "$PWD/target/host/debug/auris-phone" "${which[@]}" \
      "$PWD/scripts/android_phone.sh" bridge
    ;;
  *) fail "usage: android_phone.sh install|pair|breaks <number>|codes|user|hour [seconds] [times]|absent|restart|hide|behind|bridge" ;;
esac
