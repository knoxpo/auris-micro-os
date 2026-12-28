"""Talks to the shell of examples/esp32/shell-test, in frames and as somebody types. shell_test.sh starts it.
Arguments: the port of the board, or the emulator, the flash image and the size of the profile."""
import os, random, re, select, signal, sys, tempfile, termios, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import qemu, serial_port
from frames import decode, encode

OPEN, LIST, RUN = 16, 17, 18
OPENED, COMMAND, OUTPUT, ENDED, REFUSED = 144, 145, 146, 147, 148
NAMES = ["help", "threads", "version"]
SESSION = b"\x11\x22\x33\x44"


class Board:
    name = "the ESP32"

    def __init__(self, port):
        self.fd = serial_port.open_port(port)
        serial_port.start(self.fd, True)

    def read(self, seconds):
        return serial_port.read(self.fd, seconds)

    def write(self, data):
        while data:
            try:
                data = data[os.write(self.fd, data):]
            except BlockingIOError:
                time.sleep(0.0005)

    def end(self):
        """Nobody has looked at the rest of flash."""
        return None


class Emulator:
    name = "emulator, not hardware"

    def __init__(self, program, image, size):
        self.folder, self.size = tempfile.TemporaryDirectory(), size
        with open(image, "rb") as f:
            self.flash = qemu.flash_file(self.folder.name, f.read(), size)
        self.chip = qemu.start(program, self.folder.name, sleep=True)

    def read(self, seconds):
        out = self.chip.stdout.fileno()
        return os.read(out, 4096) if select.select([out], [], [], seconds)[0] else b""

    def write(self, data):
        for at in range(0, len(data), 256):
            os.write(self.chip.stdin.fileno(), data[at:at + 256])

    def end(self):
        self.chip.kill()
        self.chip.wait()
        return qemu.kept_outside(self.flash, self.size)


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
    """All replies to this request. The last one is no output."""
    device.write(encode(kind, number, message))
    mine = lambda data: [m for m in messages(data) if m[1] == number and m[0] >= OPENED]
    return mine(listen(seconds, lambda data: any(m[0] != OUTPUT for m in mine(data))))


def run(number, line):
    """The output of a command, and whether nothing of it is missing."""
    *parts, end = ask(RUN, number, SESSION + line.encode()) or [(None, 0, b"")]
    text, whole = b"", all(part[0] == OUTPUT for part in parts)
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


signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
real = len(sys.argv) == 2
device = Board(sys.argv[1]) if real else Emulator(sys.argv[1], sys.argv[2], int(sys.argv[3]))
try:
    start = listen(120, lambda data: b"running for 3000 ms\n" in data)
    check("the program runs", b"running for 3000 ms\n" in start, start)
    ends = start.count(b"another thread reads the cable already, so this one ends\n")
    check("a second thread does not get the cable, and says so", ends == 1, start)
    check("without Enter there is no prompt, and no frame", b"shell-test>" not in start and b"\0" not in start, start)

    # Its number is 1, and nothing was opened yet.
    refused = ask(RUN, 1, SESSION + b"help")
    check("without a session nothing runs", refused == [(REFUSED, 1, b"\1")], refused)
    opened = ask(OPEN, 2, SESSION)
    expected = SESSION + bytes([0, 0, 0, 0, 1, 0]) + b"\0\3shell-test"
    check("a session opens, and says name, version and state", opened == [(OPENED, 2, expected)], opened)
    names = []
    for number in range(3):
        for reply in ask(LIST, 3, bytes([number])):
            names.append(reply[2][3:3 + reply[2][1]].decode())
    check("it lists its commands", names == NAMES, names)
    text, whole = run(4, "help")
    check("help", whole and [line.split()[0] for line in text.splitlines()] == NAMES, text)
    text, whole = run(5, "version")
    check("version", whole and text == "shell-test 0.0.1, confirmed\n", text)
    text, whole = run(6, "threads")
    rows = {m[1]: m for m in re.finditer(r"^ *\d+  (\S.*?) +(\d+)  (\w+) +([\d,]+) of ([\d,]+)$", text, re.M)}
    good = whole and {"console", "text"} <= rows.keys() and "second" not in rows
    good = good and rows["console"][3] == "running" and rows["text"][3] == "ready"
    check("threads", good, text)
    again = ask(RUN, 6, SESSION + b"threads")
    check("the same number again runs nothing", [m[0] for m in again] == [ENDED], again)
    late = ask(RUN, 5, SESSION + b"version")
    check("an earlier number runs nothing", late == [(REFUSED, 5, b"\2")], late)
    wrong = ask(RUN, 7, SESSION + b"thread") + ask(RUN, 7, SESSION + b"help me")
    check("a line that is not exact runs nothing", wrong == [(REFUSED, 7, b"\3"), (REFUSED, 7, b"\4")], wrong)

    whole_frame = encode(RUN, 7, SESSION + b"help")
    for cut in (1, 5, len(whole_frame) - 1):
        device.write(whole_frame[:cut])
        pause(1600)
        good, out = typed(b"\r", b"\r\nshell-test> ")
        check(f"a frame that is cut after {cut} bytes does not swallow the prompt", good, out)
        # The next frame closes the prompt.
        ask(LIST, 7, b"\0")
    device.write(whole_frame[:9])
    text, whole = run(8, "version")
    check("right behind a cut frame, the next one counts", whole, text)

    # What the program prints can get into any line here, so each command has some tries.
    typed(b"\r", b"shell-test> ")
    for keys, expected in [
        (b"version\r", b"version\r\nshell-test 0.0.1, confirmed\r\nshell-test> "),
        (b"vex\x08rsion\r\n", b"shell-test 0.0.1, confirmed\r\nshell-test> "),
        (b"thread\r", b"there is no such command. Type help to see them\r\nshell-test> "),
        (b"threads\r", b" of 4,096\r\nshell-test> "),
        (b"help\r", b"if it is on trial\r\nshell-test> "),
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
    text, whole = run(9, "threads")
    check("and the shell still works", whole, text)
    if match := re.search(r"console .* ([\d,]+) of ([\d,]+)$", text, re.M):
        used, size = (int(n.replace(",", "")) for n in match.groups())
        check(f"the shell used {used} of {size} bytes of stack, and a quarter is left", used <= size * 3 / 4)
    else:
        check("the stack of the shell", False, text)
    after = listen(60, lambda data: data.count(b"shell test: running for") > 5)
    check("the program still prints", after.count(b"shell test: running for") > 5, after)
    # From the bootloader. The board can have been in the middle of something before the first one.
    starts = everything.count(b"Auris bootloader ")
    check("nothing crashed or restarted", starts <= 1 and not re.search(rb"panic|exception: ", everything), everything[-3000:])
finally:
    kept = device.end()
if kept is None:
    print("skip  nothing behind the profile was written: only the emulator shows that")
else:
    check("nothing behind the profile was written", kept)
print(f"{device.name}: shell tests done, {'FAILED' if failed else 'all passed'}")
sys.exit(1 if failed else 0)
