"""Stands between the `auris` command and a device that runs update-test, and sees every message of an
update. So it can measure, flood the device, and reset it at a chosen moment. update_test.sh starts it.
Arguments: load, resets or cuts, number of resets or cuts, auris, folder with the releases, and then either the port
of the board, or the emulator and the size of the profile."""
import json, os, random, re, statistics, subprocess, sys, tempfile, termios, threading, time, tty, zlib

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import qemu, serial_port

mode, resets, auris, work = sys.argv[1], int(sys.argv[2]), sys.argv[3], sys.argv[4]
HELLO, OFFER, PART, FINISH = 1, 2, 3, 4
STATUS, READY, DONE, REFUSED = 129, 130, 131, 132
GOOD, ON_TRIAL = 0, 1


class Board:
    name = "the ESP32"

    def __init__(self, port):
        self.fd = serial_port.open_port(port)
        serial_port.start(self.fd, True)

    def read(self):
        """Nothing too while the port is closed or gone, which only happens with the mode `cuts`."""
        try:
            if self.fd is not None:
                return serial_port.read(self.fd, 0.05)
        except (OSError, ValueError):
            pass
        time.sleep(0.01)
        return b""

    def write(self, data):
        while data and self.fd is not None:
            try:
                data = data[os.write(self.fd, data):]
            except BlockingIOError:
                time.sleep(0.0005)
            except (OSError, TypeError):
                return

    def drop_unsent(self):
        termios.tcflush(self.fd, termios.TCOFLUSH)

    def reset(self):
        """The reset line stops the chip, and not its power."""
        serial_port.line(self.fd, termios.TIOCM_RTS, True)
        time.sleep(0.1)
        serial_port.line(self.fd, termios.TIOCM_RTS, False)

    def end(self):
        """The port closes with this program."""


class Emulator:
    """A reset turns the emulator off and on again."""
    name = "emulator, not hardware"

    def __init__(self, program, size):
        self.program = program
        self.folder = tempfile.TemporaryDirectory()
        with open(f"{work}/0.0.1/all.img", "rb") as f:
            qemu.flash_file(self.folder.name, f.read(), size)
        self.start()

    def start(self):
        self.chip = qemu.start(self.program, self.folder.name, sleep=True)

    def read(self):
        chip = self.chip
        data = os.read(chip.stdout.fileno(), 4096) if chip else b""
        if not data:
            time.sleep(0.01)
        return data

    def write(self, data):
        chip = self.chip
        try:
            for at in range(0, len(data) if chip else 0, 256):
                os.write(chip.stdin.fileno(), data[at:at + 256])
        except BrokenPipeError:
            pass

    def drop_unsent(self):
        pass

    def reset(self):
        self.end()
        self.start()

    def end(self):
        if self.chip:
            self.chip.kill()
            self.chip.wait()


def encode(kind, number, message=b""):
    content = bytes([1, kind]) + number.to_bytes(2, "little") + message
    content += zlib.crc32(content).to_bytes(4, "little")
    out = bytearray()
    # Each block starts with the distance to the next zero, which is left out.
    for block in content.split(b"\0"):
        while len(block) >= 254:
            out += b"\xff" + block[:254]
            block = block[254:]
        out += bytes([len(block) + 1]) + block
    return b"\0" + bytes(out) + b"\0"


def decode(data):
    """Kind, number and message, or None for text and damaged frames."""
    out, at = bytearray(), 0
    while at < len(data):
        distance = data[at]
        out += data[at + 1:at + distance]
        at += distance
        if distance != 255 and at < len(data):
            out.append(0)
    if at != len(data) or len(out) < 8 or out[0] != 1:
        return None
    if zlib.crc32(out[:-4]) != int.from_bytes(out[-4:], "little"):
        return None
    return out[1], int.from_bytes(out[2:4], "little"), bytes(out[4:-4])


class Line:
    """Passes everything on, and keeps it: messages with their time, and the text of the program."""

    def __init__(self, device):
        self.device = device
        self.log = open(f"{work}/line.log", "wb", buffering=0)
        self.near, self.far = os.openpty()
        tty.setraw(self.far)
        os.set_blocking(self.near, False)
        self.port = os.ttyname(self.far)
        self.messages = []
        self.lines = []
        self.changed = threading.Condition()
        self.sending = threading.Lock()
        self.number = 0
        threading.Thread(target=self.from_device, daemon=True).start()
        threading.Thread(target=self.to_device, daemon=True).start()

    def note(self, piece):
        if found := decode(piece):
            with self.changed:
                self.messages.append((time.monotonic(), *found))
                self.changed.notify_all()

    def from_device(self):
        rest, text = b"", b""
        while True:
            data = self.device.read()
            if not data:
                continue
            self.log.write(data)
            try:
                os.write(self.near, data)
            except BlockingIOError:
                pass  # No `auris` reads now.
            *pieces, rest = (rest + data).split(b"\0")
            for piece in pieces:
                self.note(piece)
            *lines, text = (text + data).split(b"\n")
            with self.changed:
                self.lines += [(time.monotonic(), line) for line in lines]
                self.changed.notify_all()

    def to_device(self):
        """Passes on whole frames, so that `ask` never gets into the middle of one."""
        rest = b""
        while True:
            try:
                rest += os.read(self.near, 4096)
            except BlockingIOError:
                time.sleep(0.0005)
                continue
            while (end := rest.find(b"\0", 1)) > 0:
                frame, rest = rest[:end + 1], rest[end + 1:]
                self.note(frame[1:-1])
                with self.sending:
                    self.device.write(frame)

    def wait(self, find, seconds):
        """The first result of `find` that is not None, or None."""
        with self.changed:
            self.changed.wait_for(lambda: find() is not None, seconds)
            return find()

    def message(self, kinds, since, seconds=60):
        """The first message of these kinds after a moment."""
        return self.wait(lambda: next((m for m in self.messages if m[0] >= since and m[1] in kinds), None), seconds)

    def line(self, text, since, seconds=30):
        return self.wait(lambda: next((t for t, l in self.lines if t >= since and text in l), None), seconds)

    def running(self, since):
        """Waits until a program runs, and asks it which version it is, and its state."""
        if self.line(b"program runs", since) is None:
            return None, None
        for _ in range(6):
            self.number = self.number % 65535 + 1
            asked = time.monotonic()
            with self.sending:
                self.device.write(encode(HELLO, self.number))
            number = self.number
            answer = self.wait(lambda: next((m for m in self.messages if m[0] >= asked and m[1] == STATUS
                                             and m[2] == number), None), 2)
            if answer:
                version = [int.from_bytes(answer[3][i:i + 2], "little") for i in (0, 2, 4)]
                return ".".join(map(str, version)), answer[3][6]
        return None, None


failed = 0


def check(what, good, out=""):
    global failed
    failed += not good
    print(f"{'pass' if good else 'FAIL'}  {what}", flush=True)
    if not good and out:
        print(out, flush=True)
    return good


def install(version):
    """Starts `auris ota install`. Without `lsof`, which would find this script at the end of the line."""
    import fcntl
    # `auris` keeps the port for itself until everybody has closed it, and `far` never does.
    fcntl.ioctl(line.far, termios.TIOCNXCL)
    termios.tcflush(line.far, termios.TCIOFLUSH)
    return subprocess.Popen([auris, "ota", "install", f"{work}/{version}.ota", "--json", "--port", line.port],
                            env={**os.environ, "PATH": ""}, text=True, errors="replace",
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT)


def end(process):
    try:
        out, _ = process.communicate(timeout=180)
    except subprocess.TimeoutExpired:
        process.kill()
        out, _ = process.communicate()
    return process.returncode, out


def ms(values):
    values = [v * 1000 for v in values]
    return f"{min(values):.0f} to {max(values):.0f} ms, median {statistics.median(values):.0f}"


def measured_install(version, what):
    begin = time.monotonic()
    status, out = end(install(version))
    total = time.monotonic() - begin
    if not check(f"{what} ({total:.1f} s)", status == 0, out):
        return None
    sent = [m for m in line.messages if m[0] >= begin]
    asked = [m for m in sent if m[1] in (OFFER, PART, FINISH)]
    parts = [m for m in asked if m[1] == PART and len(m[3]) == 8 + 1024]
    repeated = len(asked) - len({m[2] for m in asked})
    first, answers = {}, {}
    for m in asked:
        first.setdefault(m[2], m)
    for m in sent:
        if m[1] in (READY, DONE):
            answers.setdefault(m[2], m[0])
    took = lambda some: [answers[m[2]] - m[0] for m in some if first[m[2]] is m and m[2] in answers]
    of_kind = lambda kind: took(m for m in asked if m[1] == kind)
    all_parts = [m[0] for m in asked if m[1] == PART]
    finish = next(m[0] for m in asked if m[1] == FINISH)
    size = sum({m[2]: len(m[3]) - 8 for m in asked if m[1] == PART}.values())
    print(f"      {size} bytes in {finish - all_parts[0]:.2f} s, {(finish - all_parts[0]) * 1024000 / size:.1f} ms "
          f"for each KiB, {size / (finish - all_parts[0]) / 1000:.2f} kB/s")
    print(f"      request to reply, for a part of 1 KiB: {ms(took(parts))}. Offer: {ms(of_kind(OFFER))}. "
          f"Finish: {ms(of_kind(FINISH))}")
    print(f"      {len(asked)} requests, {repeated} of them repeated", flush=True)
    return finish - all_parts[0], of_kind(FINISH)[-1]


def stack():
    used = [int(m[1]) for _, l in line.lines if (m := re.search(rb"updates used (\d+) bytes of stack", l))]
    print(f"      stack of the update thread: {max(used, default=0)} bytes at most so far", flush=True)


def share(begin, until):
    """How often the less urgent thread worked for each second, and the longest time without a line."""
    lines = [(t, int(m[1])) for t, l in line.lines
             if begin <= t < until and (m := re.search(rb"program runs, worked (\d+) times", l))]
    times = [begin, *(t for t, _ in lines), until]
    return sum(n for _, n in lines) / (until - begin), max(b - a for a, b in zip(times, times[1:]))


def flood(what, make, seconds, least):
    """Sends requests without a pause and without waiting for replies."""
    time.sleep(1)
    begin = time.monotonic()
    time.sleep(5)
    normal, _ = share(begin, time.monotonic())
    begin, sent = time.monotonic(), 0
    while time.monotonic() < begin + seconds:
        with line.sending:
            line.device.write(make(sent % 65535 + 1))
        sent += 1
    until = time.monotonic()
    line.device.drop_unsent()
    worked, gap = share(begin + 1, until)
    replies = sum(1 for m in line.messages if begin <= m[0] < until and m[1] >= STATUS)
    part = worked / max(normal, 1)
    text = f"during a flood of {what}, a less urgent thread gets {part:.0%} of its usual time"
    if real:
        check(text, part > least and gap < 2)
    else:
        print(f"skip  {text}: the emulator takes input faster than a real line")
    print(f"      {sent} sent in {until - begin:.0f} s, {replies} answered, longest time without a line "
          f"{gap * 1000:.0f} ms", flush=True)
    # The emulator takes everything that was sent, however long that needs.
    while line.message(range(STATUS, REFUSED + 1), time.monotonic(), 2):
        pass


def load():
    check("0.0.1 runs", line.running(0) == ("0.0.1", GOOD))
    measured_install("0.0.2", "0.0.2 is installed")
    stack()
    measured_install("0.0.3", "0.0.3 is installed, which prints without a pause")
    begin = time.monotonic()
    time.sleep(3)
    texts = [l for t, l in line.lines if t >= begin]
    size = sum(len(l) + 1 for l in texts)
    if real:
        check(f"it fills the line with text ({size / 3 / 11520:.0%})", size / 3 > 0.9 * 11520)
    measured_install("0.0.4", "beside that text, 0.0.4 is installed")
    stack()
    with open(f"{work}/wrong-key.ota", "rb") as f:
        head = f.read(8)
        # The signature, then the manifest.
        offer = f.read(64 + int.from_bytes(head[6:8], "little"))
    flood("offers with a wrong signature", lambda n: encode(OFFER, n, offer), 15, 0.5)
    flood("hellos", lambda n: encode(HELLO, n), 15, 0.3)
    check("0.0.4 still runs", line.running(time.monotonic()) == ("0.0.4", GOOD))
    measured_install("0.0.5", "after the floods, 0.0.5 is installed")
    stack()


def at_random():
    seed = int(os.environ.get("SEED") or random.randrange(1 << 32))
    print(f"      SEED={seed} for the same moments again")
    moments = random.Random(seed)
    check("0.0.1 runs", line.running(0) == ("0.0.1", GOOD))
    times = measured_install("0.0.2", "0.0.2 is installed")
    if not times:
        return
    transfer, finish = times
    now = "0.0.2"
    for i in range(resets):
        new = f"0.0.{3 + i}"
        # Where the moment counts from, and how long after that it may come.
        kind, since, first, last = [
            ("transfer", PART, 0, transfer),
            ("finish", FINISH, 0, finish),
            # The last writes come right before the reply.
            ("selection", FINISH, 0.8 * finish, 1.1 * finish),
            ("wait for the restart", DONE, 0, 1.4),
            ("trial", b"restarting with the new version", 0, 5.5),
        ][i % 5]
        begin = time.monotonic()
        process = install(new)
        if isinstance(since, bytes):
            start = line.line(since, begin, 90)
        else:
            start = (line.message([since], begin, 90) or [None])[0]
        if start is None:
            process.kill()
            check(f"reset {i + 1}: the update came as far as the {kind}", False, end(process)[1])
            return
        moment = moments.uniform(first, last)
        time.sleep(max(0, start + moment - time.monotonic()))
        selected = any(m[0] >= begin and m[1] == DONE for m in line.messages)
        first_line = line.line(b"program runs", start, 0) if kind == "trial" else None
        ran = time.monotonic() - first_line if first_line else 0
        line.device.reset()
        # What the chip sent before may still be on its way.
        reset = time.monotonic() + 0.05
        version, state = line.running(reset)
        old, on_trial = (version, state) == (now, GOOD), (version, state) == (new, ON_TRIAL)
        if kind == "transfer":
            right = old
        elif kind != "trial":
            right = on_trial or (old and not selected)
        elif not real:
            # The emulator prints nothing for seconds after the restart, so nobody knows how far it is.
            right = version in (now, new)
        elif not ran:
            # Before, or right after the bootloader has begun the trial.
            right = old or on_trial
        else:
            # The new version confirms itself after 5 s. Without that, it never starts again.
            right = (old and ran < 5.2) or ((version, state) == (new, GOOD) and ran > 4.8)
        status, out = end(process)
        ready = line.message([READY], reset, 0)
        at = f", it went on at {int.from_bytes(ready[3][4:8], 'little') // 1024} KiB" if ready else ""
        if ran:
            at = f" after the new version ran for {ran:.1f} s{at}"
        again = ""
        if status:
            again = ", the same command again"
            status, out2 = end(install(new))
            out += out2
        last_one = line.running(time.monotonic())
        good = right and status == 0 and last_one == (new, GOOD)
        check(f"reset {i + 1}, {kind}, after {moment * 1000:.0f} ms{' (selected)' if selected else ''}: "
              f"{version or 'nothing'} started{' on trial' if state == ON_TRIAL else ''}{at}{again}, then {last_one[0]} runs",
              good, out)
        if not good:
            return
        now = new


real = len(sys.argv) == 6
port = sys.argv[5]
line = Line(Board(port) if real else Emulator(sys.argv[5], int(sys.argv[6])))
inconclusive = None
try:
    if mode == "load":
        load()
    elif mode == "resets":
        at_random()
    else:
        import power_cuts
        slots = [int(os.environ[name], 16) for name in ("SLOT_A", "SLOT_B")]
        inconclusive = power_cuts.run(sys.modules[__name__], resets, slots)
finally:
    line.device.end()
panics = [l.decode("utf-8", "replace") for _, l in line.lines if re.match(rb"panic|exception: ", l)]
check("no program crashed", not panics, "\n".join(panics[:5]))
if inconclusive and not failed:
    print(f"{line.device.name}: {mode} tests ended, {inconclusive.text}", flush=True)
    os._exit(inconclusive.status)
print(f"{line.device.name}: {mode} tests done, {'FAILED' if failed else 'all passed'}", flush=True)
os._exit(1 if failed else 0)
