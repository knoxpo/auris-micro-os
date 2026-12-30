"""Talks to examples/esp32/clock-test, as `auris` and with `auris`. clock_test.sh starts it.
Arguments: emulator, the folder with the images, `auris`, the emulator, the size of the profile. Or: board, the
folder, `auris`, the port, short or night."""
import json, os, re, select, subprocess, sys, tempfile, threading, time, tty

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import qemu, serial_port, test_log
from frames import decode, encode

real = sys.argv[1] == "board"
auris = os.path.abspath(sys.argv[3])
TIME, ANSWER = 48, 176
WANTS, FIRST, CORRECTED, KEPT, JUMPED, REFUSED = range(6)
failed = []


def check(passed, name, seen=""):
    print(f"{'pass' if passed else 'FAIL'} {name}{'' if passed else f': {seen}'}", flush=True)
    if not passed:
        failed.append(name)


class Emulator:
    """A pseudo terminal in place of the port, so that `auris` can open it."""

    def __init__(self, image, in_step=True):
        self.folder = tempfile.TemporaryDirectory()
        with open(image, "rb") as f:
            self.flash = qemu.flash_file(self.folder.name, f.read(), int(sys.argv[5]))
        self.inside, self.outside = os.openpty()
        tty.setraw(self.outside)
        self.port = os.ttyname(self.outside)
        self.chip = qemu.start(sys.argv[4], self.folder.name, sleep=in_step)
        for source, target in [(self.chip.stdout.fileno(), self.inside), (self.inside, self.chip.stdin.fileno())]:
            threading.Thread(target=self.carry, args=(source, target), daemon=True).start()

    def carry(self, source, target):
        try:
            while data := os.read(source, 256):
                # A full line must not stop the device.
                if target != self.inside or select.select([], [target], [], 1)[1]:
                    os.write(target, data)
        except OSError:
            pass

    def read(self, seconds):
        return os.read(self.outside, 4096) if select.select([self.outside], [], [], seconds)[0] else b""

    def write(self, data):
        os.write(self.outside, data)

    def lend(self):
        """`auris` gets the port, and nobody else reads it meanwhile."""
        import fcntl
        import termios
        fcntl.ioctl(self.outside, termios.TIOCNXCL)

    def take_back(self):
        pass

    def end(self):
        self.chip.kill()
        self.chip.wait()
        check(qemu.kept_outside(self.flash, int(sys.argv[5])), "nothing behind the profile was written")


class Board:
    def __init__(self, image):
        subprocess.run(["scripts/flash.sh", "0", image], check=True)
        self.port = sys.argv[4]
        self.fd = serial_port.open_port(self.port)
        serial_port.start(self.fd, True)

    def read(self, seconds):
        return serial_port.read(self.fd, seconds)

    def write(self, data):
        os.write(self.fd, data)

    def lend(self):
        self.end()

    def take_back(self):
        self.fd = serial_port.open_port(self.port)
        serial_port.start(self.fd, False)

    def end(self):
        if self.fd is not None:
            os.close(self.fd)
        self.fd = None


class Watch:
    """What the device says, as lines and frames, with the time of the computer at which each arrived."""
    LINE = re.compile(r"^clock (\d+) ms, ticks (\d+), within (\d+) ms, (\w+)$")

    def __init__(self, device):
        self.device, self.rest, self.between = device, b"", None
        self.lines, self.answers, self.last = [], [], None
        # The last time before the latest start.
        self.before = None

    def read(self, seconds):
        for byte in self.device.read(seconds):
            if byte == 0:
                frame = decode(self.between) if self.between else None
                if frame and frame[0] == ANSWER:
                    message = frame[2]
                    numbers = [int.from_bytes(message[a:b], "little") for a, b in [(1, 9), (9, 17), (17, 21)]]
                    self.answers.append((frame[1], message[0], *numbers))
                # The end of a whole frame. Any other zero can be the start of one.
                self.between = None if frame else b""
            elif self.between is not None and (self.between or byte < 32):
                self.between += bytes([byte])
            else:
                self.between = None
                if byte != 10:
                    self.rest += b"" if byte == 13 else bytes([byte])
                    continue
                line, self.rest = self.rest.decode(errors="replace"), b""
                self.take(line)

    def take(self, line):
        if match := self.LINE.match(line):
            self.last = (time.time(), int(match[1]), int(match[2]), int(match[3]), match[4])
        elif line:
            print(line, flush=True)
        if line.startswith("clock test, the time is"):
            self.before = self.last
        self.lines.append(line)

    def until(self, what, done, seconds):
        end = time.monotonic() + seconds
        while not (found := done()):
            if time.monotonic() > end:
                check(False, f"{what} within {seconds} s")
                return found
            self.read(0.2)
        return found

    def line(self, text, seconds):
        """Waits for a new line with this text."""
        start = len(self.lines)
        return self.until(f"the text {text!r} came", lambda: any(text in line for line in self.lines[start:]), seconds)

    def next_time(self):
        """The next line with a time."""
        before = self.last
        self.until("the time came", lambda: self.last is not before, 60)
        return self.last

    def send(self, millis, number):
        """Sends a time, and returns the answer."""
        self.device.write(encode(TIME, number, int(millis).to_bytes(8, "little")))
        mine = lambda: [a for a in self.answers if a[0] == number]
        found = self.until("an answer came", mine, 10)
        return found[-1] if found else (number, None, 0, 0, 0)

    def check_end(self, name, crashes=0):
        text = "\n".join(self.lines)
        for line in re.findall(r"^FAIL .*|.*done, FAILED.*", text, re.MULTILINE):
            check(False, f"{name}: {line}")
        found = test_log.crashes(text.encode())
        check(bool(found) == bool(crashes), f"{name}: {'the one crash came' if crashes else 'no crash'}", found)


def agree(name, before, after):
    """Whether the time went on as it should between two lines. The emulator can be slower than the computer, but
    its slow clock is exact. On the board, the clock of the computer counts."""
    passed = after[1] - before[1]
    expected = (after[0] - before[0]) * 1000 if real else (after[2] - before[2]) / 150
    off = passed - expected
    print(f"     {passed} ms passed, {off:+.0f} ms off, within {after[3]} ms")
    # A line on the board waits for the serial port, so there is more room there.
    check(abs(off) <= after[3] + (100 if real else 5), name, off)
    if not real:
        check(abs(off) < 100, f"{name}, and is hardly off", off)


def now():
    return time.time() * 1000


def check_waits(watch, name, limit):
    """The most that a wait was late while the clock was set."""
    late = [int(us) for line in watch.lines for us in re.findall(r"waits, at most (\d+) us late", line)]
    check(late and late[0] < limit, name, late)


def exact():
    """The emulator keeps pace with this computer in the other two parts, and then a wait can end 10 ms late with
    nobody near the clock. Here it does not, so its own time is exact, and a wait shows what the clock does."""
    print("\n== the waits of other threads", flush=True)
    device = Emulator(f"{sys.argv[2]}/sleep/all.img", in_step=False)
    watch = Watch(device)
    try:
        watch.line("clock test, the time is unknown", 30)
        for number in range(1, 20):
            device.write(encode(TIME, number, int(now()).to_bytes(8, "little")))
            end = time.monotonic() + 1
            while time.monotonic() < end and not any(a[1] == FIRST for a in watch.answers):
                watch.read(0.05)
            if any(a[1] == FIRST for a in watch.answers):
                break
        watch.until("the tests ended", lambda: any("clock tests done" in line for line in watch.lines), 60)
        check_waits(watch, "no thread that waits notices that the time is set", 100)
    finally:
        device.end()


def with_shell():
    """Start, sources, a restart by the shell, a crash, and then `auris` itself."""
    print("\n== with the shell", flush=True)
    device = Device(f"{sys.argv[2]}/shell/all.img")
    watch = Watch(device)
    try:
        watch.line("clock test, the time is unknown", 30)
        asked = watch.until("the device asked for the time", lambda: watch.answers, 10)
        check(asked and asked[0] == (0, WANTS, 0, 0, 0), "it asks for the time, and has none", asked)
        # Nothing of this may count.
        damaged = bytearray(encode(TIME, 5, int(now()).to_bytes(8, "little")))
        damaged[8] ^= 4
        device.write(bytes(damaged))
        device.write(encode(TIME, 6, b"short"))
        old = watch.send(1_600_000_000_000, 7)
        check(old[1] == REFUSED and old[3] == 0, "a computer that is in 2020 is refused", old)
        check(all(a[0] not in (5, 6) for a in watch.answers), "a damaged time gets no answer")
        sent = now()
        first = watch.send(sent, 8)
        check(first[1] == FIRST and first[2] == 0, "the computer sets it", first)
        check(abs(first[3] - sent) < 200 and 1000 <= first[4] <= 1010, "it has the right time at once", (first, first[3] - sent))
        watch.line("clock tests done", 60)
        before = watch.next_time()
        check(before[4] == "Network", "the network was the last source", before)

        # A device cannot say goodbye to its clock here.
        device.write(b"\r")
        time.sleep(1)
        device.write(b"restart\r")
        watch.line("clock test, the time is known", 60)
        after = watch.next_time()
        check(after[4] == "Network", "after a restart it knows who set it", after)
        agree("the time goes on through a restart", before, after)
        watch.line("clock test, the time is known", 60)
        before, set_to = after, watch.before
        after = watch.next_time()
        check(3_590_000 < set_to[1] - before[1] < 3_660_000, "the network has set it an hour ahead", (before, set_to))
        agree("that goes on through a crash", set_to, after)

        by_auris(device, watch)
        watch.check_end("with the shell", crashes=1)
    finally:
        device.end()


def command(device, *args):
    """Runs `auris` on this port, and returns its exit code and output."""
    device.lend()
    # Without `lsof`, which would find this script at the end of the emulator.
    env = {**os.environ, "PATH": os.environ["PATH"] if real else "", "AURIS_NO_INPUT": "1"}
    done = subprocess.run([auris, *args, "--port", device.port], env=env, capture_output=True, text=True,
                          errors="replace", timeout=120, stdin=subprocess.DEVNULL)
    device.take_back()
    return done.returncode, done.stdout, done.stderr


def by_auris(device, watch):
    """`auris` finds a device whose time is wrong, and sets it."""
    wrong = watch.send(now() - 7_200_000, 9)
    check(wrong[1] == JUMPED, "a computer two hours behind is a jump", wrong)
    code, out, err = command(device, "time", "set", "--json")
    said = json.loads(out) if code == 0 else {}
    check(said.get("what") == "jumped" and abs(said.get("now_ms", 0) - now()) < 1500, "`auris time set` sets it",
          (code, out, err))
    code, out, err = command(device, "time", "set")
    check(code == 0 and "keeps it" in out, "and the second time, nothing changes", (code, out, err))
    watch.send(now() - 7_200_000, 10)
    code, out, err = command(device, "inspect", "power")
    print("     " + out.strip().replace("\n", "\n     "))
    check(code == 0 and "UTC, set by a computer 0 s ago" in out and "last jump" in out and "local " in out,
          "`auris inspect power` gives the time first, and shows it", (code, out, err))
    late = watch.send(now(), 11)
    check(late[1] == KEPT, "so it had the time of this computer", late)

    # The device restarts while `auris monitor` listens, as it does by itself on a board.
    watch.send(now() - 7_200_000, 12)
    device.write(b"\r")
    time.sleep(1)
    device.write(b"restart\r")
    options = ["--until", "set by a computer", "--seconds", "30"]
    code, out, err = command(device, "monitor", *options, *([] if real else ["--no-reset"]))
    # The reset line of a board takes its time away.
    expected = "the time is " if real else "the time jumped from "
    line = next((line for line in out.splitlines() if "set by a computer" in line), "")
    print(f"     {line}")
    check(code == 0 and expected in line, "`auris monitor` alone sets the time after a start", (code, out, err))
    check("\0" not in out and all(c.isprintable() or c in "\n\t" for c in out), "and shows none of the frames", out)
    if real:
        # Its first start tries all sources again, and one of them is an hour ahead for some seconds.
        watch.line("clock tests done", 60)
    late = watch.send(now(), 13)
    check(late[1] == KEPT, "so it had the time of this computer again", late)


def asleep():
    """Without the shell: light sleep in the idle time, and then deep sleep again and again."""
    print("\n== asleep", flush=True)
    seconds = 8 * 3600 if real and sys.argv[5] == "night" else 30
    device = Device(f"{sys.argv[2]}/sleep/all.img")
    watch = Watch(device)
    try:
        watch.line("clock test, the time is unknown", 30)
        watch.until("the device asked for the time", lambda: watch.answers, 10)
        # What comes while a real chip is in light sleep gets lost, so it needs more than one.
        for number in range(1, 6):
            device.write(encode(TIME, number, int(now()).to_bytes(8, "little")))
            end = time.monotonic() + 1
            while time.monotonic() < end and not any(a[1] == FIRST for a in watch.answers):
                watch.read(0.05)
            if any(a[1] == FIRST for a in watch.answers):
                break
        check(any(a[1] == FIRST for a in watch.answers), "the computer sets it", watch.answers)
        watch.line("clock tests done", 90)
        before = watch.next_time()
        # Something came over the cable, so it stays awake for 30 seconds, or longer in between.
        watch.line("clock test, the time is known", 90)
        light = [int(ms) for line in watch.lines for ms in re.findall(r"slept (\d+) ms", line)]
        check(light and light[-1] >= 5_000, "it was in light sleep before", light[-3:])
        # The slow clock may be 5 % off, and the crystal hardly at all. So the device has to be less sure now.
        grown = watch.before[3] - before[3]
        check(grown > 0.04 * light[-1], "it knows that the time got worse in light sleep", (grown, light[-1]))
        agree("the time goes on through light and deep sleep", before, watch.next_time())
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            watch.line("clock test, the time is known", 60)
        after = watch.next_time()
        agree("the time goes on through many sleeps", before, after)
        check(after[4] == "Network", "and it still knows who set it", after)
        if real:
            check_waits(watch, "no thread that waits notices that the time is set", 5000)
        watch.check_end("asleep")
    finally:
        device.end()


Device = Board if real else Emulator
if not real:
    exact()
with_shell()
asleep()
what = "on the ESP32" if real else "emulator, not hardware"
print(f"\nclock, {what}: " + ("FAILED: " + "; ".join(failed) if failed else "all passed"))
sys.exit(1 if failed else 0)
