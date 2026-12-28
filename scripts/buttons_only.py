#!/usr/bin/env python3
"""Checks the report of a program that uses only buttons: it holds no radio, ADC, update or battery
code, and no package or Auris source file that is not in the list below.
Usage: buttons_only.py <report.json>
"""
import json
import sys

# New code that every program gets has to be added here on purpose. `record.rs` and `lib.rs` of
# auris-boot are how a program confirms itself after a trial. They receive and install nothing.
KNOWN = {
    "auris": ["wiring.rs"],
    "auris-boot": ["lib.rs", "record.rs", "region.rs"],
    "auris-chip-esp32": [
        "clock.rs", "console.rs", "cpu.rs", "flash.rs", "interrupt.rs", "lib.rs", "pin.rs",
        "reset.rs", "timer.rs", "watchdog.rs",
    ],
    "auris-crash": ["lib.rs"],
    "auris-gpio-button": ["lib.rs"],
    "auris-kernel": ["port.rs", "sched.rs", "thread.rs", "window.rs"],
    "auris-kernel-esp32": ["crash.rs", "flash.rs", "lib.rs"],
    "auris-runtime-esp32": ["fault.rs", "interrupt.rs", "lib.rs"],
    "auris-start-esp32": ["lib.rs"],
}

report = json.load(open(sys.argv[1]))
problems = []
for code in report["optional_code"]:
    if code["compiled"]:
        problems.append(f"{code['name']} code: {', '.join(code['found'])}")
if [code["name"] for code in report["optional_code"]] != ["radio", "ADC", "update", "battery"]:
    problems.append("the report does not look for radio, ADC, update and battery code")
for package in report["packages"]:
    name = package["name"]
    if not package["in_image"] or name in ("core", "compiler-builtins", "device"):
        continue
    if name not in KNOWN:
        problems.append(f"unknown package {name}")
        continue
    problems += [f"unknown file {name}/{f}" for f in package["files"] if f not in KNOWN[name]]
if problems:
    sys.exit("not a buttons-only program:\n  " + "\n  ".join(problems))
print("buttons only: no radio, ADC, update or battery code, and nothing unknown")
