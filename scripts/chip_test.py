"""The other end of the serial line for examples/esp32/chip-test. Sends it input, and measures its
clock against this computer's. Start it with: HOST=chip_test.py scripts/run.sh chip-test 120
Arguments: port, 1 to reset first, seconds for each measurement."""
import os, re, select, sys, termios, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import serial_port, test_log

port, reset, seconds = sys.argv[1], sys.argv[2] == "1", float(sys.argv[3])
MHZ = 240
# The crystals of both sides may be wrong by this much together, and a little more.
ALLOWED_PPM = 100

fd = serial_port.open_port(port)
seen = b""
heard = b""


def show(data):
    sys.stdout.write(data.decode("utf-8", "replace").replace("\r", ""))
    sys.stdout.flush()


def wait_for(text, limit, quiet=False):
    """Returns the match, and forgets everything up to it."""
    global seen, heard
    end = time.time() + limit
    while not (match := re.search(text, seen)):
        if time.time() > end:
            sys.exit(f"\nFAIL no {text} from the board within {limit} s")
        data = serial_port.read(fd, 0.1)
        seen += data
        heard += data
        if not quiet:
            show(data)
    seen = seen[match.end():]
    return match


def send(data):
    while data:
        select.select([], [fd], [])
        try:
            data = data[os.write(fd, data):]
        except BlockingIOError:
            pass


def test_bytes(count):
    x, out = 1, bytearray()
    for _ in range(count):
        x ^= x << 13 & 0xFFFFFFFF
        x ^= x >> 17
        x ^= x << 5 & 0xFFFFFFFF
        out.append(x & 0xFF)
    return bytes(out)


def step(command, data, limit):
    send(command)
    wait_for(rb"ready\r?\n", 3)
    send(data)
    wait_for(rb"(pass|FAIL) [^\n]*\n", limit)


def ask():
    """Asks for the counters once. The board read them after `sent` and before `answered`."""
    sent = time.monotonic_ns()
    send(b"c")
    first = b""
    while not first:
        if time.monotonic_ns() - sent > 2e9:
            sys.exit("\nFAIL no answer from the board")
        first = serial_port.read(fd, 0.5)
    answered = time.monotonic_ns()
    global seen
    seen = first
    match = wait_for(rb"clock (\d+) (\d+)\.", 2, quiet=True)
    wait_for(rb"\n", 2, quiet=True)
    return sent, answered, int(match[1]), int(match[2])


def fastest():
    return min((ask() for _ in range(50)), key=lambda a: a[1] - a[0])


def measure(seconds, wanted):
    """Compares the cycle counter with this computer's clock. The error is the time in which the
    board may have read its counter, so it is a limit and not an estimate."""
    a = fastest()
    time.sleep(max(0, seconds - (time.monotonic_ns() - a[1]) / 1e9))
    b = fastest()
    shortest, longest = b[0] - a[1], b[1] - a[0]
    lowest, highest = [(b[2] - a[2]) * 1e9 / t for t in (longest, shortest)]
    middle, error = (lowest + highest) / 2, (highest - lowest) / 2
    timer = (b[3] - a[3]) * 1e3 / ((shortest + longest) / 2)
    ppm = (middle / (wanted * 1e6) - 1) * 1e6
    print(f"{shortest / 1e9:.3f} s: {middle / 1e6:.6f} MHz +- {error / 1e6:.6f} "
          f"({ppm:+.1f} ppm +- {error / wanted:.1f}), timer {(timer - 1) * 1e6:+.1f} ppm, "
          f"round trips {(a[1] - a[0]) / 1e6:.3f} and {(b[1] - b[0]) / 1e6:.3f} ms", flush=True)
    lowest, highest = [(f / wanted - 1e6) for f in (lowest, highest)]
    if -ALLOWED_PPM < lowest and highest < ALLOWED_PPM:
        return "right"
    return "wrong" if lowest > ALLOWED_PPM or highest < -ALLOWED_PPM else "unclear"


def report(passed, name):
    print("pass" if passed else "FAIL", name, flush=True)
    return passed


serial_port.start(fd, reset)
wait_for(b"waiting for the host\r?\n", 30)
step(b"r", test_bytes(65536), 20)
step(b"e", test_bytes(65536), 20)
step(b"m", test_bytes(2000), 5)
step(b"b", test_bytes(2000), 5)
step(b"d", test_bytes(64), 5)

good = True
for _ in range(3):
    result = measure(seconds, MHZ)
    good &= report(result == "right", f"{MHZ} MHz against this computer's clock ({result})")
# The same check must notice another speed.
send(b"s")
wait_for(rb"speed 160 MHz\r?\n", 2)
good &= report(measure(5, MHZ) == "wrong", "the same measurement refuses 160 MHz")
send(b"f")
wait_for(rb"speed 240 MHz\r?\n", 2)
good &= report(measure(5, MHZ) != "wrong", "and no longer refuses after the way back to 240 MHz")
send(b"q" if good else b"x")
wait_for(rb"chip tests done, all passed\r?\n", 3)
crashes = test_log.crashes(heard)
for crash in crashes:
    report(False, crash)
sys.exit(0 if good and not crashes else 1)
