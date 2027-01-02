#!/bin/bash
# An iPhone plays the phone for examples/esp32/connect, with the test app of tools/phone-app.
#   iphone_test.sh install      builds the app, signs it with the Apple account in Xcode, and installs it
#   iphone_test.sh pair         everything from a factory reset on, as mac_phone_test.sh does. ERASES the program, the
#                               settings and the phones on the board
#   iphone_test.sh codes        ten wrong codes in a row, and the wait after them. REMOVES the phones on the board
#   iphone_test.sh late         the right code more than 60 seconds after the button. Nobody has to do anything
#   iphone_test.sh reset        a factory reset, and then the key from before. REMOVES the phones on the board. First remove
#                               "Lamp" in the Bluetooth settings
#   iphone_test.sh light        the phone comes back with its stored key, and uses the light and its lease
#   iphone_test.sh others       the owner removes all other phones from the board, and still is the owner
#   iphone_test.sh breaks [200] breaks the connection so many times, and compares the state after each
#   iphone_test.sh steady [200] the same without a reset of the board, to see whether its memory shrinks
#   iphone_test.sh away [5]     the same, but each time the person carries the iPhone out of reach and back
#   iphone_test.sh flight [1]   the same with flight mode. The iPhone has to be ON A CABLE, or the Mac loses it too
#   iphone_test.sh both [600]   an Android phone on a cable joins as a user, and both are connected for so many seconds and
#                               take turns with the light, with both apps in the background. First writes the program again, and REMOVES all phones on the
#                               board except the iPhone, which has to be the owner
#   iphone_test.sh hour [3600]  one connection for so many seconds, with the app in the background and the iPhone NOT on a
#                               cable. Writes the program again. The phones on the board stay
# docs/iphone-as-phone.md has the steps for the person. PORT chooses the board if there are several.
# TEAM is the ID of the Apple team. It is kept in target/ios/team, so it is needed only once.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
# So nobody has to change which tools the Mac uses.
if ! xcodebuild -version >/dev/null 2>&1; then
  export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
fi
fail() { echo "FAIL $*" >&2; exit 1; }
xcodebuild -version >/dev/null 2>&1 || fail "this needs Xcode"
work=$PWD/target/ios
mkdir -p "$work"

# The one iPhone that this Mac reaches, by cable or Wi-Fi. Its ID is never printed.
iphone() {
  local list=$work/devices.json
  xcrun devicectl list devices --json-output "$list" >/dev/null
  /usr/bin/python3 -I -c '
import json, sys
found = [d for d in json.load(open(sys.argv[1]))["result"]["devices"]
         if d["hardwareProperties"].get("reality") == "physical" and d["connectionProperties"].get("transportType")]
if len(found) != 1: sys.exit(f"FAIL {len(found)} iPhones can be reached, and it has to be one")
if sys.argv[2] == "flight" and found[0]["connectionProperties"]["transportType"] != "wired": sys.exit("FAIL flight mode ends the Wi-Fi too, so put the iPhone on a cable")
if sys.argv[2] == "hour" and found[0]["connectionProperties"]["transportType"] == "wired": sys.exit("FAIL this is about an iPhone on battery, so take it off the cable")
if found[0]["deviceProperties"].get("developerModeStatus") != "enabled": sys.exit("FAIL turn on Developer Mode on the iPhone")
print(found[0]["hardwareProperties"]["udid"])' "$list" "$1"
}
phone=$(iphone "${1:-}")

case ${1:-} in
  install)
    [ -z "${TEAM:-}" ] || echo "$TEAM" >"$work/team"
    [ -s "$work/team" ] || fail "set TEAM to the ID of your Apple team"
    cargo build --locked --release -p auris-phone-app --target aarch64-apple-ios --target-dir "$work"
    xcodebuild -quiet -project tools/phone-app/ios/AurisPhone.xcodeproj -scheme AurisPhone -configuration Release \
      -destination "id=$phone" -derivedDataPath "$work/xcode" -allowProvisioningUpdates \
      DEVELOPMENT_TEAM="$(cat "$work/team")" build
    xcrun devicectl --quiet device install app --device "$phone" \
      "$work/xcode/Build/Products/Release-iphoneos/AurisPhone.app"
    echo "the app is on the iPhone"
    ;;
  pair) HOST=mac_phone.py exec scripts/run.sh connect 600 /usr/bin/python3 -I scripts/iphone_app.py "$phone" 1 0 ;;
  codes) HOST=mac_phone.py exec scripts/listen.sh 300 /usr/bin/python3 -I scripts/iphone_app.py "$phone" 6 0 ;;
  late) HOST=mac_phone.py exec scripts/listen.sh 300 /usr/bin/python3 -I scripts/iphone_app.py "$phone" 7 0 ;;
  reset) HOST=mac_phone.py exec scripts/listen.sh 300 /usr/bin/python3 -I scripts/iphone_app.py "$phone" 8 0 ;;
  light) HOST=mac_phone.py exec scripts/listen.sh 300 /usr/bin/python3 -I scripts/iphone_app.py "$phone" 2 0 ;;
  others) HOST=mac_phone.py exec scripts/listen.sh 300 /usr/bin/python3 -I scripts/iphone_app.py "$phone" 10 0 ;;
  both)
    # Takes the board once for both steps, so that nobody writes another program between them.
    [ -n "${AURIS_BOARD_TAKEN:-}" ] || exec scripts/board.sh "$PWD/scripts/iphone_test.sh" "$@"
    seconds=${2:-600}
    cargo build --locked -p auris-phone --target-dir target/host
    HOST=mac_phone.py scripts/run.sh connect 300 /usr/bin/python3 -I scripts/iphone_app.py "$phone" 10 0
    HOST=mac_phone.py exec scripts/listen.sh $((seconds + 600)) /usr/bin/python3 -I scripts/two_phones.py \
      "$PWD/scripts/android_phone.sh" hide -- \
      "$PWD/target/host/debug/auris-phone" --android --together "$seconds" "$PWD/scripts/android_phone.sh" bridge -- \
      xcrun devicectl --quiet device process launch --device "$phone" com.apple.Preferences -- \
      /usr/bin/python3 -I scripts/iphone_app.py "$phone" 11 "$seconds"
    ;;
  hour)
    seconds=${2:-3600}
    # With the time of day, to find what has happened around a loss.
    HOST=mac_phone.py scripts/run.sh connect $((seconds + 1800)) /usr/bin/python3 -I scripts/iphone_alone.py "$phone" "$seconds" |
      /usr/bin/python3 -I -u -c '
import sys, time
for line in sys.stdin: print(time.strftime("%H:%M:%S"), line, end="")'
    ;;
  breaks | steady | away | flight)
    case $1 in
      breaks) test=3 times=${2:-200} ;;
      steady) test=5 times=${2:-200} ;;
      away) test=4 times=${2:-5} ;;
      flight) test=9 times=${2:-1} ;;
    esac
    # Each one takes some seconds.
    HOST=mac_phone.py exec scripts/listen.sh $((300 + times * (test == 4 || test == 9 ? 300 : 30))) \
      /usr/bin/python3 -I scripts/iphone_app.py "$phone" "$test" "$times"
    ;;
  *) fail "usage: iphone_test.sh install|pair|codes|late|reset|light|others|both|hour|breaks|steady|away|flight [times]" ;;
esac
