"""Tests of power_cuts.py that need no device: which port is the board, and which version may run after a
cut. `scripts/update_test.sh emulator cuts` tests the rest, with a stand-in for the person."""
import os, sys, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from power_cuts import CHECK, GOOD, ON_TRIAL, PLAN, STAGES, after_restart, fits, missing, new_port, stage_of, within

assert new_port({"a"}, {"a"}, "b") is None
assert new_port({"a"}, {"a", "b"}, "b") == "b"
assert new_port({"a"}, {"a", "c"}, "b") == "c"
assert new_port({"a"}, {"a", "c", "d"}, "b") is None
assert new_port({"a"}, {"a", "b", "c"}, "b") == "b"


def good(stage, ran, version, state):
    return fits(stage, ran, "1", "2", version, state)


assert good("transfer", 0, "1", GOOD) and not good("transfer", 0, "2", ON_TRIAL)
assert not good("transfer", 0, "2", GOOD) and not good("transfer", 0, None, None)
for stage in CHECK, "wait for the restart":
    assert good(stage, 0, "1", GOOD) and good(stage, 0, "2", ON_TRIAL) and not good(stage, 0, "2", GOOD)
# Its only start was over.
assert good("trial", 2, "1", GOOD) and not good("trial", 2, "2", ON_TRIAL)
assert good("trial", 0, "2", ON_TRIAL) and not good("trial", 2, "2", GOOD)
assert good("confirmation", 5.2, "1", GOOD) and good("confirmation", 5.2, "2", GOOD)
# Confirmed, so the old one must not come back.
assert good("time after the confirmation", 9, "2", GOOD) and not good("time after the confirmation", 9, "1", GOOD)


class Line:
    """The messages part, finish and done after 1, 2 and 3 seconds, a restart after 4.5, and then five lines
    a second."""
    messages = [(1, 3), (2, 4), (3, 131)]
    lines = [(4.5, b"restarting with the new version")] + [(6 + i / 5, b"the program runs") for i in range(60)]

    def line(self, text, since, _):
        return next((t for t, l in self.lines if t >= since and text in l), None)


for gone, stage in (0.5, "before the transfer"), (1.5, "transfer"), (2.1, CHECK), (3.1, "wait for the restart"), \
        (5, "trial"), (9, "trial"), (11, "confirmation"), (12, "confirmation"), (15, "time after the confirmation"):
    assert stage_of(Line(), 0, gone)[0] == stage, (gone, stage_of(Line(), 0, gone))
assert after_restart(0) == ("trial", 0)

assert {stage for stage, _ in PLAN} == set(STAGES)
assert missing(["transfer"], 1) == [] and missing(["transfer"] * 2, 2) == ["confirmation"]
assert missing(["transfer", "trial", "confirmation"], 6) == [CHECK, "wait for the restart"]
# One that hangs is ended.
start = time.monotonic()
assert within(["true"], 5) and not within(["false"], 5) and not within(["sleep", "30"], 0.2)
assert time.monotonic() - start < 10
print("ok")
