"""Tests of power_cuts.py that need no device: which port is the board, and which version may run after a
cut. `scripts/update_test.sh emulator cuts` tests the rest, with a stand-in for the person."""
import os, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from power_cuts import GOOD, ON_TRIAL, fits, new_port

assert new_port({"a"}, {"a"}, "b") is None
assert new_port({"a"}, {"a", "b"}, "b") == "b"
assert new_port({"a"}, {"a", "c"}, "b") == "c"
assert new_port({"a"}, {"a", "c", "d"}, "b") is None
assert new_port({"a"}, {"a", "b", "c"}, "b") == "b"


def good(stage, ran, version, state):
    return fits(stage, ran, "1", "2", version, state)


assert good("transfer", 0, "1", GOOD) and not good("transfer", 0, "2", ON_TRIAL)
assert not good("transfer", 0, "2", GOOD) and not good("transfer", 0, None, None)
assert good("end of transfer", 0, "1", GOOD) and good("end of transfer", 0, "2", ON_TRIAL)
assert not good("end of transfer", 0, "2", GOOD)
# Its only start was over.
assert good("restart", 2, "1", GOOD) and not good("restart", 2, "2", ON_TRIAL)
assert good("restart", 0, "2", ON_TRIAL) and not good("restart", 2, "2", GOOD)
# Confirmed, so the old one must not come back.
assert good("restart", 9, "2", GOOD) and not good("restart", 9, "1", GOOD)
print("ok")
