"""Tests what test_log.py finds, and where serial_port.py begins, with made-up output."""
import os, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import serial_port, test_log

STOP = b"storage tests done"
POWER = b"ets Jul 29 2019 12:21:46\r\n\r\nrst:0x1 (POWERON_RESET),boot:0x13 (SPI_FAST_FLASH_BOOT)\r\n"
SOFTWARE = POWER.replace(b"0x1 (POWERON", b"0x3 (SW")
START = b"\nAuris bootloader 0.0.0\nslot A, version 0.0.1, NothingSelected\n"
PLANNED = b"pass one\n     restarting\n"
END = b"pass two\nstorage tests done, all passed\n"


def check(name, found, wanted):
    if found != wanted:
        sys.exit(f"FAIL {name}: {found!r} instead of {wanted!r}")
    print(f"pass {name}")


def crashes(name, seen, wanted, stop=STOP):
    check(name, test_log.crashes(seen, stop), wanted)


crashes("one start", POWER + START + END, [])
crashes("a planned restart", POWER + START + PLANNED + SOFTWARE + START + END, [])
for text in ('panic in thread "storage": main.rs:199 once', "panic at main.rs:110: once", "panic: once",
             "exception: division by zero (cause 6), at 0x400d0000",
             "another exception during the report"):
    seen = START + b"\n" + text.encode() + b"\r\n" + SOFTWARE + START + END
    crashes(text, seen, [text, "a restart that was not planned, after start 1"])
crashes("a panic after a planned restart",
        START + PLANNED + START + b"\npanic: once\n" + START + PLANNED + START + END,
        ["panic: once", "a restart that was not planned, after start 2"])
crashes("a hang", START + b"pass one\n" + POWER + START + END,
        ["a restart that was not planned, after start 1"])
crashes("a panic at the end", START + END + b"\npanic: late\n", ["panic: late"])
crashes("a crash at each start", (START + b"\npanic: again\n") * 9, ["panic: again"] * 5)
crashes("words inside a line", START + b"pass a panic in thread two is stored\n" + END, [])
crashes("crash-test crashes on purpose", START + b"\npanic: once\n" + START, [], b"crash tests done")
crashes("second-core-test crashes on purpose", START + b"\npanic: once\n" + START, [], b"second core tests done")
crashes("start-test crashes on purpose", START + b"\npanic: once\n" + START, [], b"start tests done")
crashes("panic-test crashes on purpose", START + b"\npanic: once\n" + START, [], b"panic tests done")

# Old bytes may come before the reset. A crash right after it must not be cut off with them.
new = POWER + START + b"\npanic: early\n" + SOFTWARE + START
for name, seen, wanted in (
    ("old output before the reset", POWER + START + END + new, new),
    ("nothing before the reset", new, new),
    ("the reason of the last reset has not come yet", new + b"ets Jul", b"ets Jul"),
    ("no reset of the whole chip", b"old\n" + SOFTWARE + START, SOFTWARE + START),
    ("no banner of the ROM", START, START),
):
    check(name, serial_port.from_reset(seen), wanted)
print("test log tests passed")
