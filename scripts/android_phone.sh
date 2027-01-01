#!/bin/bash
# An Android phone on the USB cable plays the phone for examples/esp32/connect. The test app on it, tools/phone-app/android,
# has only the radio. Everything else, also the keys, is in `auris-phone` on this computer.
#   android_phone.sh install    builds the app and installs it. It may use Bluetooth, and nothing else
#   android_phone.sh pair       pairs, with a wrong code first, reads, writes and comes back. ERASES the phones on the board
#   android_phone.sh steady 200 the same, and then breaks the connection so many times
#   android_phone.sh codes      tries many wrong codes, and restarts the board in the wait after them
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
  bridge)
    phone
    "$adb" shell input keyevent KEYCODE_WAKEUP </dev/null
    "$adb" shell am start -W -n "$app/.Bridge" </dev/null >/dev/null
    port=$("$adb" forward tcp:0 localabstract:auris-phone-test </dev/null)
    # adb tells neither side that only one direction has ended, so this closes both a second after its input.
    /usr/bin/python3 -I -c '
import socket, sys, threading, time, os
port = int(sys.argv[1])
for _ in range(50):
    link = socket.create_connection(("127.0.0.1", port))
    # Without a listening app, adb takes the connection and closes it.
    data = link.recv(4096)
    if data: break
    time.sleep(0.2)
else: sys.exit("the app on the phone does not answer")
def send():
    while line := os.read(0, 4096): link.sendall(line)
    time.sleep(1)
    link.shutdown(socket.SHUT_RDWR)
threading.Thread(target=send, daemon=True).start()
while data:
    os.write(1, data)
    try: data = link.recv(4096)
    except OSError: break
' "$port" || code=$?
    "$adb" forward --remove "tcp:$port" </dev/null
    exit "${code:-0}"
    ;;
  pair | steady | codes)
    phone
    . scripts/env.sh
    cargo build --locked -p auris-phone --target-dir target/host
    which=()
    [ "$1" != codes ] || which=(--codes)
    [ "$1" != steady ] || which=(--breaks "${2:?how many breaks}")
    echo ">>> Keep the phone unlocked beside the board. If Android asks to pair with \"Lamp\", accept within 30 seconds."
    HOST=mac_phone.py exec scripts/run.sh connect 2400 "$PWD/target/host/debug/auris-phone" ${which[@]+"${which[@]}"} \
      "$PWD/scripts/android_phone.sh" bridge
    ;;
  *) fail "usage: android_phone.sh install|pair|steady <number>|codes|bridge" ;;
esac
