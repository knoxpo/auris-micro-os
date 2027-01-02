"""Tests the parts of the Mac test that need neither Bluetooth nor a board: how the bridge joins and reads lines, how an app
of macOS is connected with pipes, and what mac_phone.py does with a simulated board. Called by mac_phone_test.sh.
Arguments: auris-phone, its stand-in, the program that reads orders as the bridge does, and the command that starts that
as an app of macOS."""
import contextlib, io, os, pty, select, subprocess, sys, tempfile, textwrap, threading, time, tty

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import mac_phone, serial_port

phone, stand_in, reads, as_app = *sys.argv[1:4], sys.argv[4:]
failed = []


def check(passed, name):
    print(f"{'ok  ' if passed else 'FAIL'} {name}", flush=True)
    if not passed:
        failed.append(name)


def ask(text, size=0, command=None):
    """What the program understood, and its exit code. `size` splits the text into pieces."""
    program = subprocess.Popen(command or [reads], stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0)
    try:
        for at in range(0, len(text), size or len(text) or 1):
            program.stdin.write(text[at : at + (size or len(text))])
            if size:
                time.sleep(0.0005)
        program.stdin.close()
    except BrokenPipeError:
        pass
    out = program.stdout.read().decode()
    return out, program.wait(timeout=20)


FRAME = bytes(range(256)) + bytes(range(256))
RIGHT = [b"connect", b"write 1 00", b"write 512 " + FRAME.hex().encode(), b"write 3 80a0ff", b"disconnect", b"ask press 40", b"keep 2 00ff", b"kept"]
right = b"".join(line + b"\n" for line in RIGHT)
understood = "".join(f"note {line.decode()}\n" for line in RIGHT), 0
check(all(ask(right, size) == understood for size in (0, 1, 2, 3, 7, 64)), "the bridge reads orders in pieces of any size")
WRONG = [
    b"", b" ", b"connect ", b" connect", b"Connect", b"press", b"write", b"write ", b"write 1", b"write 1 ", b"write 0 ",
    b"write 1 0", b"write 1 000", b"write 2 00", b"write 1 0000", b"write 1 0A", b"write 1 0g", b"write 1  00",
    b"write 01 00", b"write +1 00", b"write -1 00", b"write 1 00 ", b"write 513 " + b"00" * 513, b"write 1 00\r",
    b"write 1 \xc3\xa9", b"\xff", b"connect\0", b"write 99999999999999999999 00", b"x" * 1100, b"x" * 1101,
]
for wrong in WRONG:
    out, code = ask(b"connect\n" + wrong + b"\nconnect\n")
    if code != 1 or not out.startswith("note connect\nfailed ") or out.count("\n") != 2:
        check(False, f"the bridge refuses {wrong[:40]!r}: {out!r}")
check(not failed, f"the bridge stops at each of {len(WRONG)} wrong lines")
cuts = [ask(right[:end]) for end in range(1, 40) if right[end - 1 : end] != b"\n"]
check(all(code == 1 and "in the middle of a line" in out for out, code in cuts), "the bridge notices a cut line")
check("too long" in ask(b"0" * 5000, 1000)[0], "the bridge does not collect a line that never ends")
check(ask(right, 0, as_app) == understood, "an app of macOS gets and gives lines through pipes")


READY = "hold BOOT for 10 seconds to remove all phones"
# A start that says nothing of a panic.
BROWNOUT = f"ets Jul 29 2019 12:21:46\n\nrst:0xf (RTCWDT_BROWN_OUT_RESET),boot:0x13\nAuris bootloader 0.0.1\n{READY}"


class Board:
    """A simulated board. `cable` says whether DTR reaches its button."""

    def __init__(self, cable=True, resets=True, press="", later="", hold="", start=""):
        """The device prints `press` and then `later` a moment after its button, `hold` before it restarts, and `start` in
        its first start."""
        self.ours, self.theirs = pty.openpty()
        tty.setraw(self.theirs)
        tty.setraw(self.ours)
        os.set_blocking(self.theirs, False)
        self.cable, self.resets = cable, resets
        self.on_press, self.later, self.on_hold, self.on_start = press, later, hold, start
        self.down_since, self.shown = None, []

    def print(self, text):
        os.write(self.ours, text.replace("\n", "\r\n").encode() + b"\r\n")

    def start(self):
        self.print("ets Jul 29 2019 12:21:46\n\nrst:0x1 (POWERON_RESET),boot:0x13 (SPI_FAST_FLASH_BOOT)")
        self.print("Auris bootloader 0.0.1")
        if self.on_start:
            self.print(self.on_start)
        self.print(READY)

    def line(self, _fd, _name, on):
        if on:
            self.down_since = time.monotonic()
            if self.cable:
                self.print("a new phone can pair for 60 seconds")
                if self.on_press:
                    threading.Timer(0.2, self.print, [self.on_press]).start()
                if self.later:
                    threading.Timer(0.7, self.print, [self.later]).start()
                # The simulated 10 seconds are short.
                threading.Timer(0.6, self.long).start()
        else:
            self.down_since = None

    def long(self):
        if self.down_since and self.resets:
            if self.on_hold:
                self.print(self.on_hold)
            # As on the real board, where the first line is cut.
            self.print("faets Jul 29 2019 12:21:46")
            self.print("rst:0x3 (SW_RESET),boot:0x13 (SPI_FAST_FLASH_BOOT)")
            self.print(f"Auris bootloader 0.0.1\n{READY}")


def run(command, person=None, after=0.3, **board):
    """Runs mac_phone.py with this program and a simulated board. Gives its exit code and the board. `person` is what the
    device prints so long after the person was asked for something."""
    board = Board(**board)
    serial_port.line = board.line
    board.start()
    tell = mac_phone.tell

    def ask_person(text):
        tell(text)
        if person:
            threading.Timer(after, board.print, [person]).start()

    mac_phone.tell = ask_person
    # What it asks from the person is not meant for who reads this test.
    with contextlib.redirect_stdout(io.StringIO()) as said:
        code = mac_phone.run(mac_phone.Device(board.theirs, board.shown.append), command, 30)
    mac_phone.tell = tell
    board.said = said.getvalue()
    return code, board


def fails(result, why):
    """Whether it was a failure for this reason, with the promised last line."""
    code, *_, board = result
    lines = board.said.splitlines()
    return code == 1 and lines[-1] == "phone test done, FAILED" and any(l.startswith("FAIL ") and why in l for l in lines)


def with_board(orders, **board):
    """The same with a program that gives these orders. Gives its answers too."""
    with tempfile.TemporaryDirectory() as folder:
        heard = os.path.join(folder, "heard")
        tool = f"""
            import sys
            heard = open({heard!r}, "w")
            for order in {orders!r}:
                print(order, flush=True)
                heard.write(sys.stdin.readline())
                heard.flush()
        """
        code, board = run([sys.executable, "-I", "-c", textwrap.dedent(tool)], **board)
        # Without a good start of the board, the program does not start either.
        return code, open(heard).read().splitlines() if os.path.exists(heard) else None, board


mac_phone.CABLE_SECONDS, mac_phone.PERSON_SECONDS = 1, 3
code, answers, board = with_board(["@hold", "@press", "@press"])
check((code, answers) == (0, ["done"] * 3) and board.down_since is None, "the cable presses and holds BOOT, and lets go")
check(any("SW_RESET" in line for line in board.shown), "what the device says is shown")
code, answers, board = with_board(["@press"], person="a new phone can pair for 60 seconds", cable=False)
check((code, answers) == (0, ["done"]) and "PLEASE PRESS THE BUTTON" in board.said, "if the cable does not reach BOOT, the person presses it")
_, answers, _ = with_board(["@press"], cable=False)
check(answers == ["failed nobody has pressed BOOT in time"], "if nobody presses it, the phone hears that")
_, answers, _ = with_board(["@hold"], resets=False)
check(answers == ["failed the device was not reset"], "without a restart, the device has forgotten nothing")
mac_phone.PERSON_SECONDS = 8
_, answers, board = with_board(["@press 3"], person="a new phone can pair for 60 seconds", after=2, cable=False)
check(answers == ["failed nobody has pressed BOOT in time"] and "within 1 seconds" in board.said,
      "while the phone is connected, a press that comes too late does not count, and the person hears how long it may take")
mac_phone.PERSON_SECONDS = 3
_, answers, _ = with_board(["@press 0"])
check(answers == ["done"], "the cable is fast enough also at the last moment")
ENDED = "the connection has ended: Disconnected(1)"
code, answers, _ = with_board(["@press", "@left"], press="connected", later=ENDED)
check((code, answers) == (0, ["done", "done"]), "it waits until the device has noticed that the phone is gone")
mac_phone.LEFT_SECONDS = 1
FIRST_TRY = f"connected\n{ENDED}\nconnected"
code, answers, _ = with_board(["@press", "@left"], press=FIRST_TRY, later=ENDED)
check((code, answers) == (0, ["done", "done"]), "also after a first try that did not work")
gone = "failed the device has not noticed that the phone is gone"
for said, name in (FIRST_TRY, "the end of an earlier connection"), ("connected\nconnected\n" + ENDED, "the end of only one of two"), ("", "nothing"):
    _, answers, _ = with_board(["@press", "@left"], press=said)
    check(answers == ["done", gone], f"{name} does not count as the end of this one")
code, answers, _ = with_board(["@press", "@left 1", "@left 1"], press="connected\nconnected", later=f"{ENDED}\n{ENDED}")
check((code, answers) == (0, ["done"] * 3), "with two phones, each hears that the device has noticed its end")
_, answers, _ = with_board(["@press", "@left 1"], press="connected\nconnected")
check(answers == ["done", gone], "and not before one of them is gone")
_, answers, _ = with_board(["@press", "@left 1", "@left 1"], press=f"connected\nconnected\n{ENDED}")
check(answers == ["done", "done", gone], "the end of one phone does not count as the end of the other one too")
code, answers, _ = with_board(["@press", "@connected", "@stay 1"], press="connected")
check((code, answers) == (0, ["done"] * 3), "it waits for a phone, and sees that it stays")
_, answers, _ = with_board(["@press", "@connected", "@stay 3"], press="connected", later=ENDED)
check(answers[:2] == ["done", "done"] and answers[2].startswith("failed the connection has ended after "), "and that it does not stay")
_, answers, _ = with_board(["@stay 1"])
check(answers == ["failed no phone is connected"], "without a phone, nothing stays")
for order in "@what", "@stay", "@stay x", "@left 2", "@press x", "@press 1 2", "@hold 3", "@press ":
    _, answers, _ = with_board([order])
    check(answers == [f"failed no such order: {order}"], f"the order {order!r} is refused")

mac_phone.LEFT_SECONDS = 3
press_order, left_order, limits = mac_phone.press, mac_phone.left, []


def note_limit(device, within=None):
    limits.append(within)
    return press_order(device, within)


lefts = []


def leave(device):
    """This board does not know of the connection of the stand-in, so the test says it."""
    lefts.append(0)
    board = serial_port.line.__self__
    board.print("connected")
    threading.Timer(0.3, board.print, [ENDED]).start()
    return left_order(device)


mac_phone.press, mac_phone.ORDERS["@press"], mac_phone.ORDERS["@left"] = note_limit, note_limit, leave
code, board = run([phone, stand_in, "pressed"])
check(code == 0 and board.said.endswith("\nphone test done over the radio, all passed\n"), "auris-phone gets the button from it")
check(len(limits) == 3 and limits[0] is None and 30 <= limits[1] <= 44 and limits[2] is None,
      f"it says how long the button may take only while it is connected: {limits}")
before = len(lefts)
code, board = run([phone, "--stay", "1", "1", stand_in, "pressed"])
check(code == 0 and "it has lasted 1 seconds" in board.said and before and len(lefts) == 2 * before,
      "one long connection asks nothing of the Mac, because the app is alone in it")
check(fails(run([phone, stand_in, "pressed"], cable=False), "the device was not reset"), "auris-phone hears why it does not work")
for when in range(1, 4):
    # At each press in turn. Right after the first one, the phone connects.
    count = iter(range(1, 9))

    def press_and_restart(device, within=None):
        problem = press_order(device, within)
        if next(count) == when:
            serial_port.line.__self__.print(BROWNOUT)
        return problem

    mac_phone.press = mac_phone.ORDERS["@press"] = press_and_restart
    result = run([phone, stand_in, "pressed"])
    check(fails(result, "a restart that was not planned: rst:0xf"), f"a restart without a panic after press {when} is a failure")
mac_phone.press = mac_phone.ORDERS["@press"] = press_order
mac_phone.ORDERS["@left"] = left_order

mac_phone.CABLE_SECONDS, mac_phone.PERSON_SECONDS = 1, 1
check(fails(with_board(["@press"], press="panic: a test"), "panic: a test"), "a crash of the device is a failure")
check(fails(with_board(["@press"], press=BROWNOUT), "a restart that was not planned: rst:0xf"), "so is a restart without a panic")
check(fails(with_board(["@press"], press="Auris bootloader 0.0.1"), "a restart that was not planned"), "also if the line of the ROM is damaged")
check(fails(with_board(["@hold", "@press"], press=BROWNOUT), "a restart that was not planned: rst:0xf"), "and one before the planned one")
result = with_board([], start=BROWNOUT)
check(fails(result, "a restart that was not planned: rst:0xf"), "and one in the first start")
check(result[1] is None, "after which the phone does not begin")
result = with_board(["@hold"], hold="factory reset: Err(Flash)")
check(fails(result, "factory reset: Err(Flash)") and result[1] == ["failed factory reset: Err(Flash)"], "a factory reset that says that it failed is a failure")
check(with_board(["@hold"], hold="factory reset: Ok(())")[0] == 0, "one that worked is none")
check(fails(run([sys.executable, "-I", "-c", "raise SystemExit(3)"]), "ended with 3"), "a program that ends without a word is a failure")

# Two phones at once: the second program starts when the first one has left, and the answers go to who asked.
DONE = "phone test done over the radio, all passed"
def two(user, owner):
    user, owner = ([sys.executable, "-I", "-c", textwrap.dedent(program)] for program in (user, owner))
    return run([sys.executable, "-I", "scripts/two_phones.py", "true", "--", *user, "--", "true", "--", *owner])
BESIDE = "print('Two phones at once'); print('ok   connected'); "
BEHIND = BESIDE + "print('app: it is in the background', flush=True); "
LEAVES = BEHIND + f"print('@left', flush=True); assert input() == 'done'; print({DONE!r})"
JOINS = "print('@press', flush=True); assert input() == 'done'; print('joined', flush=True); "
asked = []
mac_phone.ORDERS["@left"], left_one = lambda device: asked.append(0), mac_phone.left
mac_phone.left = lambda device, others: asked.append(others)
code, board = two(JOINS + "print('@left', flush=True); assert input() == 'done'; " + LEAVES, LEAVES + "; print('The app terminated with the exit code 0.')")
said = board.said.splitlines()
check(code == 0 and sorted(asked) == [0, 1, 1] and said[-1] == "phone test done with two phones at once and both apps in the background, all passed", f"two programs for two phones run at the same time: {asked}")
check("Android | joined" in said and f"iPhone | {DONE}" in said, "each line says which phone it is from")
check(fails(two(JOINS + LEAVES, BEHIND + "print('FAIL no')"), "iPhone: its test did not pass"), "one that does not pass is a failure")
for why, places in [("never was there", BESIDE), ("came back to the front", BEHIND + "print('app: it is in front'); ")]:
    found = two(JOINS + LEAVES, places + f"print({DONE!r})")
    check(fails(found, "iPhone: its app was not in the background until the end"), f"an app that {why} is a failure")
code, board = two(BEHIND + "print('FAIL no')", LEAVES)
check(fails((code, board), "Android: its test did not pass") and "iPhone" not in board.said, "if the first one does not join, the second one does not start")
mac_phone.left, mac_phone.ORDERS["@left"] = left_one, left_order

# An iPhone that is alone for a long time. Here, `xcrun` only knows the log that the app would have written.
def alone(log, starts=True):
    with tempfile.TemporaryDirectory() as folder:
        tool = os.path.join(folder, "xcrun")
        with open(tool, "w") as file:
            file.write(f"#!{sys.executable}\nimport sys\nif 'copy' in sys.argv: open(sys.argv[-1], 'w').write({log!r})\nsys.exit({int(not starts)})\n")
        os.chmod(tool, 0o755)
        program = f"""
            import os, sys
            sys.path.insert(0, "scripts")
            os.environ["PATH"] = {folder!r} + ":" + os.environ["PATH"]
            import iphone_alone
            iphone_alone.PROOF_SECONDS = iphone_alone.AGAIN_SECONDS = 0.1
            iphone_alone.FETCH_SECONDS = 0.5
            sys.argv[1:] = ["phone", "1"]
            iphone_alone.main()
        """
        return run([sys.executable, "-I", "-c", textwrap.dedent(program)], start="connected")
HELD = "ok   it has lasted 21 seconds, with 9 answers"
AWAY = "     app: it is in front\n     app: it is in the background\n"
code, board = alone(AWAY + HELD + "\n")
check(code == 0 and board.said.splitlines()[-1] == "phone test done in the background, connected for 1 seconds without a break, all passed", "an iPhone stays connected while it is alone")
stays, mac_phone.stay = mac_phone.stay, lambda *_: "the connection has ended after 1 seconds"
check(fails(alone(AWAY + HELD + "\n"), "ended after 1 seconds"), "if the board has lost it, the app cannot say otherwise")
mac_phone.stay = stays
check(fails(alone(AWAY + HELD + "\n", starts=False), "the test app did not start"), "an app that does not start is a failure")
check(fails(alone(AWAY + "FAIL no\nphone test done, FAILED\n"), "the app does not say that it has held"), "so is one that did not pass")
check(fails(alone(AWAY), "the app does not say that it has held"), "and one that never ends")
check(fails(alone(AWAY + "     app: it is in front\n" + HELD + "\n"), "not in the background until the end"), "and one that came back to the front")

# What run.sh sends its output through. Without a terminal, `tr` would keep the lines until the end.
filter = subprocess.Popen(["bash", "-c", ". scripts/env.sh && printable"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0)
# The shell needs a moment to start.
filter.stdin.write(b"\x01press\xff BOOT\r\n")
came = select.select([filter.stdout], [], [], 20)[0]
check(came and os.read(filter.stdout.fileno(), 100) == b"press BOOT\n", "what the person has to do is there at once, also in a pipe")
filter.stdin.close()
filter.wait(timeout=20)

print("FAIL" if failed else "ok   all of it without Bluetooth, and without a board")
sys.exit(1 if failed else 0)
