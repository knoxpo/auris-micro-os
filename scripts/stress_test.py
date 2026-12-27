"""Tests how stress.py judges a run, with made-up output in place of a board."""
import io, os, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import stress

SECONDS = 100
START = b"stress start, build=abc seconds=100 seed=7 fault=0\r\n"


def line(kind, number, up, build="abc"):
    text = f"{kind} build={build} seed=7 line={number} up={up} epoch={number}"
    return f"{text} sum={stress.checksum(text):08x}\r\n".encode()


def good():
    """What a board prints, as (seconds, bytes)."""
    said = [(0, b"Auris bootloader\r\nstress ready, build=abc\r\n"), (0.1, START)]
    said += [(n * 10, line("status", n, n * 10_000)) for n in range(1, 11)]
    return said + [(100.5, line("result pass", 11, 100_400))]


def judge(said):
    run = stress.Run("abc", SECONDS, 7)
    for when, data in said:
        # In two pieces, as a serial port delivers it.
        run.feed(data[:5], when)
        run.feed(data[5:], when)
    return run.verdict()[0], run


def check(name, said, wanted):
    result, run = judge(said)
    if result != wanted:
        sys.exit(f"FAIL {name}: {result} instead of {wanted}, {run.verdict()[1]}")
    print(f"pass {name}: {result}")
    return run


def without(*places):
    return [said for place, said in enumerate(good()) if place not in places]


def instead(place, data):
    said = good()
    said[place] = (said[place][0], data)
    return said


run = check("a clean run", good(), "pass")
assert (run.lost, run.damaged) == (0, 0)
run = check("a lost line", without(4), "pass")
assert run.lost == 1
run = check("a damaged line", instead(5, line("status", 4, 40_000).replace(b"up=4", b"up=5")), "pass")
assert (run.lost, run.damaged) == (1, 1)
run = check("a long gap", without(4, 5, 6, 7, 8), "pass")
assert run.lost == 5
check("a gap at the end hides the clocks", without(6, 7, 8, 9, 10, 11), "inconclusive")
check("a damaged end", instead(12, good()[12][1].replace(b"up=100", b"up=900")), "inconclusive")
check("no end", without(12), "inconclusive")
check("an early end", instead(12, line("result pass", 11, 99_000)), "inconclusive")
check("no start", without(1), "inconclusive")
check("another build", instead(6, line("status", 5, 50_000, "abd")), "inconclusive")
check("another start", instead(1, START.replace(b"seed=7", b"seed=8")), "inconclusive")
check("a restart", instead(6, b"\r\nAuris bootloader 0.0.0\r\n"), "inconclusive")
check("a silent restart", good()[:8] + [(75, line("status", 1, 10_000))] + good()[8:], "inconclusive")
check("a crystal at its limit", [(when * 1.0001, data) for when, data in good()], "pass")
check("a wrong clock", [(when * 1.03, data) for when, data in good()], "inconclusive")
check("a panic", instead(6, b"\r\npanic at work.rs:1: stress: Late\r\n"), "fail")
check("a failure", instead(12, line("result FAIL", 11, 100_400)), "fail")
check("a failure before a pass", instead(6, line("result FAIL", 5, 50_000)), "fail")


# The part that talks to the board, with a stand-in for the port. First the board starts something
# else, as if the command came too early. Then its adapter goes away for a moment.
class Port:
    def __init__(self):
        self.opened = 0
        wrong = START.replace(b"seconds=100", b"seconds=60")
        self.says = [b"stress ready, build=abc\r\n", wrong, b"stress ready, build=abc\r\n", START,
                     line("status", 1, 10_000), OSError(), line("result pass", 2, 100_400)]

    def open_port(self, _):
        self.opened += 1
        if self.opened == 3:
            raise OSError(6, "Device not configured")
        return os.open(os.devnull, os.O_RDWR)

    def start(self, fd, reset):
        assert reset == (self.opened <= 2)

    def read(self, fd, _):
        said = self.says.pop(0)
        if isinstance(said, OSError):
            raise said
        return said


stress.time.sleep = lambda _: None
port, log = Port(), io.BytesIO()
run = stress.listen(port, "", log, "abc", SECONDS, 7)
assert run.started and run.ended and port.opened == 4 and not port.says
assert b"[wrong start]" in log.getvalue() and b"[port opened again]" in log.getvalue()
print("pass a wrong start and a lost port")
