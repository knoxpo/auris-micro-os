"""Watches examples/esp32/schedule-test. schedule_test.sh starts it. Arguments: emulator, `auris`, the folder with the
image, the emulator, the size of the profile, short or timed-wake. Or: board, `auris`, the folder, the port, short,
night or timed-wake."""
import fcntl, os, re, select, subprocess, sys, tempfile, termios, threading, time, tty

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import qemu, serial_port, test_log

auris, folder = sys.argv[2:4]
real = sys.argv[1] == "board"
long_night = real and sys.argv[5] == "night"
# In a thousand, as in sleep_test.py.
WORST = 50
failed = []


def check(passed, name):
    print(f"{'pass' if passed else 'FAIL'} {name}", flush=True)
    if not passed:
        failed.append(name)


class Emulator:
    """With a pseudo terminal in place of the port, for `auris`. It takes as long as a chip would. If it left out the
    time in which nothing happens, a restart could take it to the end of the watchdog."""

    def __init__(self):
        self.folder, self.size = tempfile.TemporaryDirectory(), int(sys.argv[5])
        with open(f"{folder}/all.img", "rb") as f:
            self.flash = qemu.flash_file(self.folder.name, f.read(), self.size)
        self.inside, self.outside = os.openpty()
        tty.setraw(self.outside)
        self.port = os.ttyname(self.outside)
        self.reads = True
        self.chip = qemu.start(sys.argv[4], self.folder.name, sleep=True)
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
    def __init__(self):
        self.port = sys.argv[4]
        subprocess.run(["scripts/flash.sh", "0", f"{folder}/all.img"], check=True)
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


def watch(device, seconds, done):
    """The lines with the time at which each began to arrive, until `done(line)` says so."""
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
            print(line, flush=True)
            if done(line):
                return lines
    check(False, f"the last line came within {seconds} seconds")
    return lines


def text_of(lines):
    return "\n".join(line for _, line in lines)


def without_crashes(name, lines):
    text = text_of(lines)
    for line in re.findall(r"^FAIL .*|.*done, FAILED.*", text, re.MULTILINE):
        check(False, f"{name}: {line}")
    crashes = test_log.crashes(text.encode())
    check(not crashes, f"{name}: no crash and no other restart {crashes or ''}".rstrip())


START = re.compile(r"     start after (\d+) nights, slow clock (\d+)")
# In milliseconds of the day, and the slow clock.
SLEEP = re.compile(r"     before sleep (\d+), at (\d+), slow clock (\d+)")
MORNING = 22 * 3600_000 + 60_000


def compare_nights(lines):
    """Each start beside the last line of `sleep::before` in front of it, by another clock than that of the device."""
    before, nights = None, []
    for at, line in lines:
        # A question for the time can stand in front of it.
        if match := SLEEP.search(line):
            before = (at, int(match[2]), int(match[3]))
        elif (match := START.fullmatch(line)) and before:
            took = at - before[0] if real else (int(match[2]) - before[2]) / 150_000
            nights.append((took, (MORNING - before[1]) / 1000))
            before = None
    for took, expected in nights:
        print(f"     a night took {took:.3f} s, and {expected:.3f} s were left until 22:01")
    check(len(nights) == 3, "there were three nights")
    # The start of the program is some milliseconds after the wake-up.
    check(all(abs(took - expected) < expected * WORST / 1000 + 0.5 for took, expected in nights),
          f"no night was off by more than {WORST} in a thousand")


def power(device):
    device.let_go()
    done = subprocess.run([auris, "inspect", "power", "--port", device.port], capture_output=True, text=True, timeout=90,
                          stdin=subprocess.DEVNULL, env={**os.environ, "PATH": os.environ["PATH"] if real else ""})
    print(f"$ auris inspect power\n{done.stdout}{done.stderr}", end="", flush=True)
    device.take_back()
    return done.returncode, done.stdout


AWAKE = re.compile(r"awake \d+ ms after the start, (\d+) long sleeps, by (.*)")



def end():
    device.end()
    what = "on the ESP32" if real else "pretended sleep in the emulator, not hardware"
    print(f"\nschedule, {what}: " + ("FAILED: " + "; ".join(failed) if failed else "all passed"))
    sys.exit(1 if failed else 0)


device = (Board if real else Emulator)()
if sys.argv[-1] == "timed-wake":
    lines = watch(device, 400, lambda line: "timed wake tests done" in line)
    without_crashes("tests", lines)
    check("timed wake tests done, all passed" in text_of(lines), "every step passed")
    starts = [match[1] for _, line in lines if (match := START.fullmatch(line))]
    check(starts == ["0", "1", "2", "3"], f"it started once for each deep sleep: {', '.join(starts)}")
    end()
lines = watch(device, 1500, lambda line: "schedule tests done" in line)
without_crashes("tests", lines)
text = text_of(lines)
check("schedule tests done, all passed" in text, "every step passed")
check(text.count("skip ") == (0 if real else 1), "only the step with a pin was skipped, if this is no chip")
for name in ["calibration", "another"]:
    line = f'it is time to sleep, but the device stays awake: Lock("{name}")'
    check(text.count(line) == 1, f"it says once that the lock {name} keeps it awake")
line = "nobody has told the device the time yet."
check(text.count(line) == 1, "it says once, at its first start, that it does not know the time")
# Three times out of deep sleep, and never again for the same night. The last one is by a pin.
starts = [match[1] for _, line in lines if (match := START.fullmatch(line))]
check(starts == ["0", "0", "1", "2", "3"], f"it started once for each night: {', '.join(starts)}")
check(text.count("Auris bootloader ") == 1, "the bootloader is quiet after a wake-up")
compare_nights(lines)
if long_night:
    lines = watch(device, 9 * 3600, lambda line: "the long night is over" in line)
    without_crashes("the long night", lines)
    before = next((at for at, line in reversed(lines) if SLEEP.search(line)), None)
    took = lines[-1][0] - (before or 0)
    print(f"     it took {took:.1f} s")
    check(before is not None and abs(took - 8 * 3600) < 8 * 3600 * WORST / 1000, "it was off for 8 hours")
    check("Some(OnTime)" in lines[-1][1], "and came on by itself")

# It sleeps after 10 s, so the first bytes can wake it. That is one sleep more, and the next one is after 30 s.
lines = watch(device, 120, lambda line: AWAKE.fullmatch(line) is not None)
count = int(AWAKE.fullmatch(lines[-1][1])[1]) if lines and AWAKE.fullmatch(lines[-1][1]) else 0
code, out = power(device)
for expected in ["by itself  light, after 10 s without use", "last use   0 s ago, the cable", "wakes at   12:00", "next       "]:
    check(code == 0 and expected in out, f"`auris inspect power` says: {expected.strip()}")
off = "from 22:00 to 06:00" if long_night else "from 22:00 to 22:01"
check(f"off        {off}, and sleeps deep then" in out, "and when it is off")
lines += watch(device, 200, lambda line: (m := AWAKE.fullmatch(line)) is not None and int(m[1]) > count + 1)
without_crashes("the end", lines)
counts = [int(m[1]) for _, line in lines if (m := AWAKE.fullmatch(line))]
check(bool(counts) and counts[-1] > count + 1, "it sleeps by itself again after 30 s")
end()
