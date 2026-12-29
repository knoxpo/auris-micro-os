"""Brings updates to a device that runs version 0.0.1 of update-test, with the `auris` command.
update_test.sh starts it. Arguments: auris, folder with the releases, and then either the port of the
board, or the emulator and the size of the profile."""
import json, os, re, signal, subprocess, sys, tempfile, termios, threading, time, tty

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import qemu, serial_port
from frames import decode, encode

auris, work = sys.argv[1:3]
HELLO, STATUS = 1, 129


class Board:
    """The real one. Only `auris` ever opens its port."""
    name = "the ESP32"

    def __init__(self, port):
        self.port = port
        self.reset_option = []

    def restart(self):
        run("monitor", "--seconds", "1")

    def write_first(self):
        """The first version once more, as somebody with a cable can write it. The settings stay."""
        subprocess.run(["scripts/flash.sh", "0", f"{work}/0.0.1/all.img"], check=True, stdout=subprocess.DEVNULL)

    def wait_for(self, sent):
        # One KiB takes 98 to 154 ms, and 111 on average. The check of the offer takes 1.2 s, and the
        # program says no for 1.5 s. So this stops between 64 and 100 KiB.
        time.sleep(3.7 + sent / 9216)

    def free(self):
        pass

    def held_back(self, seconds):
        """Whether the restart waited for ten seconds. Without that, the rest of the transfer, the
        restart and the trial take at most 16 s."""
        return seconds > 20

    def had_a_minute(self, program, seconds):
        """From the start of the update."""
        return seconds > 60

    def end(self):
        """Nobody has looked at the rest of flash."""
        return None


class Emulator:
    """A pseudo terminal in place of the port. It has no reset line, so a restart turns the emulator
    off and on again.

    It needs ten times as long as the ESP32 for a signature check, 1.7 seconds on a free computer, and more on
    a busy one. After four seconds, `auris` asks again, and each time costs another check. The device was still
    busy with those when the next command asked who is there, and got no answer in its six seconds. So before
    each command, this waits until nothing is left to do, and until the emulator is quick enough."""
    name = "emulator, not hardware"
    # Seconds of the device in one second here. On a free computer they are eight, because the program is always
    # busy and does easy work. With two, a start and a check take four times as long as there, and `auris` can
    # stop to wait for a new version.
    QUICK = 2
    # For all waits for a free computer together. Then the test goes on, and may fail.
    PATIENCE = 600

    def __init__(self, program, size):
        self.program, self.size = program, size
        self.folder = tempfile.TemporaryDirectory()
        with open(f"{work}/0.0.1/all.img", "rb") as f:
            self.flash = qemu.flash_file(self.folder.name, f.read(), size)
        self.line, self.other_end = os.openpty()
        tty.setraw(self.other_end)
        self.port = os.ttyname(self.other_end)
        self.reset_option = ["--no-reset"]
        self.chip = qemu.start(program, self.folder.name, sleep=True)
        self.log = open(f"{work}/emulator.log", "wb", buffering=0)
        self.sent = self.asked = 0
        self.patience = self.PATIENCE
        self.answered, self.lines = None, 0
        threading.Thread(target=self.from_chip, daemon=True).start()
        threading.Thread(target=self.to_chip, daemon=True).start()

    def from_chip(self):
        rest = b""
        while True:
            data = os.read(self.chip.stdout.fileno(), 4096)
            if data:
                self.log.write(data)
                *pieces, rest = (rest + data).split(b"\0")
                for piece in pieces:
                    if (found := decode(piece)) and found[0] == STATUS:
                        self.answered = found[1]
                # One byte, because what is longer can arrive in two pieces.
                self.lines += data.count(b"\n")
                os.write(self.line, data)
            else:
                time.sleep(0.01)

    def to_chip(self):
        while True:
            data = os.read(self.line, 256)
            self.sent += len(data)
            try:
                os.write(self.chip.stdin.fileno(), data)
            except BrokenPipeError:
                pass

    def write_first(self):
        self.chip.kill()
        self.chip.wait()
        with open(f"{work}/0.0.1/all.img", "rb") as image, open(self.flash, "r+b") as f:
            f.write(image.read())
        self.chip = qemu.start(self.program, self.folder.name, sleep=True)

    def restart(self):
        self.chip.kill()
        self.chip.wait()
        self.chip = qemu.start(self.program, self.folder.name, sleep=True)

    def wait_for(self, sent):
        end, self.sent = time.monotonic() + 120, 0
        while self.sent < sent and time.monotonic() < end:
            time.sleep(0.05)

    def free(self):
        """`auris` keeps the port for itself until everybody has closed it, and `other_end` never does. Then
        this waits until the device can answer."""
        import fcntl
        fcntl.ioctl(self.other_end, termios.TIOCNXCL)
        self.wait_until_idle()
        while (pace := self.pace()) < self.QUICK and self.patience > 0:
            if self.patience == self.PATIENCE:
                print(f"      the computer is busy, and the device gets {pace:.1f} of its seconds in one here. This waits",
                      flush=True)
            begin = time.monotonic()
            self.nobody_listens(5)
            self.wait_until_idle()
            self.patience -= time.monotonic() - begin

    def nobody_listens(self, seconds, enough=lambda: False):
        """Drops what the device prints. Otherwise a full line would stop it."""
        end = time.monotonic() + seconds
        while time.monotonic() < end and not enough():
            termios.tcflush(self.other_end, termios.TCIFLUSH)
            time.sleep(0.01)

    def wait_until_idle(self):
        """The device answers one request after the other. So with the answer to the last one, it has done all."""
        first, end = self.asked + 1, time.monotonic() + 300
        came = lambda number: self.answered is not None and number <= self.answered <= self.asked
        while not came(first) and time.monotonic() < end:
            # One that comes during a start gets lost.
            self.asked += 1
            os.write(self.chip.stdin.fileno(), encode(HELLO, self.asked))
            self.nobody_listens(5, lambda: came(first))
        self.nobody_listens(end - time.monotonic(), lambda: came(self.asked))

    def pace(self):
        """The program prints five lines in each second of the device."""
        begin, before = time.monotonic(), self.lines
        self.nobody_listens(1)
        return (self.lines - before) / 5 / (time.monotonic() - begin)

    def held_back(self, _):
        """The program prints five lines each second, also while it does not agree to the restart."""
        with open(f"{work}/emulator.log", "rb") as f:
            after = f.read().rpartition(b"update test: no restart for 10 s")[2]
        wait, restart, _ = after.partition(b"restarting with the new version")
        return bool(restart) and wait.count(b"the first program runs") > 40

    def had_a_minute(self, program, _):
        """Its clock is faster than the one of this computer if the program is always busy. So the five
        lines each second count."""
        with open(f"{work}/emulator.log", "rb") as f:
            return f.read().count(f"the {program} program runs".encode()) >= 290

    def end(self):
        self.chip.kill()
        self.chip.wait()
        return qemu.kept_outside(self.flash, self.size)


# When the last command started.
begun = 0


def command(*args):
    global begun
    device.free()
    begun = time.monotonic()
    # Without `lsof`, which would find this script at the end of the emulator.
    env = {**os.environ, "PATH": "" if isinstance(device, Emulator) else os.environ["PATH"],
           "AURIS_HOME": f"{work}/home"}
    return subprocess.Popen([auris, *args, "--port", device.port], env=env, text=True, errors="replace",
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT)


def run(*args):
    process = command(*args)
    out, _ = process.communicate(timeout=300)
    return process.returncode, out


failed = 0


def check(what, good, out):
    global failed
    failed += not good
    print(f"{'pass' if good else 'FAIL'}  {what}", flush=True)
    if not good:
        print(out, flush=True)


def install(what, release, code, text):
    status, out = run("ota", "install", f"{work}/{release}.ota")
    good = status == code and text in out
    check(f"{what} ({time.monotonic() - begun:.1f} s)", good, f"exit code {status}\n{out}")


def runs(program):
    text = f"update test: the {program} program runs"
    status, out = run("monitor", *device.reset_option, "--until", text, "--seconds", "60")
    check(f"the {program} program runs", status == 0, out)


def signed_shell():
    """The shell of a release. It runs only what the owner of its key signs."""
    if not os.path.exists(f"{work}/with-shell"):
        return
    device.free()
    session, found = os.urandom(4), []
    fd = serial_port.open_port(device.port)
    try:
        for number, (kind, line) in enumerate([(16, b""), (18, b"version")]):
            data, mine, end = b"", [], time.monotonic() + 30
            os.write(fd, encode(kind, number, session + line))
            while time.monotonic() < end and not mine:
                data += serial_port.read(fd, 0.05)
                mine = [m for piece in data.split(b"\0") if (m := decode(piece)) and m[1] == number]
            found += mine
    finally:
        os.close(fd)
    good = [m[0] for m in found] == [151, 148] and found[1][2] == b"\5"
    check("the shell of the release wants a signature, and runs nothing without one", good, found)
    status, out = run("shell", "version")
    check("the owner of its key runs a command", status == 0 and "update-test 0.0.2, confirmed" in out, out)
    # The program names this key for its shell too, by mistake.
    status, out = run("shell", "version", "--key", f"{work}/keys/update-test.key")
    check("the key for updates does not open it", status == 1 and "does not take this key" in out, out)
    status, out = run("shell", "restart")
    check("nobody has chosen the commands that change something", status == 2 and "no such command" in out, out)
    stack_of_updates(run("shell", "threads")[1])


def stack_of_updates(text):
    stack = re.search(r"updates .* ([\d,]+) of ([\d,]+)\n", text)
    used, size = (int(n.replace(",", "")) for n in stack.groups()) if stack else (1, 0)
    check(f"updates and shell used {used} of {size} bytes of stack, and a quarter is left", used <= size * 3 / 4, text)


def shell(program):
    """Opens a session with the open shell of the development build, and runs two commands, as another program
    than `auris`."""
    if not os.path.exists(f"{work}/with-shell"):
        return
    device.free()
    # Another session each time, because the same one with the same number would run nothing again.
    session, text = os.urandom(4), {}
    fd = serial_port.open_port(device.port)
    try:
        for number, (kind, line) in enumerate([(16, b""), (18, b"version"), (18, b"threads")]):
            data, found, end = b"", [], time.monotonic() + 30
            os.write(fd, encode(kind, number, session + line))
            while time.monotonic() < end and not any(m[0] in (144, 147) for m in found):
                data += serial_port.read(fd, 0.05)
                found = [m for piece in data.split(b"\0") if (m := decode(piece)) and m[1] == number]
            check(f"the {program} program answers the shell's request {kind} {line.decode()}", bool(found), data)
            text[line] = b"".join(m[2][2:] for m in found if m[0] == 146).decode()
    finally:
        os.close(fd)
    status, out = run("shell", "version")
    check("auris shell says so too", status == 0 and "update-test 0.0.1, confirmed" in out, out)
    check("its shell says the version", text[b"version"] == "update-test 0.0.1, confirmed\n", text)
    stack_of_updates(text[b"threads"])


# Stopped from outside, it still stops the emulator.
signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
device = Board(sys.argv[3]) if len(sys.argv) == 4 else Emulator(sys.argv[3], int(sys.argv[4]))
try:
    runs("first")
    shell("first")
    install("a release with the wrong key is refused", "wrong-key", 1, "does not know the key")
    install("a release for another product is refused", "wrong-product", 1, "this release is for other")
    shell("first")

    busy = "a program that is busy refuses"
    install(busy, "0.0.2", 1, "it is busy")

    # The device saves how far it is at each 64 KiB.
    process = command("ota", "install", f"{work}/0.0.2.ota")
    device.wait_for(72 * 1024)
    process.send_signal(signal.SIGINT)
    out, _ = process.communicate(timeout=30)
    sent = re.search(r"(\d+) of \d+ KiB were sent", out)
    check("Ctrl-C stops it after 64 KiB", sent and int(sent[1]) >= 64, out)
    shell("first")
    device.restart()
    runs("first")
    install(busy, "0.0.2", 1, "it is busy")
    status, out = run("ota", "install", f"{work}/0.0.2.ota", "--json")
    result = json.loads(out.strip().splitlines()[-1])
    good = status == 0 and result["version"] == "0.0.2" and result["continued_at"] == 65536
    seconds = time.monotonic() - begun
    check(f"after a restart it goes on at 64 KiB, and 0.0.2 is installed ({seconds:.1f} s)", good, out)
    check("the restart waited until the program agreed", device.held_back(seconds), out)

    runs("second")
    signed_shell()
    install("the same version is refused", "0.0.2", 1, "it runs this version already")
    install("an older version is refused", "0.0.1", 1, "it runs a newer version")
    install("a version that crashes goes back", "0.0.3", 1, "The device went back to 0.0.2")
    install("a version that does not pass its self-test goes back", "0.0.4", 1, "The device went back to 0.0.2")
    check("it had a minute for that", device.had_a_minute("failing", time.monotonic() - begun), "")
    runs("second")
    device.restart()
    runs("second")
    signed_shell()
    older = "the release has an older security epoch"
    install("a lower security epoch is refused", "0.0.5", 1, older)
    # Only with signed start, which only the emulator has here.
    if os.path.exists(f"{work}/unsigned.ota"):
        install("a program that is not signed for the start goes back", "unsigned", 1, "The device went back to 0.0.2")
        with open(f"{work}/emulator.log", "rb") as f:
            said = f.read()
        check("the bootloader had signed start on in every start",
              0 < said.count(b"Auris bootloader ") == said.count(b"signed start is on, key "), "")
        check("it refused that program and no other",
              said.count(b": not signed with this key, or changed since") == 1, "")
    device.write_first()
    runs("first")
    install("also by the first version, because the settings keep the higher one", "0.0.5", 1, older)
    shell("first")
finally:
    kept = device.end()
if kept is None:
    print("skip  nothing behind the profile was written: only the emulator shows that")
else:
    check("nothing behind the profile was written", kept, "")
print(f"{device.name}: update tests done, {'FAILED' if failed else 'all passed'}")
sys.exit(1 if failed else 0)
