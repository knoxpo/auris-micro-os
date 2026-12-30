"""Watches examples/esp32/light-sleep-test. light_sleep_test.sh starts it. Arguments: emulator, `auris`, the
folder with the images, the emulator, the size of the profile. Or: board, `auris`, the folder, the port, short
or night."""
import fcntl, os, re, select, subprocess, sys, tempfile, termios, threading, time, tty

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import qemu, serial_port, test_log

auris, folder = sys.argv[2:4]
real = sys.argv[1] == "board"
# In a million. The slow clock is counted every 10 seconds, so its own error is far larger than that of the
# crystal. Nobody has measured it yet. This is 26 seconds in a day.
WORST = 300
failed = []


def check(passed, name):
    print(f"{'pass' if passed else 'FAIL'} {name}", flush=True)
    if not passed:
        failed.append(name)


class Emulator:
    """With a pseudo terminal in place of the port, for `auris`. Without `waits`, it leaves out the time in
    which nothing happens. Then each run is the same, but it takes no input."""

    def __init__(self, name, waits):
        self.folder, self.size = tempfile.TemporaryDirectory(), int(sys.argv[5])
        with open(f"{folder}/{name}/all.img", "rb") as f:
            self.flash = qemu.flash_file(self.folder.name, f.read(), self.size)
        self.inside, self.outside = os.openpty()
        tty.setraw(self.outside)
        self.port = os.ttyname(self.outside)
        self.reads = True
        self.chip = qemu.start(sys.argv[4], self.folder.name, sleep=waits)
        for source, target in [(self.chip.stdout.fileno(), self.inside), (self.inside, self.chip.stdin.fileno())]:
            threading.Thread(target=self.carry, args=(source, target), daemon=True).start()

    def carry(self, source, target):
        try:
            while data := os.read(source, 256):
                # A full line that nobody reads must not stop the device.
                if target != self.inside or select.select([], [target], [], 1 if self.reads else 0)[1]:
                    os.write(target, data)
        except OSError:
            pass

    def read(self, seconds):
        return os.read(self.outside, 4096) if select.select([self.outside], [], [], seconds)[0] else b""

    def let_go(self):
        """`auris` keeps the port for itself, and `outside` stays open."""
        self.reads = False
        fcntl.ioctl(self.outside, termios.TIOCNXCL)

    def take_back(self):
        fcntl.ioctl(self.outside, termios.TIOCNXCL)
        self.reads = True

    def end(self):
        self.chip.kill()
        self.chip.wait()
        check(qemu.kept_outside(self.flash, self.size), "nothing behind the profile was written")


class Board:
    def __init__(self, name, waits):
        self.port = sys.argv[4]
        # One start, not two: the bootloader takes the second one for a failed trial.
        subprocess.run(["scripts/flash.sh", "0", f"{folder}/{name}/all.img"], check=True,
                       env={**os.environ, "AFTER": "no-reset"})
        self.fd = None
        self.take_back(True)

    def read(self, seconds):
        return serial_port.read(self.fd, seconds)

    def let_go(self):
        os.close(self.fd)

    def take_back(self, reset=False):
        self.fd = serial_port.open_port(self.port)
        serial_port.start(self.fd, reset)

    def end(self):
        os.close(self.fd)


def watch(device, seconds, done, quiet=False):
    """The lines with the time at which each began to arrive, until `done(line)` says so. `quiet` is for a run
    whose waits are as late as this computer is busy, or that cannot sleep. Only its end counts."""
    lines, rest, began, end = [], b"", None, time.monotonic() + seconds
    while time.monotonic() < end:
        data = device.read(0.5)
        now = time.monotonic()
        for byte in data.replace(b"\r", b""):
            began = began or now
            if byte != 10:
                rest += bytes([byte])
                continue
            line, rest = rest.decode(errors="replace"), b""
            lines.append((began, line))
            began = None
            if not quiet:
                print(line, flush=True)
            if done(line):
                return lines
    check(False, f"the last line came within {seconds} seconds")
    return lines


def text_of(lines):
    return "\n".join(line for _, line in lines)


def without_crashes(name, text):
    for line in re.findall(r"^FAIL .*|.*done, FAILED.*", text, re.MULTILINE):
        check(False, f"{name}: {line}")
    crashes = test_log.crashes(text.encode())
    check(not crashes, f"{name}: no crash and no other restart {crashes or ''}".rstrip())


CLOCK = re.compile(r"clock (\d+) us, (\d+) sleeps, (\d+) by pins, (\d+) ms, at most (\d+) us late, slow clock (\d+)")


def clocks(lines):
    return [(at, [int(n) for n in match.groups()]) for at, line in lines if (match := CLOCK.fullmatch(line))]


def run(*args):
    command = [auris, *args]
    done = subprocess.run(command, capture_output=True, text=True, timeout=90, stdin=subprocess.DEVNULL,
                          env={**os.environ, "PATH": "" if not real else os.environ["PATH"]})
    print(f"$ auris {' '.join(args)}\n{done.stdout}{done.stderr}", end="", flush=True)
    return done.returncode, done.stdout


def inspect(device):
    device.let_go()
    code, out = run("inspect", "power", "--port", device.port)
    device.take_back()
    return code, out


def long_command(device, count):
    """A command that takes 40 s. The device stays awake meanwhile, and says why."""
    device.let_go()
    # `auris` does not wait for its end.
    run("shell", "wait", "--timeout", "3", "--port", device.port)
    device.take_back()
    lines = watch(device, count * 5 + 60, after(count))
    text = text_of(lines)
    without_crashes("a long command", text)
    check(text.count("the wake lock command is held for more than its 30000 ms") == 1,
          "a command that takes too long is named, once")
    end = next((place for place, (_, line) in enumerate(lines) if "the command ends" in line), 0)
    ups = clocks(lines[:end])
    check(len(ups) > 1 and ups[0][1][1] == ups[-1][1][1], "it does not sleep while a command runs")
    ups = clocks(lines[end:])
    check(bool(ups) and ups[-1][1][1] > ups[0][1][1], "it sleeps again after the command")


def tests(device):
    lines = watch(device, 300, lambda line: "sleep tests done" in line)
    text = text_of(lines)
    without_crashes("tests", text)
    check("light sleep tests done, all passed" in text, "every step passed")
    check(text.count("is held for more than") == 1, "one lock was held for too long, and the warning came once")
    check(text.count("skip ") == (1 if real else 3), "only the steps that cannot work here were skipped")
    return lines


def first_seconds(lines):
    """The chip is warm from the writing of its flash, and its slow clock changes most in its first sleeps."""
    start = next(((at, int(m[1])) for at, line in lines if (m := re.search(r"light sleep test, (\d+) us", line))), None)
    ups = clocks(lines)
    if start is None or not ups:
        return check(False, "the device says its time at the start and after the tests")
    took, other = (ups[0][1][0] - start[1]) / 1e6, ups[0][0] - start[0]
    print(f"     the first {took:.3f} s by the device were {other:.3f} s by the computer")
    check(abs(took - other) < 0.1, "the clock was less than 0.1 s off by then")


def compare(lines, seconds):
    """The clock of the device beside another one. Returns what the last line says."""
    ups = clocks(lines)
    if len(ups) < 2:
        check(False, "the device says its time again and again")
        return None
    (first_at, first), (last_at, last) = ups[0], ups[-1]
    took = (last[0] - first[0]) / 1e6
    other = last_at - first_at if real else (last[5] - first[5]) / 150_000
    off = (took - other) / other * 1e6
    slept = (last[3] - first[3]) / 1000
    print(f"     {took:.3f} s by the device, {other:.3f} s by the {'computer' if real else 'slow clock'}, {off:+.0f} in a million")
    print(f"     {last[1] - first[1]} sleeps with {slept:.1f} s, at most {last[4]} us late")
    check(took > seconds, "it ran for all of the time")
    # The computer notes the time of a line only to about 20 ms.
    check(abs(off) < WORST + (20_000 / other if real else 0), f"the clock is less than {WORST} in a million off")
    check(slept > took * 0.8, "it slept most of the time")
    return last


def after(count):
    seen = [0]

    def done(line):
        seen[0] += CLOCK.fullmatch(line) is not None
        return seen[0] >= count
    return done


def trial(kind):
    if not os.path.exists(f"{folder}/trial"):
        return
    print("\n== trial", flush=True)
    device = kind("trial", True)
    lines = watch(device, 400, after(1), quiet=True)
    check(not test_log.crashes(text_of(lines).encode()), "no crash and no other restart")
    check(text_of(lines).count("Auris bootloader ") == 1, "it did not go back")
    device.let_go()
    code, out = run("shell", "version", "--port", device.port)
    check(code == 0 and "confirmed" in out, "a new version that sleeps all the time is confirmed")
    device.take_back()
    device.end()


def hang():
    """A thread that does not check in, and a system that hangs, both after light sleep."""
    print("\n== hang", flush=True)
    device = Board("hang", True)
    lines = watch(device, 60, lambda line: "hang tests done" in line)
    device.end()
    at = [when for when, line in lines if "and now it hangs" in line]
    starts = [(when, line) for when, line in lines if "hang test, " in line]
    check([line.split(", ")[-1] for _, line in starts] == ["PowerOn", "Software", "RtcWatchdog"],
          "the supervisor restarts it, and then its watchdog")
    check(any("heart" in line for _, line in lines), "the supervisor names the thread")
    if len(at) == 2 and len(starts) == 3:
        print(f"     the next start came {starts[1][0] - at[0]:.1f} s and {starts[2][0] - at[1]:.1f} s later")
    check(all("0 sleeps" != line.split(",")[0].strip() for _, line in lines), "it slept before")


if real:
    device = Board("tests", True)
    began = tests(device)
    count, each = (480, 60) if sys.argv[5] == "night" else (120, 5)
    lines = began + watch(device, count * each + 120, after(count + 1))
    first_seconds(lines)
    without_crashes("sleep", text_of(lines))
    last = compare(lines, count * each - 1)
    # Nothing was sent since the start, so it sleeps now. The first bytes of the question wake it.
    code, out = inspect(device)
    check(code == 0 and "sleep      light" in out, "`auris inspect power` wakes it and gets an answer")
    check("awake for  cable, " in out, "it stays awake after that for somebody who goes on")
    lines = watch(device, 200, after(2 if each == 60 else 10))
    without_crashes("the end", text_of(lines))
    ups = clocks(lines)
    check(bool(ups) and last is not None and ups[-1][1][2] > last[2], "the cable ended a sleep")
    check(bool(ups) and ups[-1][1][1] > ups[0][1][1], "it sleeps again after 30 s")
    # In a night, the lines are too far apart.
    if each == 5:
        long_command(device, 17)
    device.end()
    trial(Board)
    hang()
else:
    print("== tests", flush=True)
    device = Emulator("tests", False)
    tests(device)
    lines = watch(device, 120, after(7))
    without_crashes("sleep", text_of(lines))
    compare(lines, 29)
    device.end()

    # With the time of this computer, because `auris` sends something.
    print("\n== auris inspect power", flush=True)
    device = Emulator("tests", True)
    watch(device, 300, after(1), quiet=True)
    code, out = inspect(device)
    check(code == 0 and "sleep      light, while all threads wait" in out, "`auris inspect power` says how it sleeps")
    check(re.search(r"^slept      .*, [1-9]\d* times$", out, re.MULTILINE) is not None, "and how often")
    check("awake for  cable, 0 s of 30 s" in out, "and that the question keeps it awake")
    device.let_go()
    run("shell", "threads", "--port", device.port)
    device.take_back()
    ups = clocks(watch(device, 200, after(3)))
    check(bool(ups) and ups[-1][1][1] == ups[-2][1][1], "it does not sleep in the time after the question")
    ups = clocks(watch(device, 300, after(7)))
    check(bool(ups) and ups[-1][1][1] > ups[0][1][1], "it sleeps again after 30 s")
    long_command(device, 17)
    device.end()

    trial(Emulator)

    print("\n== real", flush=True)
    device = Emulator("real", False)
    lines = watch(device, 300, after(1), quiet=True)
    device.end()
    ups = clocks(lines)
    check(bool(ups) and ups[-1][1][1] == 0, "without pretending, a program runs in the emulator and never sleeps")
what = "on the ESP32" if real else "pretended sleep in the emulator, not hardware"
print(f"\nlight sleep, {what}: " + ("FAILED: " + "; ".join(failed) if failed else "all passed"))
sys.exit(1 if failed else 0)
