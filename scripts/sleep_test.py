"""Watches examples/esp32/sleep-test while it sleeps and wakes. sleep_test.sh starts it.
Arguments: emulator, the folder with the images, the emulator, the size of the profile. Or: board, the
folder, the port, short, night or signed."""
import os, re, select, subprocess, sys, tempfile, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import qemu, serial_port, test_log
from frames import encode

HELLO = 1
# wake_every in the auris.toml of the example.
EVERY = 5
# In a thousand. The slow clock is counted before each sleep, so it should be far better than this.
WORST = 50
failed = []


def check(passed, name):
    print(f"{'pass' if passed else 'FAIL'} {name}", flush=True)
    if not passed:
        failed.append(name)


class Emulator:
    """It takes as long as a chip would. If it left out the time in which nothing happens, a restart could
    take it to the end of the watchdog, seconds later."""

    def __init__(self, image):
        self.folder = tempfile.TemporaryDirectory()
        with open(image, "rb") as f:
            self.flash = qemu.flash_file(self.folder.name, f.read(), int(sys.argv[4]))
        self.chip = qemu.start(sys.argv[3], self.folder.name, sleep=True)

    def read(self, seconds):
        out = self.chip.stdout.fileno()
        return os.read(out, 4096) if select.select([out], [], [], seconds)[0] else b""

    def write(self, data):
        self.chip.stdin.write(data)
        self.chip.stdin.flush()

    def end(self):
        self.chip.kill()
        self.chip.wait()
        check(qemu.kept_outside(self.flash, int(sys.argv[4])), "nothing behind the profile was written")


class Board:
    def __init__(self, image):
        # One start, not two: the bootloader takes the second one for a failed trial.
        subprocess.run(["scripts/flash.sh", "0", image], check=True, env={**os.environ, "AFTER": "no-reset"})
        self.start()

    def start(self):
        self.fd = serial_port.open_port(sys.argv[3])
        serial_port.start(self.fd, True)

    def read(self, seconds):
        return serial_port.read(self.fd, seconds)

    def write(self, data):
        os.write(self.fd, data)

    def end(self):
        os.close(self.fd)


Device = Emulator if sys.argv[1] == "emulator" else Board
real = sys.argv[1] == "board"
signed = os.path.exists(f"{sys.argv[2]}/damaged-signature")


def watch(name, seconds, done, ask=None, then=None, quiet=False):
    """The lines with the time at which each began to arrive, until `done(line)` says so. `ask` is a text
    after which it sends a request of an update. `then(device)` comes after the last line.
    `quiet` is for a run in which some checks cannot pass."""
    print(f"\n== {name}", flush=True)
    device = Device(f"{sys.argv[2]}/{name}/all.img")
    lines, rest, began, end = [], b"", None, time.monotonic() + seconds
    try:
        while time.monotonic() < end:
            data = device.read(0.5)
            now = time.monotonic()
            for byte in data.replace(b"\r", b""):
                began = began or now
                if byte != 10:
                    # The reply to the request is a frame, in the middle of the text.
                    if byte == 9 or 32 <= byte < 127:
                        rest += bytes([byte])
                    continue
                line, rest = rest.decode(), b""
                lines.append((began, line))
                began = None
                if not quiet:
                    print(line, flush=True)
                if ask and ask in line:
                    device.write(encode(HELLO, 1))
                if done(line):
                    if then:
                        then(device)
                    return lines
        check(False, f"{name}: the last line came within {seconds} seconds")
        return lines
    finally:
        device.end()


def without_failures(name, lines):
    for _, line in lines:
        if line.startswith("FAIL ") or "done, FAILED" in line:
            check(False, f"{name}: {line}")


def without_crashes(name, lines):
    text = "\n".join(line for _, line in lines)
    without_failures(name, lines)
    crashes = test_log.crashes(text.encode())
    check(not crashes, f"{name}: no crash and no other restart {crashes or ''}".rstrip())


WAKE_UP = re.compile(r"wake-up (\d+), by (.*), (\d+) missed, the data is (\w+), (\d+) us after the start, slow clock (\d+)")


def wake_ups(lines):
    return [(at, match) for at, line in lines if (match := WAKE_UP.search(line))]


def after(count):
    return lambda line: (match := WAKE_UP.search(line)) is not None and int(match[1]) >= count


def tests():
    """All steps, and then some hours or minutes of sleep."""
    turns = {"emulator": 5, "short": 200, "signed": 200, "night": 8 * 3600 // EVERY}[sys.argv[4] if real else "emulator"]
    lines = watch("tests", 300 + turns * (EVERY + 1), after(turns))
    without_crashes("tests", lines)
    text = "\n".join(line for _, line in lines)
    check("sleep tests done, all passed" in text, "every step passed")
    check(real or text.count("skip ") == 3, "only the three steps with a pin were skipped")
    warning = "the wake lock forgotten is held for more than its 10 ms"
    check(text.count(warning) == 1, "it warns once of a wake lock that somebody forgot")
    check(("signed start is on, key " in text) == signed, f"signed start is {'on' if signed else 'off'}")
    # After a wake-up, the bootloader has nothing to say. It speaks after power on and one restart.
    check(text.count("Auris bootloader ") == 2, "the bootloader is quiet after a wake-up")
    ups = wake_ups(lines)
    numbers = [int(match[1]) for _, match in ups]
    check(numbers == list(range(1, turns + 1)), f"every one of {turns} wake-ups came, once")
    check(all(match[2] == "Some(Time)" for _, match in ups), "all of them by time")
    check(all(match[3] == "0" for _, match in ups), "no step was missed")
    check(all(match[4] == "right" for _, match in ups), "the data was right each time")
    if len(ups) < 2:
        return
    ticks = [int(match[6]) for _, match in ups]
    if real:
        took = [at for at, _ in ups]
    else:
        # Nothing here says how exact a real chip is.
        took = [tick / 150_000 for tick in ticks]
    gaps = [b - a for a, b in zip(took, took[1:])]
    off = [(gap - EVERY) / EVERY * 1000 for gap in gaps]
    whole = ((took[-1] - took[0]) / len(gaps) - EVERY) / EVERY * 1000
    speed = (ticks[-1] - ticks[0]) / (took[-1] - took[0])
    print(f"     {EVERY} s took {min(gaps):.3f} to {max(gaps):.3f} s, all together {whole:+.2f} in a thousand off")
    print(f"     the slow clock has {speed:.0f} Hz")
    check(max(map(abs, off)) < WORST, f"no step was off by more than {WORST} in a thousand")


def trial():
    """A new version that wants to sleep at once."""
    lines = watch("trial", 120, after(3))
    without_crashes("trial", lines)
    text = "\n".join(line for _, line in lines)
    check("still awake: Trial" in text, "it stays awake until it is confirmed")
    check(numbers_of(lines) == [1, 2, 3], "it sleeps after that, and does not go back")
    check(text.count("Auris bootloader ") == 1, "the bootloader took no wake-up for a failed start")


def numbers_of(lines):
    return [int(match[1]) for _, match in wake_ups(lines)]


def update():
    """Somebody asks for an update right before the device wants to sleep."""
    lines = watch("update", 180, after(2), ask="ask for an update now")
    without_crashes("update", lines)
    awake = [line for _, line in lines if "still awake: Update" in line]
    check(len(awake) == 1, "the request keeps it awake")
    ups = wake_ups(lines)
    if awake and len(ups) >= 2:
        # With the clock of the device, because a busy computer runs the emulator more slowly.
        waited = (int(ups[1][1][6]) - int(ups[0][1][6])) / 150_000
        print(f"     the next wake-up came about {waited:.0f} s later")
        # 30 s after the answer, which came 3 s before, and up to 5 s of sleep.
        check(25 < waited < 45, "it sleeps when nothing came for 30 s")


def damaged(name, what):
    """The start after a wake-up is fast and quiet, but checks the whole program, and its signature."""
    lines = watch(name, 120, lambda line: "no program can start" in line or after(3)(line))
    check("no program can start" in lines[-1][1], f"{what} that was damaged meanwhile does not start")
    without_failures(name, lines)
    check(numbers_of(lines) == [1, 2], "it started again before that")


def other():
    """The other slot starts then. For the program there, it is no wake-up."""
    lines = watch("other", 120, after(3))
    without_crashes("other", lines)
    text = "\n".join(line for _, line in lines)
    check("slot B, version" in text, "the program in the other slot starts, and the bootloader says so")
    check([match[2] for _, match in wake_ups(lines)][1:] == ["Some(Time)", "None"], "for that one it is no wake-up")


def off():
    """Nothing but the reset line brings it back, also not wake_every."""
    def silence(device):
        quiet, end = b"", time.monotonic() + 4 * EVERY
        while time.monotonic() < end:
            quiet += device.read(0.5)
        check(not quiet, f"it stays off for {4 * EVERY} s, {quiet[:80]}" if quiet else f"it stays off for {4 * EVERY} s")
        device.end()
        device.start()
        text, end = b"", time.monotonic() + 5
        while time.monotonic() < end and b"off now" not in text:
            text += device.read(0.5)
        print(text.decode(errors="replace"))
        check(b"start for off, PowerOn, by None, something is kept: false" in text, "the reset line brings it back, as after power on")

    without_crashes("off", watch("off", 30, lambda line: "off now" in line, then=silence))


tests()
damaged("damaged", "a program")
if signed:
    damaged("damaged-signature", "a signature")
if real:
    off()
if os.path.exists(f"{sys.argv[2]}/large"):
    without_crashes("large", watch("large", 120, lambda line: "sleep tests done" in line))
if os.path.exists(f"{sys.argv[2]}/trial"):
    other()
    trial()
    update()
if not real:
    # The steps that need sleep fail here. Only a crash counts, and what it says at the end.
    lines = watch("real", 60, lambda line: "still awake" in line, quiet=True)
    check("still awake: Emulator" in lines[-1][1], "without pretending, it says that the emulator cannot sleep")
    check(not test_log.crashes("\n".join(line for _, line in lines).encode()), "real: no crash and no other restart")
what = "on the ESP32" if real else "pretended sleep in the emulator, not hardware"
print(f"\nsleep, {what}: " + ("FAILED: " + "; ".join(failed) if failed else "all passed"))
sys.exit(1 if failed else 0)
