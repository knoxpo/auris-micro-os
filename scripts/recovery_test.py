"""The tests of serial recovery, in Espressif's emulator or on the board. Called by
recovery_test.sh. This program is the cable between the device and `auris`, so it can break it.
Arguments: "emulator" or "signed-start" and the emulator, or "board" and its port. Then `auris`, the project, its
flash.bin, damaged flash, size of the profile, start and size of slot A, and a text that the
program prints."""
import os, pty, re, select, signal, subprocess, sys, tempfile, time, tty

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import qemu, serial_port

kind, device_at, auris, project, good, damaged = sys.argv[1:7]
size, slot_start, slot_size = (int(number, 0) for number in sys.argv[7:10])
runs = sys.argv[10].encode()
app_size = os.path.getsize(os.path.join(os.path.dirname(good), "app.bin"))
WAITS = b"no program can start, waiting for `auris ota recover`"
NOISE = bytes(range(256)) + b"\0\x01\x21\0"
failed = []

# `auris` asks lsof whether the port is free. It would find this program, which plays the cable.
hidden = os.path.join(os.path.dirname(good), "no-lsof")
os.makedirs(hidden, exist_ok=True)
with open(os.path.join(hidden, "lsof"), "w") as f:
    f.write("#!/bin/sh\n")
os.chmod(f.name, 0o755)
NO_LSOF = {**os.environ, "PATH": hidden + ":" + os.environ["PATH"]}


def check(passed, name):
    print(f"{'pass' if passed else 'FAIL'} {name}", flush=True)
    if not passed:
        failed.append(name)


class Device:
    """`auris` finds it at `port`. `out` is what it prints, and `into` what it hears."""

    def __init__(self):
        self.ours, self.theirs = pty.openpty()
        tty.setraw(self.theirs)
        os.set_blocking(self.ours, False)
        self.port = os.ttyname(self.theirs)
        self.connected = True
        self.sent, self.seen = 0, b""

    def move(self):
        """Moves what has arrived on either side."""
        ready = select.select([self.out, self.ours], [], [], 0.05)[0]
        if self.out in ready:
            data = os.read(self.out, 4096)
            if not data:
                sys.exit("FAIL the device is gone")
            self.seen += data
            if self.connected:
                try:
                    os.write(self.ours, data)
                except BlockingIOError:
                    pass  # Nobody reads it.
        if self.ours in ready:
            data = os.read(self.ours, 4096)
            if self.connected:
                self.sent += len(data)
                self.write(data)

    def wait(self, text, count=1, seconds=300, noise=b""):
        end = time.monotonic() + seconds
        while self.seen.count(text) < count:
            if time.monotonic() > end:
                return False
            if noise and select.select([], [self.into], [], 0)[1]:
                # What the device does not read is lost.
                try:
                    os.write(self.into, noise)
                except BlockingIOError:
                    pass
            self.move()
        return True

    def write(self, data):
        while data:
            select.select([], [self.into], [], 1)
            try:
                data = data[os.write(self.into, data):]
            except BlockingIOError:
                pass

    def recover(self, stop_after=None, then=None, seconds=400, build=False):
        """Runs `auris ota recover`. After so many bytes, `then` happens to the device."""
        self.sent, end = 0, time.monotonic() + seconds
        with tempfile.TemporaryFile() as out:
            command = self.command = start_auris(self.port, NO_LSOF, out, build)
            while command.poll() is None:
                self.move()
                if time.monotonic() > end:
                    command.kill()
                if stop_after is not None and self.sent > stop_after:
                    stop_after = None
                    then()
            return result(command, out)

    def pull(self):
        self.connected = False


class Emulated(Device):
    def __init__(self, folder, image):
        super().__init__()
        self.folder = folder
        with open(image, "rb") as f:
            self.flash = qemu.flash_file(folder, f.read(), size)

    def contents(self):
        with open(self.flash, "rb") as f:
            return f.read()

    def turn_on(self):
        self.seen = b""
        self.chip = qemu.start(device_at, self.folder)
        self.out, self.into = self.chip.stdout.fileno(), self.chip.stdin.fileno()
        os.set_blocking(self.into, False)

    def turn_off(self):
        self.chip.kill()
        self.chip.wait()

    def end_and_start(self):
        """`auris` stands still until the bootloader waits again. A busy computer starts the emulator
        so slowly that `auris` would give up, which says nothing about a device."""
        self.command.send_signal(signal.SIGSTOP)
        self.turn_off()
        self.turn_on()
        check(self.wait(WAITS), "after the emulator was ended and started again, the bootloader waits again")
        self.command.send_signal(signal.SIGCONT)


class Board(Device):
    def open(self, reset):
        self.seen = b""
        self.out = self.into = serial_port.open_port(device_at)
        serial_port.start(self.out, reset)
        if reset:
            # What `start` has read already.
            self.seen = serial_port.read(self.out, 0)

    def close(self):
        os.close(self.out)


def start_auris(port, environment, out, build=False):
    no_build = [] if build else ["--no-build"]
    return subprocess.Popen([auris, "ota", "recover", *no_build, "--json", "--port", port],
                            cwd=project, env=environment, stdin=subprocess.DEVNULL, stdout=out,
                            stderr=subprocess.STDOUT)


def result(command, out):
    out.seek(0)
    text = out.read().decode(errors="replace").strip()
    print("     auris: " + text.replace("\n", "\n     "), flush=True)
    return command.wait(), text


def sent_bytes(text):
    found = re.search(r'"sent_bytes":(\d+)', text)
    return int(found.group(1)) if found else -1


def cable_goes_away(device):
    code, text = device.recover(app_size // 3, device.pull)
    check(code == 3 and "goes on where it stopped" in text, "auris says that the cable is gone")
    check(runs not in device.seen, "half a program does not start")
    device.connected = True


def in_emulator(folder):
    device = Emulated(folder, good)
    before = device.contents()
    device.turn_on()
    check(device.wait(runs, noise=NOISE) and WAITS not in device.seen,
          "a good program starts, whatever is on the line")
    device.turn_off()
    check(device.contents() == before, "that changes nothing in flash")

    device = Emulated(folder, damaged)
    before = device.contents()
    device.turn_on()
    check(device.wait(WAITS), "with every slot damaged, the bootloader waits")
    device.wait(runs, seconds=2, noise=NOISE)
    check(device.contents() == before, "noise changes nothing in flash there either")
    print("skip a restart after 9 s without a request: the emulator has no RTC watchdog")
    cable_goes_away(device)
    code, text = device.recover(app_size // 3, device.end_and_start)
    check(code == 0 and 0 < sent_bytes(text) < app_size,
          "auris goes on, and sends only the rest")
    check(device.wait(runs), "the new program runs")
    device.turn_off()
    after, end = device.contents(), slot_start + slot_size
    check(after[:slot_start] == before[:slot_start] and after[end:] == before[end:],
          "nothing outside slot A has changed")
    with open(good, "rb") as f:
        program = f.read()[slot_start:slot_start + app_size]
    check(after[slot_start:slot_start + app_size] == program, "slot A holds the program")
    device.turn_on()
    check(device.wait(runs) and WAITS not in device.seen, "it starts again in an emulator that was ended and started")
    device.turn_off()


def with_signed_start(folder):
    """The bootloader has signed start on, and the program in slot A is not signed."""
    device = Emulated(folder, damaged)
    device.turn_on()
    check(device.wait(WAITS) and b"not signed with this key" in device.seen,
          "the bootloader refuses the unsigned program and waits")
    code, text = device.recover()
    check(code == 1 and "not signed with the start key" in text, "auris says that it is not signed")
    device.wait(runs, seconds=2)
    check(runs not in device.seen, "it does not start after the transfer either")
    device.turn_off()
    device.turn_on()
    check(device.wait(WAITS) and runs not in device.seen, "nor after the next start")
    code, text = device.recover(build=True)
    check(code == 0, "auris builds it again, which signs it, and the bootloader takes it")
    check(device.wait(runs), "the signed program runs")
    device.turn_off()
    device.turn_on()
    check(device.wait(runs) and WAITS not in device.seen, "it starts again")
    device.turn_off()


def on_board():
    device = Board()
    device.open(reset=True)
    begin = time.monotonic() - 0.25  # `open` has read for at least so long after the reset.
    waits = device.wait(WAITS, seconds=15)
    print(f"     about {time.monotonic() - begin:.1f} s after the reset. The watchdog allows about 9 s")
    check(waits and device.seen.count(b"Auris bootloader") == 1,
          "with every slot damaged, the bootloader waits, and at its first start")
    check(device.wait(WAITS, 2, seconds=25, noise=NOISE),
          "with nothing but noise, it restarts and checks the slots again")
    cable_goes_away(device)
    count = device.seen.count(WAITS)
    check(device.wait(WAITS, count + 1, seconds=25), "without requests, it restarts and waits again")
    # Now `auris` gets the port itself.
    device.close()
    with tempfile.TemporaryFile() as out:
        command = start_auris(device_at, os.environ, out)
        command.wait(120)
        code, text = result(command, out)
    check(code == 0 and 0 < sent_bytes(text) < app_size, "it goes on, and sends only the rest")
    device.open(reset=False)
    check(device.wait(runs, seconds=15), "the new program runs")
    device.close()
    device.open(reset=True)
    check(device.wait(runs, seconds=15, noise=NOISE) and WAITS not in device.seen,
          "a good program starts, whatever is on the line")
    device.close()


if kind != "board":
    with tempfile.TemporaryDirectory() as folder:
        {"emulator": in_emulator, "signed-start": with_signed_start}[kind](folder)
else:
    on_board()
print("recovery tests done, " + ("FAILED" if failed else "all passed"))
sys.exit(1 if failed else 0)
