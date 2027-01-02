#!/bin/bash
# This Mac plays the phone for examples/esp32/connect: it pairs, becomes the owner, reads and writes, and comes back.
#   mac_phone_test.sh stand-in   without Bluetooth and without a board. A program takes the place of both, and also damages
#                                what it says. check.sh runs this
#   mac_phone_test.sh board      over the radio, with the ESP32. A PERSON HAS TO BE AT THE MAC. The first time, macOS asks
#                                whether the bridge may use Bluetooth. ERASES the program and the phones on the board
# docs/mac-as-phone.md has the steps for the person. Its last line is "phone test done over the radio, all passed",
# or "phone test done, FAILED".
# PORT chooses the board if there are several.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
where=${1:-}
case $where in
  stand-in | board) ;;
  *) echo "usage: mac_phone_test.sh stand-in|board" >&2; exit 2 ;;
esac
work=$PWD/target/mac-phone
source=$PWD/tools/phone/bridge
phone=$PWD/target/host/debug/auris-phone
stand_in=$PWD/target/host/debug/examples/phone_stand_in
mkdir -p "$work"
fail() { echo "FAIL $*"; exit 1; }

# Usage: app <name of the app> <Swift files>. Without a change, the old one stays: for macOS, each new build is another
# program, and it asks again.
app() {
  local app="$work/$1.app" sum name=$1
  shift
  sum=$(cat "$@" "$source/Info.plist" | shasum -a 256; swiftc --version 2>/dev/null)
  if [ -d "$app" ] && [ "$(cat "$app.sum" 2>/dev/null)" = "$sum" ]; then return; fi
  rm -rf "$app" "$app.sum"
  mkdir -p "$app/Contents/MacOS"
  swiftc -O -warnings-as-errors -parse-as-library "$@" -o "$app/Contents/MacOS/bridge"
  cp "$source/Info.plist" "$app/Contents/Info.plist"
  if [ "$name" != bridge ]; then
    # Another program, which has nothing to do with Bluetooth.
    plutil -replace CFBundleIdentifier -string dev.auris.test.lines-check "$app/Contents/Info.plist"
    plutil -remove NSBluetoothAlwaysUsageDescription "$app/Contents/Info.plist"
  fi
  # A signature of this Mac only. It names nobody.
  codesign --force --sign - "$app" 2>/dev/null
  codesign --verify --strict "$app"
  echo "$sum" >"$app.sum"
}

is_mac() { [ "$(uname)" = Darwin ] && command -v swiftc >/dev/null; }

if [ "$where" = board ]; then
  is_mac || fail "this needs a Mac with swiftc"
  cargo build --locked -p auris-phone --target-dir target/host
  app bridge "$source/Lines.swift" "$source/Bridge.swift" "$source/Main.swift"
  cat <<'END'

>>> PLEASE STAY AT THIS MAC for the next minutes. Keep the board within about a metre.
>>> 1. If macOS asks whether "Auris Phone Bridge" may use Bluetooth, that is for the owner of the Mac to decide.
>>>    Nothing works without it. If you refuse, the test ends. The program on the board has been
>>>    replaced by then. Its phones and settings are only removed after a yes.
>>> 2. If macOS shows a window about connecting or pairing with "Lamp", accept it within 30 seconds.
>>> 3. If a line here asks for the button BOOT, press it on the board. Normally the USB cable does that.
>>> The label code is known to everyone. This board is only for tests, and nothing here is reviewed.

END
  # Ten minutes for all, because the person may need time.
  HOST=mac_phone.py exec scripts/run.sh connect 600 "$phone" "$PWD/scripts/mac_bridge.sh" "$work/bridge.app"
fi

cargo build --locked -p auris-phone --target-dir target/host
cargo build --locked -p auris-os --example phone_stand_in --features connect --target-dir target/host
"$phone" --stand-in "$stand_in"
# The light, its lease and the state, and 200 broken connections.
"$phone" --breaks 200 --stand-in "$stand_in" | tail -3
"$phone" --codes --stand-in "$stand_in" | tail -3
# Two long connections, and the first one cut in the middle.
out=$("$phone" --stay 3 2 --stand-in "$stand_in") || { echo "$out"; fail "the long connections did not hold"; }
[ "$(grep -c '^ok   it has lasted 3 seconds' <<<"$out")" -eq 2 ] || { echo "$out"; fail "two long connections were not counted"; }
out=$("$phone" --stay 3 2 --stand-in "$stand_in" 66 cut) && fail "nobody noticed that the connection was cut"
grep -q 'The connection had lasted' <<<"$out" || { echo "$out"; fail "the cut was not in the long connection"; }
# The app has to go to the background and stay there.
behind='app: it is in the background' front='app: it is in front'
log() { printf '%s\n' "$@" | /usr/bin/python3 -I scripts/background_log.py >/dev/null; }
log "$front" "$behind" || fail "an app in the background was refused"
! log "$front" && ! log "$behind" "$front" || fail "nobody noticed that the app was in front"
# Two phones at the same time, which take turns with the light.
"$phone" --together 25 --stand-in "$stand_in" | tail -5

# A factory reset that leaves something behind has to show.
# Usage: left_behind <mode of the stand-in> <text in the reason>
left_behind() {
  local out code=0
  out=$("$phone" --stand-in "$stand_in" "$1" 2>&1) || code=$?
  [ "$code" -eq 1 ] && tail -2 <<<"$out" | head -1 | grep -F "FAIL " | grep -qF "$2" &&
    [ "$(tail -1 <<<"$out")" = "phone test done, FAILED" ] ||
    { echo "$out"; fail "nobody noticed the reset that $1"; }
  echo "ok   a factory reset that $1 is noticed"
}
left_behind keeps-all OwnersPlace
left_behind keeps-name "the device still has a name after the reset"

# Each line of the stand-in once in each kind of damage. The phone has to notice every one of them.
lines=0 noticed=0 harmless=0
while :; do
  for damage in cut short changed twice endless; do
    code=0
    out=$("$phone" --stand-in "$stand_in" "$lines" "$damage" 2>&1) || code=$?
    if [ "$code" -eq 0 ]; then
      # After the last line there is nothing to damage any more.
      [ "$damage" = cut ] && break 2
      harmless=$((harmless + 1))
      continue
    fi
    [ "$code" -eq 1 ] && tail -1 <<<"$out" | grep -qxF "phone test done, FAILED" ||
      { echo "$out"; fail "a wrong end after the damage \"$damage\" in line $lines"; }
    noticed=$((noticed + 1))
  done
  lines=$((lines + 1))
done
[ "$lines" -gt 30 ] || fail "only $lines lines"
# Four lines say how long a frame may be. With a digit less, or another one at the end, that is still a right number.
# And for the phone, a damaged answer to a wrong code is the same as a wrong code, and one to an unknown key too.
[ "$harmless" -eq 10 ] || fail "nobody noticed $harmless damages, and only 10 are harmless"
echo "ok   damage was noticed $noticed times, in $lines lines of the bridge"

if ! is_mac; then
  echo "SKIPPED: the bridge is only for a Mac with swiftc"
  exit
fi
# Only built. Its first start makes macOS ask the owner of the Mac, so no test may start it.
app bridge "$source/Lines.swift" "$source/Bridge.swift" "$source/Main.swift"
echo "ok   the bridge builds. It was NOT started"
# The part of the bridge without Bluetooth is a program of its own.
app lines-check "$source/Lines.swift" "$source/LinesCheck.swift"
/usr/bin/python3 -I scripts/mac_phone_test.py "$phone" "$stand_in" \
  "$work/lines-check.app/Contents/MacOS/bridge" scripts/mac_bridge.sh "$work/lines-check.app"
