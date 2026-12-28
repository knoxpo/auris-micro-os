"""Tests of cut_points.py that need no device: which version may run after an end at each point, and which
releases it takes. `scripts/update_test.sh emulator points` and `emulator pull` test the rest."""
import os, random, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from cut_points import GOOD, NAMES, ON_TRIAL, PLAN, PULL, Releases, allowed, later, request

OLD, NEW, TRIAL = ("1", GOOD), ("2", GOOD), ("2", ON_TRIAL)
# Right before and right after the operation of each point.
RIGHT = {1: (OLD, OLD), 2: (OLD, OLD), 3: (OLD, OLD), 4: (OLD, OLD), 5: (OLD, OLD), 6: (OLD, TRIAL),
         7: (TRIAL, TRIAL), 8: (OLD, OLD), 9: (OLD, NEW), 10: (NEW, NEW), 11: (TRIAL, OLD)}
for point, (before, after) in RIGHT.items():
    assert allowed(point, "b", "1", "2") == {before}, point
    assert allowed(point, "a", "1", "2") == {after}, point
    for way in "dr":
        assert allowed(point, way, "1", "2") == {before, after}, point
    # A second start by a bad contact uses up a trial, and nothing else.
    bounced = {before, after} | ({OLD} if TRIAL in (before, after) else set())
    assert allowed(point, "r", "1", "2", True) == bounced, point

assert sorted(point for point, _ in PLAN) == list(NAMES) == list(range(1, 12))
assert set(PULL) < set(NAMES)
assert request(5, "d", 3, 40) == b"\ncut 05 d 003 040\n"
assert all(later(random.Random(i), 9) == 0 and later(random.Random(i), 1) < 3 for i in range(20))

releases = Releases(40)
assert (releases.now, releases.next(1), releases.next(10)) == ("0.0.1", "0.0.2", "0.0.41")
releases.took("0.0.41")
assert releases.next(10) == "0.0.42"
print("ok")
