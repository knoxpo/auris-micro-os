#!/bin/bash
# Starts an app of macOS and connects its input and output with those of this script. Called by mac_phone_test.sh.
# `open` starts it, so that macOS asks for Bluetooth in the name of the app and with its text. If a program in a terminal
# started it directly, macOS would ask for the terminal instead.
# Usage: mac_bridge.sh <app>
set -uo pipefail
[ $# -eq 1 ] || { echo "usage: mac_bridge.sh <app>" >&2; exit 2; }
folder=$(mktemp -d)
into= out= app=
# What is still open here when the app has ended would wait for ever.
end() {
  kill $into $out $app 2>/dev/null
  rm -rf "$folder"
}
trap end EXIT
trap 'exit 1' INT TERM HUP
mkfifo "$folder/in" "$folder/out"
cat <&0 >"$folder/in" 2>/dev/null & into=$!
cat "$folder/out" & out=$!
# It cannot wait for an app that has ended already, and says so. That is no failure here.
open -W -n -g "$1" --args "$folder/in" "$folder/out" 2>"$folder/why" & app=$!
wait "$app"
# If the app has never opened its output, the second cat still waits for that. This ends it.
: <>"$folder/out"
wait "$out"
grep -v "Unable to block" "$folder/why" >&2
exit 0
