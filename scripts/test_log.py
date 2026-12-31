"""Finds crashes and restarts in what a test program printed. A program that panics restarts, and may
then pass as if nothing had happened. Used by serial_log.py, emulator.py and chip_test.py."""
import re

# These crash on purpose and check every crash themselves.
CRASH_ON_PURPOSE = (b"crash tests done", b"start tests done", b"panic tests done", b"second core tests done")


def crashes(seen, stop=None):
    """One line for each panic, and for each restart that the program did not announce, five at most."""
    if stop in CRASH_ON_PURPOSE:
        return []
    seen = seen.replace(b"\r", b"")
    crash = rb"^(?:panic(?: at | in thread |: )|exception: |another exception ).*"
    found = [line.decode("utf-8", "replace") for line in re.findall(crash, seen, re.MULTILINE)]
    # What came before the first banner is from the ROM, or from before the listening began.
    _, *starts = re.split(rb"^Auris bootloader .*", seen, flags=re.MULTILINE)
    for number, start in enumerate(starts[:-1], 1):
        if not re.search(rb"^     restarting$", start, re.MULTILINE):
            found.append(f"a restart that was not planned, after start {number}")
    return found[:5]
