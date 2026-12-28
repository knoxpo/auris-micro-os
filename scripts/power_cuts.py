"""Real power cuts during updates over the cable: a person pulls the USB cable and plugs it in again, as
told. After each cut, it finds the port, asks the device which version runs, compares that version in
flash with its release, and finishes the update. update_line.py starts it with the mode `cuts`.

In the emulator, a stand-in follows the same messages. It ends the emulator and starts it again. With
NO_PERSON=1, the reset line of the board stops the chip instead. Both test this script, and show nothing
about real power."""
import glob, os, random, subprocess, tempfile, termios, threading, time, types

import serial_port

PATTERNS = "/dev/cu.usbserial*", "/dev/cu.wchusbserial*", "/dev/cu.SLAB_USBtoUART*"
# What a person may need at most.
PATIENCE = 300
# Until the voltage is gone everywhere on the board.
OFF = 5
# From the protocol, as in update_line.py.
PART, FINISH, READY, DONE = 3, 4, 130, 131
GOOD, ON_TRIAL = 0, 1
STAGES = "transfer", "end of transfer", "restart"
# Where the cuts should come, over and over.
PLAN = ("transfer", 0.3), ("end of transfer", 0.5), ("restart", 0.5), ("transfer", 0.8), \
    ("end of transfer", 1.0), ("restart", 2.0)
# More tries for cuts that came too late.
SPARE = 3


class Unanswered(Exception):
    """Nobody did what a message asked for."""


def new_port(before, now, last):
    """The port of the board after a cut. `before` holds the ports that were there without it. Another
    socket can give it another name. None if nothing or more than one is new."""
    new = set(now) - set(before)
    return last if last in new else new.pop() if len(new) == 1 else None


class Cable:
    """The port of the board, which goes away and comes back."""

    def __init__(self, board, port):
        self.board, self.port = board, port

    def ports(self):
        return {name for pattern in PATTERNS for name in glob.glob(pattern)} | \
            ({self.port} if os.path.exists(self.port) else set())

    def connected(self):
        return self.board.fd is not None and os.path.exists(self.port)

    def close(self):
        fd, self.board.fd = self.board.fd, None
        time.sleep(0.2)  # The other threads use it for 50 ms at a time.
        if fd is not None:
            os.close(fd)

    def open(self, port):
        fd = serial_port.open_port(port)
        serial_port.start(fd, False)
        self.port, self.board.fd = port, fd

    def read_flash(self, start, size):
        """This resets the chip, so no version may be on trial."""
        self.close()
        try:
            with tempfile.TemporaryDirectory() as folder:
                name = os.path.join(folder, "part")
                command = ["espflash", "read-flash", "--chip", "esp32", "--port", self.port, "--non-interactive",
                           "--baud", "460800", str(start), str(size), name]
                for _ in range(3):
                    if subprocess.run(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0:
                        with open(name, "rb") as f:
                            return f.read()
            return b""
        finally:
            self.open(self.port)

    def asked(self, what):
        """A person reads the same message."""


class HeldInReset(Cable):
    """The real board without a person: its reset line holds the chip still. The power stays on, so this
    tests the script and the port, and is no power cut."""
    held = False

    def ports(self):
        return super().ports() - ({self.port} if self.held else set())

    def connected(self):
        return not self.held and super().connected()

    def close(self):
        if not self.held:
            super().close()

    def open(self, port):
        # Closing the port lets the chip go.
        if self.board.fd is not None:
            super().close()
        super().open(port)

    def asked(self, what):
        def act():
            if what == "pull":
                serial_port.line(self.board.fd, termios.TIOCM_RTS, True)
            self.held = what == "pull"

        threading.Timer(random.uniform(0, 0.3), act).start()


class StandIn(Cable):
    """The emulator, with somebody who follows the messages, but not always at once."""

    def __init__(self, emulator, work):
        self.board, self.work, self.port, self.names = emulator, work, "port-0", 0
        self.asks = 0

    def ports(self):
        return {"another device"} | ({self.port} if self.board.chip else set())

    def connected(self):
        return self.board.chip is not None

    def close(self):
        pass

    def open(self, port):
        self.port = port

    def read_flash(self, start, size):
        with open(os.path.join(self.board.folder.name, "flash"), "rb") as f:
            f.seek(start)
            return f.read(size)

    def pull(self):
        chip, self.board.chip = self.board.chip, None
        chip.kill()
        chip.wait()

    def plug(self):
        self.names += 1
        self.port = f"port-{self.names}"
        self.board.start()

    def asked(self, what):
        self.asks += what == "pull"
        if what == "pull":
            # The second time, it sleeps until the update is over.
            wait = 40 if self.asks == 2 else random.uniform(0, 0.3)
        else:
            wait = random.uniform(0.2, 2)
        threading.Timer(wait, self.pull if what == "pull" else self.plug).start()


def say(text):
    print(f"\n>>>   {text}", flush=True)


def ask(cable, what, text, done):
    """Asks a person for something, again every 15 seconds, until `done` says so."""
    end = time.monotonic() + PATIENCE
    cable.asked(what)
    while time.monotonic() < end:
        say(f"\a{text}")
        again = time.monotonic() + 15
        while time.monotonic() < again:
            if result := done():
                return result
            time.sleep(0.02)
    raise Unanswered(text)


def stage_of(line, begin, gone):
    """How far the update was when the power went, and for how long the new version had run then, by its
    own clock: it prints five lines each second. The emulator has another idea of a second."""
    seen = {m[1] for m in line.messages if begin <= m[0] <= gone}
    restart = line.line(b"restarting with the new version", begin, 0)
    if restart is not None and restart <= gone:
        return "restart", sum(b"program runs" in text for t, text in line.lines if restart <= t <= gone + 0.5) / 5
    if FINISH in seen:
        return "end of transfer", 0
    return ("transfer" if PART in seen else "before the transfer"), 0


def fits(stage, ran, old, new, version, state):
    """Whether this version may run after the cut. A plug can bounce, which is two cuts. So the only start
    of a version on trial can be over before the program runs, and the old one is back."""
    if (version, state) == (old, GOOD):
        # The new one confirms itself about 5 s after its start.
        return ran < 6
    if (version, state) == (new, ON_TRIAL):
        # Without the reply to the finish, the selection may be complete all the same.
        return stage == "end of transfer" or (stage == "restart" and ran == 0)
    return (version, state) == (new, GOOD) and ran > 4


def whole(cable, work, version, slots):
    """In which slot this version is, byte for byte the same as in its release, with its record."""
    with open(f"{work}/{version}/all.img", "rb") as f:
        expected = f.read()[slots[0]:]
    size = os.path.getsize(f"{work}/{version}/app.bin")
    size += -size % 4096
    for name, start in zip("AB", slots):
        if cable.read_flash(start, size) == expected[:size]:
            record = len(expected) - 4096
            if cable.read_flash(start + record, 64) == expected[record:record + 64]:
                return name
    return None


def countdown(moment, connected):
    for left in 3, 2, 1:
        time.sleep(max(0, moment - left - time.monotonic()))
        if time.monotonic() < moment - left + 0.5 and connected():
            print(f">>>   {left}", flush=True)
    time.sleep(max(0, moment - time.monotonic()))


def timeline(line, begin):
    """When the parts of a whole update came, counted from its first part."""
    first = line.message([PART], begin, 0)[0]
    finish, done = (line.message([kind], begin, 0)[0] - first for kind in (FINISH, DONE))
    restart = line.line(b"restarting with the new version", begin, 0)
    return finish, done, line.line(b"program runs", restart, 0) - first


def moment_of(stage, part, times):
    finish, done, runs = times
    return {"transfer": part * finish, "end of transfer": finish + part * (done - finish), "restart": runs + part}[stage]


def until_good(line, begin):
    """The version that runs, once it is not on trial any more."""
    while True:
        version, state = line.running(time.monotonic())
        if state != ON_TRIAL or time.monotonic() > begin + 90:
            return version, state
        time.sleep(1)


def run(tools, count, slots):
    line, check = tools.line, tools.check
    if os.environ.get("NO_PERSON") and tools.real:
        cable = HeldInReset(line.device, tools.port)
        print("      The reset line stops the chip in place of a person. No power is cut here.")
    elif tools.real:
        cable = Cable(line.device, tools.port)
    else:
        cable = StandIn(line.device, tools.work)
        print("      A stand-in follows the messages, and ends the emulator. No power is cut here.")
    say(f"You will pull the USB cable {count} times. Hold it at the board, and wait for the countdown.\n"
        "      Nothing else may give the board power. It takes about a minute for each time.")
    if not check("0.0.1 runs", line.running(0) == ("0.0.1", GOOD)):
        return
    # Only a person cuts the power.
    cut = "cut" if type(cable) is Cable else "stop"
    begin = time.monotonic()
    if not tools.measured_install("0.0.2", "0.0.2 is installed without a cut"):
        return
    times = timeline(line, begin)
    now, cuts, late = "0.0.2", [], 0
    for number in range(3, 3 + count + SPARE):
        if len(cuts) == count:
            break
        stage, part = PLAN[len(cuts) % len(PLAN)]
        old, new = now, f"0.0.{number}"
        others = cable.ports() - {cable.port}
        say(f"{cut.capitalize()} {len(cuts) + 1} of {count}, planned: {stage}. The update to {new} starts. Get ready.")
        begin = time.monotonic()
        process = tools.install(new)
        start = line.message([PART], begin, 60)
        if not start:
            process.kill()
            check(f"the update to {new} starts", False, tools.end(process)[1])
            return
        if stage == "restart" and not tools.real:
            # The emulator has another idea of a second, so the stand-in goes by what the device prints.
            restart = line.line(b"restarting with the new version", begin, 90)
            line.line(b"program runs", restart or begin, 90)
        else:
            countdown(start[0] + moment_of(stage, part, times), cable.connected)
        try:
            ask(cable, "pull", "PULL THE CABLE NOW", lambda: not cable.connected())
            gone = time.monotonic()
            # As if `auris` had the port itself, which is gone now.
            process.terminate()
            _, said = tools.end(process)
            cable.close()
            stage, ran = stage_of(line, begin, gone)
            say("The board is gone. Leave the cable out.")
            time.sleep(OFF if tools.real else 1)
            others |= cable.ports()
            port = ask(cable, "plug", "PLUG IT IN AGAIN", lambda: new_port(others, cable.ports(), cable.port))
        except Unanswered as e:
            print(f"nobody did it within {PATIENCE // 60} minutes: {e}")
            break
        plugged = time.monotonic()
        while True:
            try:
                cable.open(port)
                break
            except OSError as e:
                # The computer has just found it.
                if time.monotonic() > plugged + 10:
                    check("the port opens again", False, str(e))
                    return
                time.sleep(0.1)
        say("Found the board again. Leave the cable in.")
        version, state = line.running(plugged)
        what = f"{stage}{f', the new version had run for {ran:.1f} s' if ran else ''}"
        if not check(f"{cut} {len(cuts) + 1}, {what}: then {version or 'nothing'} runs{' on trial' if state == ON_TRIAL else ''}",
                     fits(stage, ran, old, new, version, state), f"state {state}\n{said}"):
            return
        version, _ = until_good(line, plugged)
        slot = whole(cable, tools.work, version, slots)
        if not check(f"      {version} is whole{f' in slot {slot}' if slot else ''}", slot):
            return
        if version != new:
            # Reading flash has restarted the board.
            begin = time.monotonic()
            until_good(line, begin)
            status, out = tools.end(tools.install(new))
            ready = line.message([READY], begin, 0)
            at = f", from {int.from_bytes(ready[3][4:8], 'little') // 1024} KiB on" if ready else ""
            if not check(f"      the same update again{at}: {new} is installed",
                         status == 0 and until_good(line, begin) == (new, GOOD), out):
                return
        now = new
        if stage in STAGES and ran < 5:
            cuts.append(stage)
        else:
            late += 1
            print("      The update was not on the way or over already, so this one does not count", flush=True)
    print(f"\n{cut}s that count: " + ", ".join(f"{cuts.count(stage)} in the {stage}" for stage in STAGES)
          + f". {late} did not count", flush=True)
    if len(cuts) < count or any(stage not in cuts for stage in STAGES[:count]):
        return types.SimpleNamespace(text="INCONCLUSIVE, because too few cuts came at the right moment", status=3)
