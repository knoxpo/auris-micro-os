"""Talks to the shell of examples/esp32/shell-test: with the real `auris` command, in frames, and as somebody
types in any terminal. Then with the real command to examples/esp32/apps. shell_test.sh starts it. Arguments:
`auris`, the flash images of both, and then either the port of the board, or the emulator, the size of the
profile, and an image that starts on trial or nothing.
It ends by itself after LIMIT seconds, whatever the device does."""
import json, os, pty, random, re, select, signal, subprocess, sys, tempfile, threading, time, tty

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import qemu, serial_port
from frames import decode, encode

OPEN, LIST, RUN = 16, 17, 18
OPENED, COMMAND, OUTPUT, ENDED, REFUSED, STARTED = 144, 145, 146, 147, 148, 150
NAMES = ["crashes", "help", "priority", "restart", "threads", "uptime", "version"]
SESSION = b"\x11\x22\x33\x44"
# Those of the program.
OWN = ["count", "fail", "repeat", "wait"]
LIMIT = 20 * 60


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


def used_stack(what, text, thread):
    """Checks that a quarter of the stack was never used."""
    if row := threads(text).get(thread):
        used, size = (int(row[n].replace(",", "")) for n in (5, 6))
        check(f"{what}, the shell used {used} of {size} bytes of stack, and a quarter is left", used <= size * 3 / 4)
    else:
        check(f"{what}, the stack of the shell", False, text)


def own_commands():
    """Those of the program `shell-test`, which is a single app."""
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
auris, image, apps, *rest = sys.argv[1:]
if len(rest) > 2 and rest[2]:
    on_trial(rest[0], rest[2], int(rest[1]))
    everything = b""


def start_with(image):
    return Board(rest[0], image) if len(rest) == 1 else Emulator(rest[0], image, int(rest[1]))


def ended():
    """Takes the device away, and looks at what it left."""
    kept = device.end()
    if kept is None:
        print("skip  nothing behind the profile was written: only the emulator shows that")
    else:
        check("nothing behind the profile was written", kept)


device = start_with(image)
try:
    device.open(reset=True)
    start = listen(120, lambda data: b"running for 3000 ms\n" in data)
    check("the program runs", b"running for 3000 ms\n" in start, start)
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
        (b"threads\r", b" of 4,096\r\nshell-test> "),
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
    good = person.types(b"thr\t\r", b" of 4,096\r\n")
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
finally:
    ended()
device = start_with(apps)
try:
    two_apps()
finally:
    ended()
print(f"{device.name}: shell tests done, {'FAILED' if failed else 'all passed'}")
sys.exit(1 if failed else 0)
