"""Stops the device at each of the 11 numbered points of an update, and then ends its run there. The device
runs a test build of update-test, which stands still at a point that this script names, or goes on writing there
until it is ended (ports/esp32/chip/src/cut_points). update_line.py starts this with one of two modes.

`points` needs nobody. The reset line of the board, or a watchdog in the chip, ends the run. The power stays on.
`pull` asks a person to pull the USB cable while the device waits at the point, so there is no hurry.

What a run can end like:
  before   nothing is written, and the operation of this point has not begun. That is what a stop hides: a write
           or an erase that is under way
  during   a watchdog resets the chip in the middle of the write, the erase or the check. The flash chip may
           still finish the one that it was told, because it keeps its power
  over and over
           the device repeats the write or the erase, with the old contents back in between, until it is ended.
           So the end meets one that is under way, almost always. For points 9, 10 and 11 it writes the same bytes
           again to where they are already, because the rest of that sector is in use

Only `pull` with a person takes the power from the flash chip."""
import os, random, re, time, types

import power_cuts
from power_cuts import GOOD, ON_TRIAL, SETTINGS_LOST, Unanswered, ask, plug_in, say, until_good, whole

NAMES = {
    1: "erase of a sector of the new slot",
    2: "write into the new slot",
    3: "check of the whole image",
    4: "write of the image record",
    5: "erase for the slot choice",
    6: "write of the slot choice",
    7: "restart",
    8: "trial, before the confirmation",
    9: "write of the confirmation",
    10: "write to the settings",
    11: "bootloader marks the version as tried",
}
WAYS = {"b": "before", "d": "during", "r": "over and over"}
# Point 10 needs releases with a higher epoch, which are the last ones.
PLAN = (1, "bdr"), (2, "bdr"), (3, "bd"), (4, "bdr"), (5, "bdr"), (6, "bdr"), (7, "b"), (8, "b"), \
    (9, "bdr"), (11, "bdr"), (10, "bdr")
# The points that no real power cut has met for sure. In the order of `PLAN`.
PULL = 3, 4, 5, 6, 9, 11, 10
# How often `during` is tried with less and less time, if the operation was over before the reset.
TRIES = 4
# More pulls than planned, for some that came too late.
SPARE = 2
# For one step in the emulator, in seconds.
SLOW = 300


def allowed(point, way, old, new, bounced=False):
    """Which version may run after the end at this point, and in which state. For the way `a`, right after the
    operation. A plug can bounce, which is two starts, and the only trial can be over then."""
    before = (new, ON_TRIAL) if point in (7, 11) else (new, GOOD) if point == 10 else (old, GOOD)
    after = (new, ON_TRIAL) if point in (6, 7) else (new, GOOD) if point in (9, 10) else (old, GOOD)
    good = {before} if way == "b" else {after} if way == "a" else {before, after}
    if bounced and (new, ON_TRIAL) in good:
        good.add((old, GOOD))
    return good


def request(point, way, skip, percent):
    """What the device takes. The first line end closes whatever came before."""
    return b"\ncut %02d %s %03d %03d\n" % (point, way.encode(), skip, percent)


def later(moments, point):
    """How many operations of this point pass before, so that not every run meets the same one."""
    return moments.randint(0, {1: 2, 2: 9, 10: 2}.get(point, 0))


class Update:
    """One update that goes as far as a point."""

    def __init__(self, tools, new):
        self.tools, self.line, self.new = tools, tools.line, new
        self.begin = time.monotonic()
        self.process, self.said = None, ""

    def send(self, data):
        with self.line.sending:
            self.line.device.write(data)

    def reach(self, point, way, skip, percent):
        """Goes up to the point. What the device says then, with the time: `stopped`, `over and over`, `missed`,
        or `rst:0x` for a reset in the middle. None if it does not come so far."""
        asked = request(point, way, skip, percent)
        if point <= 7:
            self.send(asked)
            if self.line.line(b"cut points: asked for point %d," % point, self.begin, 10) is None:
                self.said = "the device did not take the request"
                return None
        if point == 11:
            # Only the bootloader of the test build says this, and waits for half a second.
            if self.install_until(rb"(point 11 is next)") is None:
                return None
            self.send(asked)
        elif point >= 8:
            restart = self.install_until(rb"(restarting with the new version)")
            if restart is None or self.line.line(b"program runs", restart[0], SLOW) is None:
                return None
            self.send(asked)
        words = rb"stopped at|over and over|missed" + (rb"|a reset comes" if way == "d" else b"")
        found = self.install_until(rb"cut points: .*(%s)" % words)
        if found and found[1] == b"a reset comes":
            # Without this, it would go on with the update after the reset.
            self.stop()
            return self.find(rb"(missed|rst:0x)", found[0], 20 if self.tools.real else SLOW)
        return found

    def install_until(self, pattern):
        """Runs `auris ota install` until the device says this, and again if it gives up. A busy computer
        makes the emulator that slow."""
        for _ in range(3):
            self.process = self.process or self.tools.install(self.new)
            end = time.monotonic() + 150
            while time.monotonic() < end:
                ended = self.process.poll() is not None
                if found := self.find(pattern, self.begin, 1):
                    return found
                if ended:
                    break
            self.stop()
        return None

    def find(self, pattern, since, seconds):
        def first():
            for t, text in self.line.lines:
                if t >= since and (found := re.search(pattern, text)):
                    # The request is repeated first: "asked for point 1, over and over".
                    if b"asked for" not in text:
                        return t, found[1], text.decode("utf-8", "replace").strip()
            return None
        return self.line.wait(first, seconds)

    def stop(self):
        if self.process:
            self.process.terminate()
            _, out = self.tools.end(self.process)
            self.process, self.said = None, self.said + out


def settings_good(tools, since):
    lost = [text for t, text in tools.line.lines if t >= since and any(lost in text for lost in SETTINGS_LOST)]
    return tools.check("      the settings are good", not lost, str(lost))


def awake(tools, since):
    """Waits until a program runs. On a busy computer, the emulator needs more than a minute for a start."""
    if not tools.real:
        tools.line.line(b"program runs", since, SLOW)


def installed(tools, new):
    """The same update, now to its end."""
    begin = time.monotonic()
    status, out = tools.end(tools.install(new))
    if status:
        restart = tools.line.line(b"restarting with the new version", begin, 0)
        if restart and not tools.real:
            # It is on its way, only slower than `auris` waits.
            awake(tools, restart)
            status = 0
        else:
            print("      the same command again", flush=True)
            status, more = tools.end(tools.install(new))
            out += more
    return tools.check(f"      the same update goes through: {new} is installed",
                       status == 0 and until_good(tools.line, begin) == (new, GOOD), out)


class Releases:
    """0.0.1 runs first. The first `plain` ones have the same epoch, and each one after that a higher one."""

    def __init__(self, plain):
        self.plain, self.number = plain, 1

    @property
    def now(self):
        return f"0.0.{self.number}"

    def next(self, point):
        return f"0.0.{max(self.number, self.plain if point == 10 else 0) + 1}"

    def took(self, version):
        self.number = int(version.split(".")[2])


def run(tools, plain, points, slots):
    """All 11 points without a person, or the given ones."""
    line, check = tools.line, tools.check
    cable = (power_cuts.Cable(line.device, tools.port) if tools.real else power_cuts.StandIn(line.device, tools.work))
    seed = int(os.environ.get("SEED") or random.randrange(1 << 32))
    moments = random.Random(seed)
    print(f"      SEED={seed} for the same moments again. The power stays on in this test")
    releases, met = Releases(plain), {}
    if not check("0.0.1 runs", line.running(0) == ("0.0.1", GOOD)):
        return
    plan = [(point, ways) for point, ways in PLAN if point in (points or NAMES)]
    for point, ways in plan:
        print(f"\npoint {point}: {NAMES[point]}", flush=True)
        new = None
        for way in ways:
            percent = moments.randint(20, 80)
            for _ in range(TRIES if way == "d" else 1):
                new = releases.next(point)
                result = one(tools, releases, point, way, later(moments, point), percent)
                if result is None:
                    return
                if result != "missed":
                    met.setdefault(point, []).append(WAYS[way])
                    break
                percent = max(1, percent // 2)
                if not tools.real:
                    # Its flash needs no time.
                    print("skip        a reset in the middle: flash in the emulator is written at once", flush=True)
                    break
            else:
                check(f"point {point} met a reset in the middle within {TRIES} tries", False)
        if releases.now != new and not installed(tools, new):
            return
        releases.took(new)
        slot = whole(cable, tools.work, new, slots)
        if not check(f"      {new} is whole{f' in slot {slot}' if slot else ''}", slot):
            return
        # Reading flash has restarted the board.
        if not check(f"      {new} still runs", until_good(line, time.monotonic()) == (new, GOOD)):
            return
    if releases.number > plain:
        power_cuts.keeps_the_epoch(tools, cable, releases.now, f"below-{releases.now}")
    print("\nresets at each point, with the power on:")
    for point, _ in sorted(plan):
        print(f"  {point:2}  {NAMES[point]}: {', '.join(met.get(point, ['none']))}")


def one(tools, releases, point, way, skip, percent):
    """One end at a point. Returns what the device said, or None after a failure."""
    line, check, old, new = tools.line, tools.check, releases.now, releases.next(point)
    update = Update(tools, new)
    found = update.reach(point, way, skip, percent)
    update.stop()
    if not check(f"it comes to point {point} ({WAYS[way]})", found, update.said):
        return None
    when, word, text = found
    word = word.decode()
    if word == "rst:0x":
        reset = when
        if tools.real and not check("      the watchdog ended it, and nothing else", "rst:0x8 " in text, text):
            return None
    else:
        if word == "over and over":
            time.sleep(random.uniform(0.3, 1.5))
        line.device.reset()
        # What the chip sent before may still be on its way.
        reset = time.monotonic() + 0.05
    awake(tools, reset)
    version, state = line.running(reset)
    expected = allowed(point, "a" if word == "missed" else way, old, new)
    trial = " on trial" if state == ON_TRIAL else ""
    if not check(f"      {text.removeprefix('cut points: ')}. Then {version or 'nothing'} runs{trial}",
                 (version, state) in expected, f"state {state}, and not one of {expected}"):
        return None
    if not settings_good(tools, reset):
        return None
    version, state = until_good(line, reset)
    if not check(f"      {version} stays", state == GOOD and version in (old, new)):
        return None
    releases.took(version)
    return word


def pull(tools, plain, points, slots):
    """The points that real power has not met yet, or the given ones."""
    line, check = tools.line, tools.check
    cable = power_cuts.cable_of(tools)
    person = type(cable) is power_cuts.Cable
    cut = "cut" if person else "stop"
    points = [point for point, _ in PLAN if point in (points or PULL)]
    say(f"You will pull the USB cable {len(points)} times. Hold it at the board, so that the plug comes out there.\n"
        "      Nothing else may give the board power. There is no countdown and no hurry: the device waits for you.\n"
        "      Pull within 50 seconds after each PULL THE CABLE NOW. It takes about a minute for each time.")
    if not check("0.0.1 runs", line.running(0) == ("0.0.1", GOOD)):
        return None
    releases, met, spare = Releases(plain), [], SPARE
    left = list(points)
    while left:
        point = left[0]
        # Nothing is written at these.
        way = "b" if point in (3, 7, 8) else "r"
        old, new = releases.now, releases.next(point)
        others = cable.ports() - {cable.port}
        say(f"{cut.capitalize()} {len(met) + 1} of {len(points)}, point {point}: {NAMES[point]}.\n"
            f"      The update to {new} starts. Do not pull yet.")
        update = Update(tools, new)
        found = update.reach(point, way, 0, 50)
        update.stop()
        if not check(f"it comes to point {point} ({WAYS[way]})", found, update.said):
            return None
        try:
            ask(cable, "pull", "PULL THE CABLE NOW", lambda: not cable.connected())
            cable.close()
            # It stops by itself, to spare the flash.
            late = line.line(b"done over and over", update.begin, 0) is not None
            plugged = plug_in(tools, cable, others)
        except Unanswered as e:
            print(f"nobody did it within {power_cuts.PATIENCE // 60} minutes: {e}")
            break
        if plugged is None:
            return None
        awake(tools, plugged)
        version, state = line.running(plugged)
        trial = " on trial" if state == ON_TRIAL else ""
        if not check(f"{cut} {len(met) + 1}, point {point}: then {version or 'nothing'} runs{trial}",
                     (version, state) in allowed(point, way, old, new, person), f"state {state}"):
            return None
        if not settings_good(tools, plugged):
            return None
        until_good(line, plugged)
        version, _ = line.running(time.monotonic())
        slot = whole(cable, tools.work, version, slots)
        if not check(f"      {version} is whole{f' in slot {slot}' if slot else ''}", slot):
            return None
        # Reading flash has restarted the board.
        until_good(line, time.monotonic())
        if version != new and not installed(tools, new):
            return None
        releases.took(new)
        if late:
            print("      It had stopped to write before, so this one does not count", flush=True)
            spare -= 1
            if spare < 0:
                break
        else:
            met.append(point)
            left.pop(0)
    if releases.number > plain:
        power_cuts.keeps_the_epoch(tools, cable, releases.now, f"below-{releases.now}")
    print(f"\n{cut}s that count: " + (", ".join(f"point {point} ({NAMES[point]})" for point in met) or "none"), flush=True)
    if left:
        return types.SimpleNamespace(text="INCONCLUSIVE, because no cut met " + ", ".join(f"point {p}" for p in left),
                                     status=3)
    return None
