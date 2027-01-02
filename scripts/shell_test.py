"""Talks to the shell of examples/esp32/shell-test: with the real `auris` command, in frames, and as somebody
types in any terminal. Then to a release of it, whose shell runs only what is signed, and with the real command to
examples/esp32/apps. At last, `auris time set` with a release. shell_test.sh starts it. Arguments: all, or time,
tasks, power, settings or files for only that part, `auris`, the folder with the programs and keys, and then
either the port of the board, or the emulator, the size of the profile, and an image that starts on trial or
nothing.
It ends by itself after LIMIT seconds, whatever the device does."""
import hashlib, json, os, pty, random, re, select, signal, subprocess, sys, tempfile, threading, time, tty

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import p256, qemu, serial_port
from frames import decode, encode

OPEN, LIST, RUN, SIGN_IN, SIGNED_RUN = 16, 17, 18, 19, 20
# A time without a signature, which only a development build takes.
PLAIN_TIME = 48
OPENED, COMMAND, OUTPUT, ENDED, REFUSED, SIGNED_IN, STARTED, LOCKED = 144, 145, 146, 147, 148, 149, 150, 151
NAMES = ["crashes", "help", "power", "priority", "restart", "threads", "uptime", "version"]
SESSION = b"\x11\x22\x33\x44"
# Those of the program.
OWN = ["count", "fail", "pins", "repeat", "wait"]
LIMIT = 30 * 60


class Line:
    """The port, for the tests that do not use `auris`. Closed while `auris` has it."""
    fd = None
    # `auris` has the port.
    is_lent = False

    def open(self, reset=False):
        self.free()
        self.fd = serial_port.open_port(self.port)
        if self.has_reset:
            serial_port.start(self.fd, reset)

    def close(self):
        if self.fd is not None:
            os.close(self.fd)
            self.fd = None

    def read(self, seconds):
        return serial_port.read(self.fd, seconds)

    def write(self, data):
        while data:
            try:
                data = data[os.write(self.fd, data):]
            except BlockingIOError:
                time.sleep(0.0005)


class Board(Line):
    name = "the ESP32"
    has_reset = True

    def __init__(self, port, image):
        self.port = port
        # In a group of its own, so that the end of this script ends all of it.
        self.flash = subprocess.Popen(["scripts/flash.sh", "0", image], start_new_session=True)
        try:
            if self.flash.wait() != 0:
                sys.exit("FAILED: the board was not written")
        except BaseException:
            self.end()
            raise

    def free(self):
        pass

    def end(self):
        """Nobody has looked at the rest of flash."""
        self.close()
        if self.flash.poll() is None:
            os.killpg(self.flash.pid, signal.SIGTERM)
        return None


class Emulator(Line):
    """A pseudo terminal in place of the port."""
    name = "emulator, not hardware"
    has_reset = False

    def __init__(self, program, image, size):
        self.folder, self.size = tempfile.TemporaryDirectory(), size
        with open(image, "rb") as f:
            self.flash = qemu.flash_file(self.folder.name, f.read(), size)
        self.inside, self.outside = os.openpty()
        tty.setraw(self.outside)
        self.port = os.ttyname(self.outside)
        self.chip = qemu.start(program, self.folder.name, sleep=True)
        for source, target in [(self.chip.stdout.fileno(), self.inside), (self.inside, self.chip.stdin.fileno())]:
            threading.Thread(target=self.carry, args=(source, target), daemon=True).start()

    def carry(self, source, target):
        try:
            while data := os.read(source, 256):
                # Nobody reads while the port is closed, and then a full line must not stop the device.
                wait = 0 if self.fd is None and not self.is_lent else 1
                if target != self.inside or select.select([], [target], [], wait)[1]:
                    os.write(target, data)
        except OSError:
            pass

    def free(self):
        """`auris` keeps the port for itself until everybody has closed it, and `outside` never does."""
        import fcntl
        import termios
        fcntl.ioctl(self.outside, termios.TIOCNXCL)

    def end(self):
        self.close()
        self.chip.kill()
        self.chip.wait()
        return qemu.kept_outside(self.flash, self.size)


def auris_command(*args):
    """The command and its environment."""
    device.close()
    device.free()
    device.is_lent = True
    # Without `lsof`, which would find this script at the end of the emulator.
    path = "" if isinstance(device, Emulator) else os.environ["PATH"]
    env = {**os.environ, "PATH": path, "TERM": "xterm-256color"}
    for name in ("CI", "AURIS_NO_INPUT", "NO_COLOR"):
        env.pop(name, None)
    return [auris, "shell", *args, "--port", device.port], env


def shell(*args):
    """Exit code and output of `auris shell` with this command and these options."""
    command, env = auris_command(*args)
    done = subprocess.run(command, env=env, capture_output=True, text=True, errors="replace", timeout=400,
                          stdin=subprocess.DEVNULL)
    device.is_lent = False
    return done.returncode, done.stdout, done.stderr


def ends(what, line, code, text, *options):
    """Runs a command, and compares its end."""
    status, out, err = shell(line, *options)
    call = " ".join([f'"{line}"', *options])
    check(f"auris shell {call}: {what or text.strip()}", status == code and text in out + err, (status, out, err))
    return out


class Person:
    """`auris shell` in a terminal, with somebody who types."""

    def __init__(self, *options):
        command, env = auris_command(*options)
        self.process, self.fd = pty.fork()
        if self.process == 0:
            os.execve(command[0], command, env)
        import fcntl, struct, termios
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 100, 0, 0))
        self.seen = b""

    def types(self, keys, expected, seconds=60):
        """Whether this text comes after the keys. Colours do not count."""
        start = len(self.seen)
        os.write(self.fd, keys)
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            if expected in self.text(start):
                return True
            if select.select([self.fd], [], [], 0.1)[0]:
                try:
                    self.seen += os.read(self.fd, 4096)
                except OSError:
                    break
        return False

    def answers(self, keys, answer):
        """Whether a whole row has this text after the keys."""
        start = len(self.seen)
        row = re.compile(rb"(?:\n|\x1b\[J)" + re.escape(answer) + rb"\r\n")
        return self.types(keys, answer + b"\r\n") and row.search(self.text(start)) is not None

    def text(self, start=0):
        return re.sub(rb"\x1b\[[0-9;]*m", b"", self.seen[start:])

    def end(self):
        """The exit code after Ctrl-D, or nothing if it does not end."""
        self.types(b"\x04", b"\r\n", 10)
        device.is_lent = False
        end = time.monotonic() + 10
        while time.monotonic() < end:
            done, status = os.waitpid(self.process, os.WNOHANG)
            if done:
                return os.waitstatus_to_exitcode(status)
            time.sleep(0.05)
        os.kill(self.process, signal.SIGKILL)
        os.waitpid(self.process, 0)
        return None


everything = b""


def listen(seconds, enough=lambda data: False):
    """What arrives in this time, or until it is enough."""
    global everything
    data, end = b"", time.monotonic() + seconds
    while (left := end - time.monotonic()) > 0 and not enough(data):
        new = device.read(min(left, 0.05))
        data += new
        everything += new
    return data


def ms(data):
    """The time of the device that it printed last."""
    times = re.findall(rb"running for (\d+) ms\n", data)
    return int(times[-1]) if times else 0


def pause(time_of_device):
    """Waits for this many ms on the clock of the device, because the emulator can be much slower than this
    computer's."""
    until = ms(everything) + time_of_device
    return listen(120, lambda data: ms(data) >= until)


def messages(data):
    return [found for piece in data.split(b"\0") if (found := decode(piece))]


def ask(kind, number, message, seconds=60):
    """All replies to this request. The last one is its end."""
    device.write(encode(kind, number, message))
    mine = lambda data: [m for m in messages(data) if m[1] == number and m[0] >= OPENED]
    return mine(listen(seconds, lambda data: any(m[0] not in (OUTPUT, STARTED) for m in mine(data))))


def run(number, line):
    """The output of a command, and whether nothing of it is missing."""
    first, *parts, end = ask(RUN, number, SESSION + line.encode()) or [(None, 0, b"")] * 2
    text, whole = b"", first == (STARTED, number, b"") and all(part[0] == OUTPUT for part in parts)
    for part in parts:
        whole = whole and int.from_bytes(part[2][:2], "little") == len(text)
        text += part[2][2:]
    whole = whole and end[0] == ENDED and end[2] == len(text).to_bytes(2, "little") + b"\1"
    return text.decode("ascii", "replace"), whole


def typed(keys, expected, seconds=30):
    """Types this, and waits for a text on the screen. The program prints its lines in between, at any
    place, so those go away first."""
    device.write(keys)
    clean = lambda data: re.sub(rb"shell test: running for \d+ ms\n", b"", data)
    data = listen(seconds, lambda data: expected in clean(data))
    return expected in clean(data), data


failed = 0


def check(what, good, out=""):
    global failed
    failed += not good
    print(f"{'pass' if good else 'FAIL'}  {what}", flush=True)
    if not good:
        print(out, flush=True)


def out_of_time(*_):
    sys.exit(f"FAILED: stopped after {LIMIT // 60} minutes, before the tests were done")


def threads(text):
    """The rows of the command `threads`, by the name of the thread."""
    rows = re.finditer(r"^ *(\d+)  (\S.*?) +(\d+)  (\w+) +([\d,]+) of ([\d,]+)$", text, re.M)
    return {m[2]: m for m in rows}


def starts_again():
    """On a busy computer, the emulator can be silent for ten seconds after a restart."""
    device.open()
    return b"running for" in listen(120, lambda data: b"running for" in data)


def on_trial(program, image, size):
    """A version on trial refuses the restart, and one that has confirmed itself does not."""
    global device
    # The first start of a new program can take this computer seconds, and the trial does not wait.
    subprocess.run([auris, "--version"], capture_output=True, stdin=subprocess.DEVNULL)
    device = Emulator(program, image, size)
    try:
        starts_again()
        ends("it is refused while the version is on trial", "restart", 1, "still on trial")
        # The trial ends after five seconds of the device, which can take longer here.
        end, out = time.monotonic() + 120, ""
        while "confirmed" not in out and time.monotonic() < end:
            _, out, _ = shell("version")
            time.sleep(0.5)
        check("it has not restarted, and confirms itself", out == "shell-test 0.0.1, confirmed\n", out)
        ends("then it is allowed", "restart", 0, "the outputs are off, and the device restarts")
        check("the device starts again", starts_again())
        ends("and the same version is back", "version", 0, "shell-test 0.0.1, confirmed")
    finally:
        device.end()


def used_stack(what, text, thread, who="the shell"):
    """Checks that a quarter of the stack was never used."""
    if row := threads(text).get(thread):
        used, size = (int(row[n].replace(",", "")) for n in (5, 6))
        check(f"{what}, {who} used {used} of {size} bytes of stack, and a quarter is left", used <= size * 3 / 4)
    else:
        check(f"{what}, the stack of the shell", False, text)


def pins():
    """The command of the board module, with `examples/esp32/shell-test/boards/pins.toml`."""
    numbers = {"i2c0 sda": 21, "i2c0 scl": 22, "boot": 25, "light": 23, "battery": 35}
    out = ends("lists every pin of the board file", "pins", 0, "NAME")
    listed = {" ".join(row.split()[:-3]): int(row.split()[-3]) for row in out.splitlines()[1:] if "open drain" not in row}
    listed.update({" ".join(row.split()[:-4]): int(row.split()[-4]) for row in out.splitlines() if "open drain" in row})
    check("auris shell pins: the names and numbers of the board file", listed == numbers, out)
    for number in numbers.values():
        for wrong in (f"pins {number} high", f"pins {number} low", f"pins {number}"):
            ends("", wrong, 2, "does not take these arguments")
        ends("", f"pin {number} high", 2, "no such command")
    ends("nothing has changed", "pins", 0, out)
    # The emulator has no registers of the pins, so only a board shows how they are set up.
    if isinstance(device, Board):
        rows = {row.split()[0]: row.split()[-2:] for row in out.splitlines()[1:]}
        good = rows.get("boot") == ["input", "high"] and rows.get("light") == ["output", "low"]
        check("auris shell pins: the button is an input that pulls up, the light an output that is off", good, out)
        print(out)


def own_commands():
    """Those of the program `shell-test`, which is a single app."""
    pins()
    ends("", 'repeat "two words" 2 true', 0, "two words!\ntwo words!\n")
    ends("", "fail", 1, "this command never works")
    for wrong in ("repeat x 2", "repeat x 256 true", "repeat x 2 yes", "repeat two words 2 true"):
        ends("", wrong, 2, "does not take these arguments")
    status, out, err = shell("count 1000", "--timeout", "300", "--json")
    good = status == 0 and json.loads(out) == {
        "ok": True, "output": "\n".join(f"{line:099}" for line in range(1, 1001)), "missing_bytes": 0}
    check("auris shell \"count 1000\": all of 100,000 bytes arrive", good, (status, out[-300:], err[-300:]))
    # Longer than the 15 seconds in which `auris` asks a device that says nothing. `auris` has a real clock, and
    # that of the emulator can be much faster, and changes with what else runs here. Then the next one is longer.
    long = 25
    for _ in range(4):
        start = time.monotonic()
        status, out, err = shell(f"wait {long}", "--timeout", "300")
        took = time.monotonic() - start
        if status != 0 or took > 16:
            break
        long = min(int(long * 25 / took), 60_000)
    good = status == 0 and out == f"waited {long} s\n" and took > 16
    check(f'auris shell "wait {long}" --timeout 300: it waits, though nothing comes for {took:.0f} seconds', good,
          (status, out, err))
    ends("", f"wait {long}", 3, "did not end in 3 seconds", "--timeout", "3")
    end, status = time.monotonic() + 240, None
    while status != 0 and time.monotonic() < end:
        status, out, err = shell("uptime")
    check("once that command has ended, the next one runs", status == 0, (status, out, err))


def to_sign(key, locked, number, line=None):
    """What the owner of a shell signs, to sign in or to run a line. `locked` is the answer of the device."""
    session, address, chance, name = locked[:4], locked[11:17], locked[17:49], locked[49:]
    kind = b"\1" if line is None else b"\2"
    return b"".join([b"Auris shell, v1\n", kind, key.to_bytes(4, "little"), address, chance, session,
                     number.to_bytes(2, "little"), bytes([len(name)]), name, line or b""])


def voltages():
    """How many the program has read, and how many of them it did not get. The emulator has no ADC, so there it
    counts only how often something else had it."""
    found = re.findall(rb"shell test: (\d+) voltages, (\d+) refused, (\d+) failed\n", everything)
    if not found:
        return 0, 0
    read, refused, lost = (int(n) for n in found[-1])
    return read, refused + (0 if isinstance(device, Emulator) else lost)


def pretends(times):
    """Waits until the program has said this often that there is noise. That can come during another request."""
    listen(120, lambda _: everything.count(b"pretends to have noise\n") >= times)


def signed_release():
    """A shell that runs only what is signed, beside a thread that reads the ADC each millisecond."""
    global everything
    everything = b""
    key_id, key = p256.read_key(f"{work}/home/keys/shell-test-shell.key")
    foreign = p256.read_key(f"{work}/home/keys/foreign.key")[1]
    update_id, update = p256.read_key(f"{work}/home/keys/shell-test.key")
    # What this key has signed for an update. Nano has none, so there it is something else.
    if os.path.exists(f"{work}/release.ota"):
        with open(f"{work}/release.ota", "rb") as f:
            of_update = f.read()[8:72]
    else:
        of_update = p256.sign(key, b"no request to a shell")
    refused = lambda number, why: [(REFUSED, number, bytes([why]))]
    no_session, too_late, unknown, not_signed_in, wrong = 1, 2, 3, 5, 6
    number = 0

    def new(session):
        """Opens a session, and returns what the device says."""
        nonlocal number
        number += 1
        answer = ask(OPEN, number, session)
        return answer[0][2] if [m[0] for m in answer] == [LOCKED] else b""

    def frame(kind, line=None, key=key, key_id=key_id, signature=None):
        """The next request, signed for the session that is open."""
        nonlocal number
        number += 1
        signature = signature or p256.sign(key, to_sign(key_id, locked, number, line))
        more = key_id.to_bytes(4, "little") + signature if kind == SIGN_IN else signature + line
        return kind, number, locked[:4] + more

    def output(answer):
        return b"".join(m[2][2:] for m in answer if m[0] == OUTPUT)

    device.open(reset=True)
    start = listen(120, lambda data: ms(data) > 0)
    if isinstance(device, Emulator):
        # It has no noise source, and the program pretends that there is one only after 10 s.
        answer = ask(OPEN, 60_000, SESSION)
        check("release: without random numbers no session opens", answer == refused(60_000, 7), answer)
        pretends(1)
    else:
        start += listen(120, lambda data: ms(data) >= 3000)
    check("release: the program runs", b"running for" in start, start)
    good, out = typed(b"\r", b"shell-test>", 3)
    check("release: Enter opens no prompt", not good, out)

    locked = new(SESSION)
    good = locked[:4] == SESSION and locked[4:11] == bytes([0, 0, 0, 0, 1, 0, 0]) and locked[49:] == b"shell-test"
    check("release: a session says name and version, and wants a signature", good, locked)
    check("release: the same session once more has the same random bytes", new(SESSION) == locked, locked)
    first = ask(RUN, 100, SESSION + b"help") + ask(LIST, 101, b"\0")
    check("release: a command without a signature is refused, and nobody sees a list",
          first == refused(100, not_signed_in) + refused(101, not_signed_in), first)
    number = 101
    answer = ask(*frame(SIGNED_RUN, b"help"))
    check("release: a signed command is refused before somebody has signed in", answer == refused(number, not_signed_in), answer)

    # Each of these costs the device a second.
    good_one = frame(SIGN_IN)
    changed = good_one[2][:20] + bytes([good_one[2][20] ^ 1]) + good_one[2][21:]
    for what, request in [
        ("one bit is another one", (SIGN_IN, good_one[1], changed)),
        ("it is signed for another number", (SIGN_IN, good_one[1] + 1, good_one[2])),
        ("a foreign key has signed, with the right ID", frame(SIGN_IN, key=foreign)),
        ("the key for updates has signed", frame(SIGN_IN, key=update, key_id=update_id)),
        ("this key has signed an update", frame(SIGN_IN, signature=of_update)),
        ("it is all zeros", frame(SIGN_IN, signature=bytes(64))),
    ]:
        number = max(number, request[1])
        answer = ask(*request)
        check(f"release: nobody signs in if {what}", answer == refused(request[1], wrong), answer)

    recorded = [frame(SIGN_IN)]
    answer = ask(*recorded[0])
    check("release: the owner of the key signs in", [m[0] for m in answer] == [SIGNED_IN], answer)
    count = answer[0][2][0] if answer else 0
    check("release: there is a list now, with the commands of the program",
          count == len(NAMES + OWN) and [m[0] for m in ask(LIST, 101, b"\0")] == [COMMAND], count)
    recorded.append(frame(SIGNED_RUN, b"version"))
    begin = time.monotonic()
    answer = ask(*recorded[1])
    took = (time.monotonic() - begin) * 1000
    check(f"release: a signed command runs, in {took:.0f} ms", output(answer) == b"shell-test 0.0.1, confirmed\n", answer)
    answer = ask(*recorded[1])
    check("release: the same one again runs nothing", [m[0] for m in answer] == [ENDED], answer)
    priority = frame(SIGNED_RUN, b"priority 0 5")
    kind, of, message = priority
    for what, request in [
        ("its line has changed", (kind, of, message[:-1] + b"6")),
        ("a bit of its signature has changed", (kind, of, message[:30] + bytes([message[30] ^ 128]) + message[31:])),
        ("it has another number", (kind, of + 1, message)),
        ("a foreign key has signed it", frame(SIGNED_RUN, b"threads", key=foreign)),
        ("this key has signed an update", frame(SIGNED_RUN, b"threads", signature=of_update)),
    ]:
        number = max(number, request[1])
        answer = ask(*request)
        check(f"release: a command does not run if {what}", answer == refused(request[1], wrong), answer)
    other = (kind, of, b"\1\2\3\4" + message[4:])
    answer = ask(*other)
    check("release: or if it names another session", answer == refused(of, no_session), answer)
    answer = ask(*frame(SIGNED_RUN, b"thread"))
    check("release: an unknown command says so", answer == refused(number, unknown), answer)
    answer = ask(*recorded[1])
    check("release: a number from before runs nothing", answer == refused(recorded[1][1], too_late), answer)

    # Somebody has recorded it all, and sends it once more.
    locked = new(b"\5\6\7\x08")
    answer = [ask(*request) for request in recorded]
    check("release: what was recorded runs nothing in another session",
          answer == [refused(m[1], no_session) for m in recorded], answer)
    before = locked
    locked = new(SESSION)
    check("release: the same session number gets other random bytes later", locked[17:49] not in (before[17:49], b""), locked)
    answer = ask(*recorded[0]) + ask(*recorded[1])
    check("release: what was recorded runs nothing in a session with the same number",
          answer == refused(recorded[0][1], wrong) + refused(recorded[1][1], not_signed_in), answer)

    # Somebody has kept a signed command away from the device, and sends it when the owner is gone.
    locked = new(b"\5\6\7\x09")
    answer = ask(*frame(SIGN_IN))
    kept = frame(SIGNED_RUN, b"priority 0 5")
    check("release: somebody signs in for a command that does not arrive", [m[0] for m in answer] == [SIGNED_IN], answer)
    for _ in range(4):
        pause(15_500)
    answer = ask(*kept)
    check("release: a minute after its session was opened, that command runs nothing", answer == refused(kept[1], no_session),
          answer)

    # Each session takes random numbers while the other thread reads the ADC.
    start, chances = voltages(), set()
    for session in range(100):
        chances.add(new(session.to_bytes(4, "big"))[17:49])
    listen(2)
    read, lost = voltages()
    check("release: 100 sessions have 100 different random numbers", len(chances - {b""}) == 100, chances)
    what = "asked for {} voltages, and nothing else had the ADC. The emulator has none" if isinstance(device, Emulator) \
        else "read {} voltages, and lost none"
    check("release: meanwhile the other thread has " + what.format(read - start[0]), read > start[0] and lost == 0,
          (start, read, lost))

    noise = random.Random(1).randbytes(20_000)
    device.write(noise)
    quiet = pause(4000)
    check("release: 20,000 bytes of noise get no answer", not messages(quiet), messages(quiet))

    # The real command, which finds the key by the name of the program.
    ends("it signs in by itself, and signs", "version", 0, "shell-test 0.0.1, confirmed\n")
    ends("", "help", 0, "priority <thread> <1 to 30>")
    ends("", 'repeat "two words" 2 true', 0, "two words!\ntwo words!\n")
    ends("", "fail", 1, "this command never works")
    ends("", "rubbish", 2, "no such command")
    ends("", "wait 5", 0, "waited 5 s")
    takes = "the device does not take this key for its shell"
    ends("", "version", 1, takes, "--key", f"{work}/home/keys/foreign.key")
    ends("", "version", 1, takes, "--key", f"{work}/home/keys/shell-test.key")
    status, out, err = shell("count 100", "--timeout", "300", "--json")
    good = status == 0 and json.loads(out) == {
        "ok": True, "output": "\n".join(f"{line:099}" for line in range(1, 101)), "missing_bytes": 0}
    check("auris shell \"count 100\": all of 10,000 bytes arrive", good, (status, out[-300:], err[-300:]))
    person = Person()
    good = person.types(b"", b"shell-test 0.0.1, confirmed. Tab shows the commands, Ctrl-D ends")
    good = good and person.types(b"upt\t\r", b" s\r\n") and person.types(b"vers\t\r", b"0.0.1, confirmed\r\n")
    check("release: a person signs in once, and then types as always", good, person.seen)
    check("Ctrl-D ends it", person.end() == 0, person.seen)
    used_stack("release", ends("", "threads", 0, "console"), "console")
    ends("", "restart", 0, "the outputs are off, and the device restarts")
    check("the device starts again", starts_again())
    if isinstance(device, Emulator):
        pretends(2)
    locked = new(SESSION)
    answer = [ask(*request) for request in recorded]
    check("release: what was recorded runs nothing after a restart",
          answer == [refused(recorded[0][1], wrong), refused(recorded[1][1], not_signed_in)], answer)
    listen(2)
    check("release: still no voltage is lost", voltages()[0] > 0 and voltages()[1] == 0, voltages())
    panics = re.findall(rb"\n((?:panic in thread|exception: )[^\n]*)", everything)
    good = not panics and everything.count(b"Auris bootloader ") <= 2
    check("release: nothing crashed or restarted by itself", good, (panics, everything.count(b"Auris bootloader ")))


def without_shell():
    """A release that has none."""
    device.open(reset=True)
    start = listen(120, lambda data: ms(data) >= 1000)
    check("a release without a shell: the program runs", ms(start) >= 1000, start)
    answer = ask(OPEN, 1, SESSION, 5) + ask(RUN, 2, SESSION + b"version", 5)
    check("and nothing answers there", not answer, answer)
    ends("", "version", 3, "has no shell")


def with_log(is_release):
    """The shell and the log have a thread each, and share the cable."""
    global everything
    everything = b""
    name = "a release with a log" if is_release else "a log"
    device.open(reset=True)
    start = listen(120, lambda data: ms(data) > 0)
    check(f"{name}: the program runs", ms(start) > 0, start)
    if is_release and isinstance(device, Emulator):
        pretends(1)
    answer = ask(OPEN, 1, SESSION)
    check(f"{name}: the shell {'wants a signature' if is_release else 'is open'}",
          [m[0] for m in answer] == [LOCKED if is_release else OPENED], answer)
    out = ends(f"{name} beside it", "version", 0, "shell-test 0.0.1, confirmed\n")
    check(f"{name}: nothing of it is in the output of a command", out == "shell-test 0.0.1, confirmed\n", out)

    command, env = auris_command()
    command[1] = "monitor"
    done = subprocess.run([*command, "--no-reset", "--json", "--seconds", "20", "--log-texts", f"{work}/texts"], env=env,
                          capture_output=True, text=True, errors="replace", timeout=400, stdin=subprocess.DEVNULL)
    device.is_lent = False
    lines = [json.loads(line) for line in done.stdout.splitlines() if line.startswith("{")]
    texts = [line["log"]["text"] for line in lines if "text" in line.get("log", {})]
    times = [int(m[1]) for text in texts if (m := re.fullmatch(r"beside the shell for (\d+) ms", text))]
    check(f"{name}: auris monitor shows {len(times)} messages with their texts, in order",
          len(times) == len(texts) >= 3 and times == sorted(set(times)), done.stdout[-2000:] + done.stderr)
    check(f"{name}: and what the program prints", any("running for" in line.get("line", "") for line in lines), lines[:9])

    person = Person()
    good = person.types(b"", b"shell-test 0.0.1, confirmed.") and person.types(b"vers\t\r", b"0.0.1, confirmed\r\n")
    good = good and person.types(b"", b"running for") and person.types(b"", b"running for")
    check(f"{name}: a person types as always, and sees no frame of it",
          good and b"\0" not in person.seen and b"\xef\xbf\xbd" not in person.seen, person.seen)
    check("Ctrl-D ends it", person.end() == 0, person.seen)
    text = ends("", "threads", 0, "logs")
    used_stack(name, text, "console")
    panics = re.findall(rb"\n((?:panic in thread|exception: )[^\n]*)", everything)
    check(f"{name}: nothing crashed", not panics, panics)


def time_set(*args):
    """Exit code and output of `auris time set`."""
    command, env = auris_command(*args)
    command[1:2] = ["time", "set"]
    done = subprocess.run(command, env=env, capture_output=True, text=True, errors="replace", timeout=400,
                          stdin=subprocess.DEVNULL)
    device.is_lent = False
    return done.returncode, done.stdout, done.stderr


def signed_time():
    """A release with a clock takes the time from the owner of the key, once, and says how good it is."""
    global everything
    everything = b""
    now = lambda: int(time.time() * 1000)
    key_id, key = p256.read_key(f"{work}/home/keys/shell-test-shell.key")
    foreign = p256.read_key(f"{work}/home/keys/foreign.key")[1]
    refused = lambda number, why: [(REFUSED, number, bytes([why]))]
    no_session, too_late, arguments, not_signed_in, wrong = 1, 2, 4, 5, 6
    out_of_range = "the clock takes no time before 2026 or after 2099"

    def signed(number, line=None, key=key):
        message = p256.sign(key, to_sign(key_id, locked, number, line))
        if line is None:
            return SIGN_IN, number, locked[:4] + key_id.to_bytes(4, "little") + message
        return SIGNED_RUN, number, locked[:4] + message + line

    def output(answer):
        return b"".join(m[2][2:] for m in answer if m[0] == OUTPUT).decode(errors="replace")

    device.open(reset=True)
    start = listen(120, lambda data: ms(data) >= 3000)
    check("time: the release runs", ms(start) >= 3000, start)
    if isinstance(device, Emulator):
        pretends(1)
    check("time: it asks nobody for the time", not messages(everything), messages(everything))
    device.write(encode(PLAIN_TIME, 1, now().to_bytes(8, "little")))
    quiet = pause(2000)
    check("time: one without a signature gets no answer", not messages(quiet), messages(quiet))
    opened = ms(everything)
    locked = ask(OPEN, 2, SESSION)[0][2]
    line = f"time {now()}".encode()
    answer = ask(RUN, 3, SESSION + line) + ask(*signed(4, line))
    check("time: or before somebody has signed in", answer == refused(3, not_signed_in) + refused(4, not_signed_in), answer)
    check("time: the owner of the key signs in", [m[0] for m in ask(*signed(5))] == [SIGNED_IN])
    answer = ask(*signed(6, line, key=foreign))
    check("time: a foreign key sets nothing", answer == refused(6, wrong), answer)
    for number, millis in [(7, 0), (8, 1_767_225_599_999), (9, 4_102_444_800_000), (10, 2**64 - 1)]:
        answer = ask(*signed(number, f"time {millis}".encode()))
        check(f"time: {millis} is refused, and it says why",
              answer and answer[-1][0] == ENDED and out_of_range.encode() in answer[-1][2] and not output(answer), answer)
    answer = ask(*signed(11, b"time tomorrow"))
    check("time: what is no number is refused", answer == refused(11, arguments), answer)
    text = output(ask(*signed(12, b"power")))
    check("time: nothing of this has set the clock", "time       unknown" in text, text)

    # Somebody holds the command back for 12 seconds. The device cannot see that, but it counts the whole session.
    sent = now()
    kept = signed(13, f"time {sent}".encode())
    pause(12_000)
    answer = ask(*kept)
    late = now() - sent
    listen(1)
    took = ms(everything) - opened
    found = re.fullmatch(r"first: from 0 to (\d+), within (\d+) ms\n", output(answer))
    check("time: a signed one sets the clock", found and 0 <= int(found[1]) - sent < 5000, (sent, answer))
    within = int(found[2]) if found else 0
    check(f"time: it was held back for 12 s, and the device says that it can be {within} ms off",
          13_000 < within < 1000 + (took + 200) * 1.05 + 100, (took, answer))
    # The emulator does not keep pace with this computer.
    if not isinstance(device, Emulator):
        check(f"time: it was {late} ms late, which is less", late < within, (late, within))
    answer = ask(*kept)
    check("time: the same command again sets nothing", [m[0] for m in answer] == [ENDED], answer)
    ask(*signed(14, b"uptime"))
    answer = ask(*kept)
    check("time: nor does it behind another one", answer == refused(13, too_late), answer)

    status, out, err = time_set("--key", f"{work}/home/keys/foreign.key")
    check("auris time set, with a foreign key: refused", status == 1 and "does not take this key for its shell" in err,
          (status, out, err))
    status, out, err = time_set("--json")
    said = json.loads(out) if status == 0 else {}
    good = said.get("what") in ("corrected", "jumped") and abs(now() - said["now_ms"]) < said["within_ms"]
    check("auris time set: it finds the key, and corrects the time", good, (status, out, err))
    check(f"auris time set: within {said.get('within_ms')} ms", 1000 < said.get("within_ms", 0) < within, said)
    status, out, err = time_set()
    check("auris time set: once more, and the device keeps its time", status == 0 and "keeps it" in out, (status, out, err))
    out = ends("it shows who has set it", "power", 0, "UTC, set by a computer ")
    print("     " + out.strip().replace("\n", "\n     "))
    ends("", "time 1", 1, out_of_range)
    used_stack("time", ends("", "threads", 0, "console"), "console")

    device.open()
    before = locked
    locked = ask(OPEN, 15, SESSION)[0][2]
    check("time: the same session number gets other random bytes", locked[17:49] != before[17:49], locked)
    ask(*signed(16))
    answer = ask(*kept)
    check("time: what was recorded sets nothing in another session", answer == refused(13, wrong), answer)
    check("time: the log of the device names the source", b"the time is 20" in everything, everything[-2000:])
    panics = re.findall(rb"\n((?:panic in thread|exception: )[^\n]*)", everything)
    check("time: nothing crashed", not panics, panics)


def without_clock():
    # Or `pretends` would find the line of the program before.
    global everything
    everything = b""
    device.open(reset=True)
    start = listen(120, lambda data: ms(data) > 0)
    check("a release without a clock: the program runs", ms(start) > 0, start)
    if isinstance(device, Emulator):
        pretends(1)
    status, out, err = time_set()
    check("auris time set: it says that there is no clock", status == 1 and "has no clock" in err, (status, out, err))
    out = ends("the command is not there", "help", 0, "uptime")
    check("time is not in the list", not re.search("^time ", out, re.M), out)
    ends("", f"time {int(time.time() * 1000)}", 2, "no such command")


def clock_without_shell():
    global everything
    everything = b""
    device.open(reset=True)
    start = listen(120, lambda data: ms(data) > 0)
    check("a release with a clock and no shell: the program runs", ms(start) > 0, start)
    device.write(encode(PLAIN_TIME, 1, int(time.time() * 1000).to_bytes(8, "little")))
    quiet = pause(2000)
    check("it asks nobody for the time, and takes none", not messages(everything), messages(everything))
    status, out, err = time_set()
    check("auris time set: nobody answers", status == 3 and "no clock answers" in err, (status, out, err))


def two_apps():
    """The program `apps`."""
    global everything
    everything = b""
    device.open(reset=True)
    both = lambda data: b"\nlights: brightness 0 %\n" in data and b"\nheater: 20 degrees\n" in data
    start = listen(120, both)
    check("two apps: both print with their names", both(start), start)
    name = "example-esp32-apps"
    ends("", "version", 0, f"{name} 0.0.1, confirmed")
    ends("", "lights level 40", 0, "the lights are at 40 %\n")
    ends("", "heater level 25", 0, "the heater is at 25 degrees\n")
    device.open()
    changed = lambda data: b"\nlights: brightness 40 %\n" in data and b"\nheater: 25 degrees\n" in data
    heard = listen(60, changed)
    check("each has changed only its own", changed(heard), heard)
    ends("", "level 41", 0, "the lights are at 41 %\n", "--app", "lights")
    ends("", "level 26", 0, "the heater is at 26 degrees\n", "--app", "heater")
    ends("40 is good for the other app only", "heater level 40", 1, "the temperature is 5 to 30")
    ends("", "level 40", 2, "no such command")
    ends("", "off", 2, "that app has no such command", "--app", "heater")
    ends("no built-in command is there", "restart", 2, "that app has no such command", "--app", "lights")
    ends("", "level 1", 2, "has no app `fan`", "--app", "fan")
    out = ends("", "help", 0, "lights level <percent>")
    check("help lists all", all(part in out for part in ("lights off ", "heater level <degrees>", "crashes ")), out)
    out = ends("", "help heater", 0, "level <degrees>              Sets the temperature, 5 to 30\n")
    check("and only one app", out.count("\n") == 1, out)

    person = Person("--app", "lights")
    good = person.types(b"", b"Only the app lights. Tab shows the commands, Ctrl-D ends")
    check("auris shell --app lights: a person opens it", good, person.seen)
    good = person.types(b"\t", b"Switches the lights off") and person.types(b"le\t42\r", b"the lights are at 42 %")
    check("Tab lists and completes its commands, and Enter runs one", good, person.seen)
    good = person.types(b"", b"lights: brightness 42 %", 60) and person.types(b"", b"lights: brightness 42 %", 60)
    seen = person.text()
    check("it shows what this app prints", good, seen)
    check("and nothing of the other app or of the system", not re.search(b"heater|temperature|crashes", seen), seen)
    check("Ctrl-D ends it", person.end() == 0, person.seen)

    person = Person()
    good = person.types(b"heat\t27\r", b"the heater is at 27 degrees")
    good = good and person.types(b"", b"lights: ") and person.types(b"", b"heater: 27 degrees")
    check("auris shell: without the option, both are there", good, person.seen)
    person.end()
    used_stack("two apps", ends("", "threads", 0, "console"), "console")
    ends("", "restart", 0, "the outputs are off, and the device restarts")
    device.open()
    check("after a restart, both start again", both(listen(120, both)))
    panics = re.findall(rb"\n((?:panic in thread|exception: )[^\n]*)", everything)
    check("nothing crashed", not panics, panics)


signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
signal.signal(signal.SIGALRM, out_of_time)
signal.alarm(LIMIT)
which, auris, work, *rest = sys.argv[1:]
if which == "all" and len(rest) > 2 and rest[2]:
    on_trial(rest[0], rest[2], int(rest[1]))
    everything = b""


def start_with(image):
    if len(rest) == 1:
        return Board(rest[0], image)
    size = int(rest[1])
    # Its volume in flash is behind the system.
    with open(f"{work}/volumes") as f:
        if image in (f"{work}/files/all.img", f"{work}/tree/all.img") and "data" in f.read():
            size += 64 << 10
    return Emulator(rest[0], image, size)


def ended():
    """Takes the device away, and looks at what it left."""
    kept = device.end()
    if kept is None:
        print("skip  nothing behind the profile was written: only the emulator shows that")
    else:
        check("nothing behind the profile was written", kept)


def development_build():
    """The open shell, with commands of the program."""
    device.open(reset=True)
    start = listen(120, lambda data: ms(data) >= 3000)
    check("the program runs", ms(start) >= 3000, start)
    others = start.count(b"another thread reads the cable already, so this one ends\n")
    check("a second thread does not get the cable, and says so, at each start", others == start.count(b"Auris bootloader "), start)
    check("without Enter there is no prompt, and no frame", b"shell-test>" not in start and b"\0" not in start, start)

    # Its number is 1, and nothing was opened yet.
    refused = ask(RUN, 1, SESSION + b"help")
    check("without a session nothing runs", refused == [(REFUSED, 1, b"\1")], refused)
    opened = ask(OPEN, 2, SESSION)
    expected = SESSION + bytes([0, 0, 0, 0, 1, 0, 0, len(NAMES + OWN)]) + b"shell-test"
    check("a session opens, and says name, version and state", opened == [(OPENED, 2, expected)], opened)
    names, begin = [], time.monotonic()
    for number in range(len(NAMES + OWN)):
        for reply in ask(LIST, 3, bytes([number])):
            names.append(reply[2][3:3 + reply[2][1]].decode())
    took = (time.monotonic() - begin) / len(NAMES + OWN)
    check(f"it lists its commands, in {took * 1000:.0f} ms for each", names == NAMES + OWN, names)
    text, whole = run(4, "help")
    check("help", whole and [line.split()[0] for line in text.splitlines()] == NAMES + OWN, text)
    text, whole = run(5, "version")
    check("version", whole and text == "shell-test 0.0.1, confirmed\n", text)
    text, whole = run(6, "threads")
    rows = threads(text)
    good = whole and {"console", "text"} <= rows.keys() and "second" not in rows
    good = good and rows["console"][4] == "running" and rows["text"][4] == "ready"
    check("threads", good, text)
    again = ask(RUN, 6, SESSION + b"threads")
    check("the same number again runs nothing", [m[0] for m in again] == [ENDED], again)
    late = ask(RUN, 5, SESSION + b"version")
    check("an earlier number runs nothing", late == [(REFUSED, 5, b"\2")], late)
    wrong = ask(RUN, 7, SESSION + b"thread") + ask(RUN, 7, SESSION + b"help me")
    check("a line that is not exact runs nothing", wrong == [(REFUSED, 7, b"\3"), (REFUSED, 7, b"\4")], wrong)

    text, whole = run(10, "crashes")
    check("crashes, without the code that clears a screen", whole and "panic in \"" in text and "\x1b" not in text, text)
    # Only the record that this test has made itself. A board can hold others.
    check("the last crash is the one that was made", "made for this test  [2J" in text or device.has_reset, text)

    whole_frame = encode(RUN, 11, SESSION + b"help")
    for cut in (1, 5, len(whole_frame) - 1):
        device.write(whole_frame[:cut])
        pause(1600)
        good, out = typed(b"\r", b"\r\nshell-test> ")
        check(f"a frame that is cut after {cut} bytes does not swallow the prompt", good, out)
        # The next frame closes the prompt.
        ask(LIST, 11, b"\0")
    device.write(whole_frame[:9])
    text, whole = run(12, "version")
    check("right behind a cut frame, the next one counts", whole, text)

    # What the program prints can get into any line here, so each command has some tries.
    typed(b"\r", b"shell-test> ")
    for keys, expected in [
        (b"version\r", b"version\r\nshell-test 0.0.1, confirmed\r\nshell-test> "),
        (b"vex\x08rsion\r\n", b"shell-test 0.0.1, confirmed\r\nshell-test> "),
        (b"thread\r", b"there is no such command. Type help to see them\r\nshell-test> "),
        (b"threads\r", b" of 6,144\r\nshell-test> "),
        (b"help\r", b"and then how long it was\r\nshell-test> "),
        (b"repeat \"a b\" 2 false\r", b"a b\r\na b\r\nshell-test> "),
        (b"fail\r", b"this command never works\r\nshell-test> "),
        (b"threads\x03", b"threads^C\r\nshell-test> "),
    ]:
        good = any(typed(keys, expected, 15)[0] for _ in range(6))
        check(f"typed: {keys}", good, everything[-2000:])

    seed = int(os.environ.get("SEED") or random.randrange(1 << 32))
    noise = random.Random(seed)
    # Without Enter, which would open the prompt, and could run a line after that.
    data = bytes(b for b in noise.randbytes(20_000) if b not in b"\r\n")
    device.write(data)
    quiet = pause(4000)
    check(f"20,000 bytes of noise get no answer (SEED={seed})", not messages(quiet), messages(quiet))
    text, whole = run(13, "threads")
    check("and the shell still works", whole, text)
    used_stack("so far", text, "console")
    starts = everything.count(b"Auris bootloader ")

    # The real command, beside the same text.
    ends("", "version", 0, "shell-test 0.0.1, confirmed\n")
    ends("", "help", 0, "priority <thread> <1 to 30>")
    ends("", "crashes", 0, "panic in \"")
    ends("", "uptime", 0, " s\n")
    rows = threads(ends("", "threads", 0, "console"))
    text_thread, idle = rows["text"][1], rows["idle"][1]
    ends("", f"priority {text_thread} 1", 0, "text has priority 1 until the next restart")
    ends("", f"priority {rows['console'][1]} 9", 0, "console has priority 9 until")
    changed = threads(ends("it has changed", "threads", 0, "console"))
    check("the new priority is in force", changed["console"][3] == "9", changed)
    ends("a thread of the system is refused", f"priority {idle} 5", 1, "belongs to the system")
    ends("", "priority 31 5", 1, "there is no thread with this number")
    ends("", f"priority {text_thread} 31", 2, "does not take these arguments")
    ends("", "thread", 2, "no such command")
    status, out, _ = shell("uptime", "--json")
    check("auris shell \"uptime\" --json", status == 0 and json.loads(out)["ok"], out)

    own_commands()
    used_stack("with commands of the program", ends("", "threads", 0, "console"), "console")

    person = Person()
    good = person.types(b"", b"shell-test 0.0.1, confirmed. Tab shows the commands, Ctrl-D ends")
    check("a person opens it", good, person.seen)
    good = person.types(b"\t", b"Lists the threads, and how deep their stacks went")
    check("Tab lists the commands that the device has", good, person.seen)
    good = person.types(b"thr\t\r", b" of 6,144\r\n")
    check("Tab completes, and Enter runs", good, person.seen)
    good = person.types(b"half", b"shell test: running for") and person.types(b"", b"shell-test> half")
    check("text of the program goes above the line that is typed", good, person.seen)
    good = person.types(b"\x03", b"shell-test> half^C") and person.types(b"\x1b[A", b"shell-test> threads")
    check("Ctrl-C drops the line, and the history has the last one", good, person.seen)
    person.types(b"\x03", b"^C")
    check("Ctrl-D ends it", person.end() == 0, person.seen)

    ends("", "restart", 0, "the outputs are off, and the device restarts")
    check("the device starts again", starts_again())
    rows = threads(ends("it answers again, with the old priority", "threads", 0, "console"))
    check("a restart ends the changes", rows["console"][3] == "2", rows)
    device.open()
    old = ask(RUN, 14, SESSION + b"restart")
    check("after a restart, the old session runs nothing", old == [(REFUSED, 14, b"\1")], old)

    after = listen(60, lambda data: data.count(b"shell test: running for") > 5)
    check("the program still prints", after.count(b"shell test: running for") > 5, after)
    # The first start can end with the crash that was made. The board can have been in the middle of something
    # before that. Only at the start of a line is it a crash of now: `crashes` also shows older ones, further
    # inside a line.
    panics = re.findall(rb"\n((?:panic in thread|exception: )[^\n]*)", everything)
    good = starts <= 2 and all(b"made for this test" in panic for panic in panics)
    check("nothing else crashed or restarted", good, (starts, panics))


def inspect_tasks(*options):
    """Exit code and output of `auris inspect tasks`."""
    command, env = auris_command()
    command[1:2] = ["inspect", "tasks"]
    done = subprocess.run([*command, *options], env=env, capture_output=True, text=True, errors="replace",
                          timeout=400, stdin=subprocess.DEVNULL)
    device.is_lent = False
    return done.returncode, done.stdout, done.stderr


def times(text):
    """The processor time of each thread in milliseconds, by its name, and that since the start."""
    rows = re.finditer(r"^ *\d+  (\S.*?) +\d+  \w+ +(\d+)\.(\d{3}) s +[\d,]+ of [\d,]+$", text, re.M)
    since = re.search(r"^since the start: (\d+)\.(\d{3}) s$", text, re.M)
    return {m[1]: int(m[2] + m[3]) for m in rows}, int(since[1] + since[2]) if since else 0


def processor_times():
    """A program with the feature `task-times`. Its main thread never sleeps."""
    global everything
    everything = b""
    device.open(reset=True)
    start = listen(120, lambda data: ms(data) >= 3000)
    check("processor time: the program runs", ms(start) >= 3000, start)
    status, out, err = inspect_tasks()
    first, since = times(out)
    good = status == 0 and {"text", "console"} <= first.keys() and "task-times" not in err
    check("auris inspect tasks: the threads with their processor time", good, (status, out, err))
    time.sleep(3)
    status, out, err = inspect_tasks()
    second, later = times(out)
    spent = {name: second.get(name, 0) - first.get(name, 0) for name in first}
    passed = later - since
    # A row is read a little before the last line is, and not always by as much.
    check(f"the thread that never sleeps had {spent.get('text')} of {passed} ms, the shell {spent.get('console')} ms",
          passed >= 1000 and passed // 2 < spent.get("text", 0) <= passed + 100
          and spent.get("console", passed) < passed // 2,
          (first, second, out))
    used, size = (int(n.replace(",", "")) for n in re.search(r" console .* ([\d,]+) of ([\d,]+)$", out, re.M).groups())
    check(f"the shell used {used} of {size} bytes of stack, and a quarter is left", used <= size * 3 / 4)
    total = sum(second.values())
    check(f"all threads together had {total} of {later} ms", later // 2 < total <= later, out)


def processor_times_signed():
    """The same program as a release: only the owner of the key sees it."""
    global everything
    everything = b""
    device.open(reset=True)
    start = listen(120, lambda data: ms(data) > 0)
    check("processor time, release: the program runs", ms(start) > 0, start)
    if isinstance(device, Emulator):
        pretends(1)
    status, out, err = inspect_tasks("--key", f"{work}/home/keys/foreign.key")
    check("auris inspect tasks: a foreign key sees nothing", status == 1 and not times(out)[0], (status, out, err))
    device.open()
    nothing = ask(RUN, 90, SESSION + b"threads")
    check("without a signature, threads does not run", not [m for m in nothing if m[0] == OUTPUT], nothing)
    status, out, err = inspect_tasks()
    check("auris inspect tasks: the owner sees them", status == 0 and "text" in times(out)[0], (status, out, err))


def battery():
    """The program `power`. Nobody needs to connect a battery, so the board may find any voltage or none."""
    global everything
    everything = b""
    device.open(reset=True)
    printed = rb"\npower: battery, (?:no voltage: (\w+)|(\d+) mV, (?:not )?calibrated, (\w+))\r?\n"
    start = listen(120, lambda data: re.search(printed, data))
    check("battery: the program measures", re.search(printed, start), start)
    command, env = auris_command()
    command[1:2] = ["inspect", "power"]
    done = subprocess.run(command, env=env, capture_output=True, text=True, errors="replace", timeout=400,
                          stdin=subprocess.DEVNULL)
    device.is_lent = False
    out = done.stdout
    shown = re.search(r"^battery    (no voltage: \w+|\d+ mV, not calibrated), (\d+) s ago\nenough     (yes|no, .+)$", out, re.M)
    check("auris inspect power: the battery, and if it is enough", done.returncode == 0 and shown,
          (done.returncode, out, done.stderr))
    check("it was measured in the last seconds", shown and int(shown[2]) <= 10, out)
    check("and the sleep as before", out.startswith("sleep      never. auris.toml has no [services.sleep]\n"), out)
    if isinstance(device, Emulator):
        check("the emulator has no ADC, so there is no voltage and no yes",
              "no voltage: NoResult, " in out and "enough     no, without a voltage\n" in out, out)
    used_stack("battery", ends("", "threads", 0, "console"), "console")


def settings(has_updates):
    """Values that stay in flash, in a program without updates, and in one whose updates use the same place."""
    global everything
    everything = b""
    names = ["brightness", "offset", "night", "name"]
    device.open(reset=True)
    start = listen(120, lambda data: b"the brightness is " in data)
    check("settings: the program reads one", b"the brightness is " in start, start)
    # The board can have some from before.
    for name in names:
        ends("back to the default", f"unset {name}", 0, " (default)\n")
    defaults = """brightness           40 (default)
offset               -5 (default)
night                false (default)
name                 "Lamp" (default)
"""
    out = ends("the defaults", "settings", 0, "brightness")
    check("settings lists all of them, and nothing else", out == defaults, out)
    for line, shown in [("set brightness 60", "60\n"), ("set offset -32768", "-32768\n"), ("set night true", "true\n"),
                        ('set name "two words"', '"two words"\n'), ("get offset", "-32768\n")]:
        out = ends("", line, 0, shown.strip())
        check("and nothing else", out == shown, out)
    device.open()
    seen = listen(60, lambda data: b"the brightness is 60\n" in data.replace(b"\r", b""))
    check("the running program sees the new value", b"the brightness is 60" in seen, seen)
    for line, can_be in [("set brightness 256", "0 to 255"), ("set brightness bright", "0 to 255"),
                         ("set offset 32768", "-32768 to 32767"), ("set night 1", "true or false"),
                         ("set name 12345678901234567", "a text of up to 16 bytes")]:
        out = ends("", line, 1, "that is not possible, so nothing changed")
        check("it says what is possible", f"can be {can_be}\n" in out, out)
    for line in ("get epoch", "set epoch 9", "unset epoch", "set 65281 9", "get pairing", 'set "" 1'):
        ends("only the settings of the program can be reached", line, 1, "there is no such setting")
    for line in ("get", "set brightness", "set brightness 1 2", "unset", "settings all"):
        ends("", line, 2, "does not take these arguments")
    out = ends("", "threads", 0, "console")
    used_stack("settings", out, "console")
    used_stack("settings", out, "text", "the thread that reads one")
    ends("", "restart", 0, "the outputs are off, and the device restarts")
    check("the device starts again", starts_again())
    after = "brightness           60\noffset               -32768\nnight                true\nname                 \"two words\"\n"
    out = ends("after a restart, all values are there", "settings", 0, "brightness")
    check("as they were", out == after, out)
    device.open()
    listen(1)
    if has_updates:
        again = everything.rpartition(b"Auris bootloader ")[2]
        check("the update says nothing about lost settings", b"the settings " not in again, again)
        # If the shell had lost the epoch, the update would have written it a second time.
        if isinstance(device, Emulator):
            with open(device.flash, "rb") as f:
                written = f.read().count(hashlib.sha256(b"shell-test").digest()[:4] + (3).to_bytes(4, "little"))
            check("the security epoch was written once, and found again after the restart", written == 1, written)
    for name in names:
        ends("", f"unset {name}", 0, " (default)\n")
    out = ends("all defaults are back", "settings", 0, "brightness")
    check("and nothing else", out == defaults, out)
    check("nothing crashed", b"panic in thread" not in everything and b"exception: " not in everything, everything[-2000:])


def space(volume):
    """How much is free."""
    out = ends("", "space", 0, volume)
    return int(re.search(rf"^{volume} +(\d+) of \d+ bytes are free$", out, re.M)[1])


def listed(folder):
    """The names in a folder, with the size of each file."""
    rows = [row.split(maxsplit=1) for row in ends("", f"ls {folder}", 0, "").splitlines()]
    return {name: size for size, name in rows}


def without_files(folder):
    """Removes what an earlier run left."""
    for name, size in listed(folder).items():
        if name not in ("big", "held"):
            if size == "folder":
                without_files(f"{folder}/{name}")
            ends("", f"rm {folder}/{name}", 0, "")


def files_in(volume, big):
    """Each command, and each mistake, in one volume."""
    without_files(volume)
    own = {"big": str(big), "held": "4"} if volume == "scratch" else {"big": str(big)}
    ends("", f'write {volume}/a.txt "two words"', 0, "")
    out = ends("shows what was written", f"cat {volume}/a.txt", 0, "two words\n")
    check("and nothing else", out == "two words\n", out)
    out = ends("", f"cat {volume}/big", 0, "....\n")
    check(f"{volume}: a large file is shown whole", out == ("." * 63 + "\n") * (big // 64), len(out))
    ends("", f"mkdir {volume}/docs", 0, "")
    ends("", f"cp {volume}/a.txt {volume}/docs/b.txt", 0, "")
    ends("", f"mv {volume}/a.txt {volume}/docs/a.txt", 0, "")
    check(f"{volume}: the folder has both", listed(f"{volume}/docs") == {"a.txt": "9", "b.txt": "9"})
    check(f"{volume}: and the volume only the folder", listed(volume) == {**own, "docs": "folder"})
    ends("", f"rm {volume}/docs", 1, "the folder is not empty")
    ends("", f"mkdir {volume}/docs", 1, "there is something with this name already")
    ends("", f"cat {volume}/docs", 1, "this is a folder where a file is needed")
    ends("", f"mv {volume}/docs {volume}/docs/c", 1, "A folder cannot be inside itself")
    for line in (f"cat {volume}/none", f"rm {volume}/none", f"mv {volume}/none {volume}/x", f"cp {volume}/none {volume}/x",
                 f"ls {volume}/none", f"write {volume}/none/x 1"):
        ends("", line, 1, "there is no such file or folder")
    long = "n" * 65
    for line in (f"write {volume}/{long} 1", f"mkdir {volume}/{long}"):
        ends("", line, 1, "a name has 1 to 64 bytes")
    ends("", f"write {volume}/{long[1:]} 1", 0, "")
    ends("", f"rm {volume}/{long[1:]}", 0, "")
    check(f"{volume}: no mistake left anything", listed(volume) == {**own, "docs": "folder"})
    # Until nothing fits any more.
    for copies in range(20):
        free = space(volume)
        status, out, err = shell(f"cp {volume}/big {volume}/fill{copies}")
        if status:
            break
    check(f"{volume}: full after {copies} copies", status == 1 and copies > 0 and "the volume is full" in out + err, (status, out, err))
    check(f"{volume}: and the last one left nothing", f"fill{copies}" not in listed(volume) and space(volume) == free)
    ends("", f"cp {volume}/big {volume}/docs/a.txt", 1, "the volume is full")
    ends("a file that could not be replaced is as before", f"cat {volume}/docs/a.txt", 0, "two words\n")
    for copy in range(copies):
        ends("", f"rm {volume}/fill{copy}", 0, "")


def files():
    """Files in a volume in RAM, and in Micro also in one in flash."""
    global everything
    everything = b""
    device.open(reset=True)
    start = listen(120, lambda data: b"the volumes are ready" in data)
    check("files: the program has mounted its volumes", b"the volumes are ready" in start, start)
    with open(f"{work}/volumes") as f:
        volumes = f.read().split()
    before = system_flash()
    for volume in volumes:
        files_in(volume, 64 * (24 if volume == "scratch" else 192))
    ends("nothing steers the terminal", "cat scratch/held", 0, "\\x1b[2J\n")
    ends("", "rm scratch/held", 1, "the program has this file open")
    if "data" in volumes:
        ends("", "cp data/docs/a.txt scratch/from-flash", 0, "")
        ends("", "cat scratch/from-flash", 0, "two words\n")
        ends("", "mv data/docs/a.txt scratch/x", 1, "this only works in one volume")
    else:
        ends("there is no place for it in flash", "ls data", 1, "the volume does not work")
    ends("", "ls spare", 1, "the program has not mounted this volume")
    ends("", "space", 0, "not mounted by the program")
    for path in ("settings", "settings/65281", "slot-a", "0x20000", "/", "/scratch/big", "..", "../scratch/big", "Scratch/big", '""'):
        ends("only volumes can be reached", f"cat {path}", 1, "a path begins with a volume")
        ends("", f"write {path} 1", 1, "a path begins with a volume")
    for path in ("scratch/../settings", "scratch/./big", "scratch//big"):
        ends("", f"cat {path}", 1, "a name has 1 to 64 bytes")
    for line in ("ls", "cat", "write scratch/x", "cp scratch/big", "mv scratch/big", "rm", "mkdir", "space all"):
        ends("", line, 2, "does not take these arguments")
    out = ends("", "threads", 0, "console")
    used_stack("files", out, "console")
    used_stack("files", out, "text", "the thread that mounts")
    ends("", "restart", 0, "the outputs are off, and the device restarts")
    check("the device starts again", starts_again())
    check("after a restart, the volume in RAM is new", set(listed("scratch")) == {"big", "held"})
    if "data" in volumes:
        ends("and the one in flash has its files", "cat data/docs/a.txt", 0, "two words\n")
        without_files("data")
    check("nothing else in flash has changed", system_flash() == before)
    check("nothing crashed", b"panic in thread" not in everything and b"exception: " not in everything, everything[-2000:])


def value(path):
    """What `cat` shows, without the end of the line."""
    return ends("", f"cat {path}", 0, "\n")[:-1]


def tree():
    """The tree of names, with the files of the volumes in it. Each value has to be that of another command."""
    global everything
    everything = b""
    device.open(reset=True)
    start = listen(120, lambda data: b"the volumes are ready" in data)
    check("tree: the program has mounted its volumes", b"the volumes are ready" in start, start)
    before = system_flash()
    check("the root", listed("/") == {"boot": "folder", "dev": "folder", "mnt": "folder", "proc": "folder", "sys": "folder"})
    check("/sys", listed("/sys") == {"reset": "value", "uptime": "value", "version": "value"})
    check("/boot", listed("/boot") == {"layout": "value", "slot": "value", "state": "value"})
    out = ends("", "version", 0, "shell-test ")
    version, state = value("/sys/version"), value("/boot/state")
    check("version and state are those of version", out == f"shell-test {version}, {state}\n", (out, version, state))
    check("the layout is the one that was built", value("/boot/layout") == os.path.basename(work))
    check("the slot", value("/boot/slot") == "a")
    value_of = lambda text: sum(int(n) * {"d": 86400, "h": 3600, "min": 60, "s": 1}[unit] for n, unit in re.findall(r"(\d+) (\w+)", text))
    first = value_of(ends("", "uptime", 0, " s\n"))
    now = value_of(value("/sys/uptime"))
    last = value_of(ends("", "uptime", 0, " s\n"))
    check("the uptime is between two of uptime", first <= now <= last, (first, now, last))
    rows = threads(ends("", "threads", 0, "console"))
    check("/proc has each thread", listed("/proc") == {row[1]: "folder" for row in rows.values()}, rows)
    for name, row in rows.items():
        folder = f"/proc/{row[1]}"
        # The thread that ends the trial of a version ends by itself a few seconds after the start.
        if name == "auris trial":
            limit = time.monotonic() + 120
            while name in threads(ends("", "threads", 0, "console")) and time.monotonic() < limit:
                time.sleep(1)
            ends("a thread that has ended is gone", f"cat {folder}/name", 1, "nothing has this name")
            check("also from the list", row[1] not in listed("/proc"))
            continue
        check(f"{folder} has the name, the priority and the stack of threads",
              value(f"{folder}/name") == name and value(f"{folder}/priority") == row[3]
              and value(f"{folder}/stack").endswith(f" of {row[6]}"), row)
        check(f"{folder}/state", value(f"{folder}/state") in ("running", "ready", "waiting"))
    check("the thread of the shell runs while it answers", value(f"/proc/{rows['console'][1]}/state") == "running")
    ends("", "stat /sys/uptime", 0, "value\n")
    ends("", "stat /proc", 0, "folder\n")
    devices()
    # Both names of a file.
    check("/mnt has all volumes", {"data", "scratch", "spare"} >= set(listed("/mnt")) >= {"scratch"})
    without_files("scratch")
    ends("", 'write /mnt/scratch/a.txt "two words"', 0, "")
    for path in ("scratch/a.txt", "/mnt/scratch/a.txt"):
        out = ends("", f"cat {path}", 0, "two words\n")
        check("and nothing else", out == "two words\n", out)
        ends("", f"stat {path}", 0, "file, 9 bytes\n")
    check("one folder by both names", listed("scratch") == listed("/mnt/scratch") and "a.txt" in listed("scratch"))
    ends("", "stat /mnt/scratch", 0, "folder\n")
    ends("", "cp /mnt/scratch/a.txt scratch/b.txt", 0, "")
    ends("", "rm /mnt/scratch/b.txt", 0, "")
    ends("", "rm scratch/a.txt", 0, "")
    ends("", "cat /mnt/scratch/a.txt", 1, "there is no such file or folder")
    ends("", "ls /mnt/spare", 1, "the program has not mounted this volume")
    # Nothing that nobody should see has a name, and nothing is changed.
    for path in ("/keys", "/settings", "/settings/65281", "/boot/0x20000", "/sys/key", "/dev/mem", "/proc/31", "/proc/00", "/mnt/other",
                 "/mnt/other/x", "/SYS"):
        ends("", f"cat {path}", 1, "nothing has this name")
    for path in ("/sys/", "//sys", "/sys/../boot/slot", "/mnt/scratch/../x"):
        ends("", f"cat {path}", 1, "a path is like /")
    for line in ("write /sys/uptime 1", "write /boot/slot b", "rm /proc/0", "cp scratch/big /sys/version", "mkdir /x", "write /mnt 1"):
        ends("", line, 1, "a path begins with a volume")
    ends("", "cat /sys", 1, "this is a folder")
    ends("", "ls /sys/uptime", 1, "this is no folder")
    for line in ("ls", "cat", "stat", "ls / /sys"):
        ends("", line, 2, "does not take these arguments")
    used_stack("tree", ends("", "threads", 0, "console"), "console")
    check("nothing else in flash has changed", system_flash() == before)
    moves(rows["console"][1])
    ends("", "restart", 0, "the outputs are off, and the device restarts")
    check("the device starts again", starts_again())
    # The emulator does not say why it started.
    if not isinstance(device, Emulator):
        check("the reason of the start", value("/sys/reset") in ("watchdog", "restart"), value("/sys/reset"))
    check("nothing crashed", b"panic in thread" not in everything and b"exception: " not in everything, everything[-2000:])


# Those of `examples/esp32/shell-test/boards/pins.toml`: driver, class and pin.
DEVICES = {"boot": ("auris-gpio-button", "not known", 25), "light": ("auris-gpio-led", "light.v1", 23),
           "battery": ("auris-adc-voltage", "not known", 35)}


def devices():
    """Each device of the board file, by its name and by its pin."""
    check("/dev has each device of the board file, and no other", listed("/dev") == {**dict.fromkeys(DEVICES, "folder"), "gpio": "folder"})
    check("/dev/gpio has their pins, and no other", listed("/dev/gpio") == {str(pin): "link" for _, _, pin in DEVICES.values()})
    for name, (driver, kind, pin) in DEVICES.items():
        for folder in (f"/dev/{name}", f"/dev/gpio/{pin}"):
            check(f"{folder} is this device", [value(f"{folder}/{one}") for one in ("driver", "class", "pins")] == [driver, kind, f"GPIO{pin}"])
            ends("", f"stat {folder}", 0, "folder\n")
    for path in ("/dev/fan", "/dev/gpio/26", "/dev/gpio/21", "/dev/gpio/023", "/dev/light/state", "/dev/i2c0"):
        ends("", f"cat {path}", 1, "nothing has this name")


def moves(thread):
    """`cd` and `pwd`, which only the computer knows. The thread is that of the shell."""
    person = Person()
    good = person.types(b"", b"Ctrl-D ends") and person.types(b"cd sys\r", b"shell-test /sys> ")
    check("a person goes to a folder", good, person.seen)
    good = person.types(b"cat ver\t", b"/sys> cat version") and person.answers(b"\r", b"0.0.1")
    check("Tab completes a name there, and the command gets its whole path", good, person.seen)
    good = person.types(b"cd nowhere\r", b"nothing has this name") and person.types(b"pwd\r", b"> pwd\r\n/sys\r\n")
    check("a folder that is not there changes nothing", good, person.seen)
    good = person.types(b"cd /mnt/scratch\r", b"shell-test /mnt/scratch> ")
    good = good and person.types(b"write a.txt ../b\r", b"> write a.txt ../b\r\n") and person.answers(b"cat a.txt\r", b"../b")
    check("a file there gets its text unchanged", good, person.seen)
    good = person.types(b"rm a.txt\r", b"> rm a.txt\r\n") and person.types(b"cat a.txt\r", b"there is no such file or folder")
    check("and can be removed", good, person.seen)
    good = person.types(f"cd /proc/{thread}\r".encode(), f"shell-test /proc/{thread}> ".encode()) and person.answers(b"cat name\r", b"console")
    check("the folder of a thread", good, person.seen)
    good = person.types(b"restart\r", b"the volumes are ready", 120) and person.types(b"pwd\r", b"shell-test> pwd\r\n/\r\n")
    check("after a restart, the folder is the root", good, person.seen)
    check("Ctrl-D ends it", person.end() == 0, person.seen)


def tree_signed():
    """The same in a release: only the owner of the key can look."""
    global everything
    everything = b""
    device.open(reset=True)
    start = listen(120, lambda data: ms(data) > 0)
    check("tree, release: the program runs", ms(start) > 0, start)
    if isinstance(device, Emulator):
        pretends(1)
    nothing = ask(RUN, 90, SESSION + b"cat /sys/version")
    check("without a signature, cat does not run", not [m for m in nothing if m[0] == OUTPUT], nothing)
    ends("the owner sees it", "cat /sys/version", 0, "0.0.1\n")
    ends("", "ls /", 0, "folder proc\n")
    # The tree has the pins of the command `pins`, and looking changes none of them.
    before = ends("", "pins", 0, "NAME")
    devices()
    check("the command pins shows the same pins for the devices", all(re.search(rf"^{name} +{pin} ", before, re.M) for name, (_, _, pin) in DEVICES.items()), before)
    person = Person()
    good = person.types(b"", b"Ctrl-D ends") and person.types(b"cd /dev/light\r", b"shell-test /dev/light> ")
    good = good and person.types(b"cat dr\t", b"> cat driver") and person.answers(b"\r", b"auris-gpio-led")
    check("release: the whole path is signed", good, person.seen)
    check("Ctrl-D ends it", person.end() == 0, person.seen)
    ends("no pin has changed", "pins", 0, before)
    ends("without volumes there are no files", "cat scratch/big", 1, "a path is like /")
    used_stack("tree, release", ends("", "threads", 0, "console"), "console")


def system_flash():
    """All of flash but the volumes. Only the emulator shows it."""
    if isinstance(device, Emulator):
        with open(device.flash, "rb") as f:
            return f.read(int(rest[1]))


TESTS = [("test", development_build), ("release", signed_release), ("off", without_shell), ("apps", two_apps),
         ("log", lambda: with_log(False)), ("log-release", lambda: with_log(True))]
TIME_TESTS = [("clock", signed_time), ("signed", without_clock), ("clock-off", clock_without_shell)]
POWER_TESTS = [("power", battery)]
# Nano has no updates.
SETTINGS_TESTS = [("settings", lambda: settings(False)), ("settings-updates", lambda: settings(True))]
SETTINGS_TESTS = [test for test in SETTINGS_TESTS if os.path.exists(f"{work}/{test[0]}")]
FILES_TESTS = [("files", files)]
TREE_TESTS = [("tree", tree), ("tree-signed", tree_signed)]
TASK_TESTS = [("times", processor_times), ("times-signed", processor_times_signed)]
for image, test in {"all": TESTS + TIME_TESTS + TASK_TESTS + POWER_TESTS + SETTINGS_TESTS + FILES_TESTS + TREE_TESTS, "time": TIME_TESTS, "tasks": TASK_TESTS,
                    "power": POWER_TESTS, "settings": SETTINGS_TESTS, "files": FILES_TESTS, "tree": TREE_TESTS}[which]:
    device = start_with(f"{work}/{image}/all.img")
    try:
        test()
    finally:
        ended()
print(f"{device.name}: shell tests done, {'FAILED' if failed else 'all passed'}")
sys.exit(1 if failed else 0)
