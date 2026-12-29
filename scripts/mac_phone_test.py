"""Tests the parts of the Mac test that need neither Bluetooth nor a board: how the bridge joins and reads lines, how an app
of macOS is connected with pipes, and what mac_phone.py does with a simulated board. Called by mac_phone_test.sh.
Arguments: auris-phone, its stand-in, the program that reads orders as the bridge does, and the command that starts that
as an app of macOS."""
import contextlib, io, os, pty, subprocess, sys, tempfile, textwrap, threading, time, tty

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
RIGHT = [b"connect", b"write 1 00", b"write 512 " + FRAME.hex().encode(), b"write 3 80a0ff", b"disconnect"]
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


class Board:
    """A simulated board. `cable` says whether DTR reaches its button."""

    def __init__(self, cable=True, resets=True, panics=False, leaves=False):
        self.ours, self.theirs = pty.openpty()
        tty.setraw(self.theirs)
        tty.setraw(self.ours)
        os.set_blocking(self.theirs, False)
        self.cable, self.resets, self.panics = cable, resets, panics
        self.down_since, self.shown = None, []
        if leaves:
            self.leave()

    def print(self, text):
        os.write(self.ours, text.encode() + b"\r\n")

    def leave(self):
        """Again and again, because this board does not know when."""
        self.print("the connection has ended: Disconnected(1)")
        again = threading.Timer(0.3, self.leave)
        again.daemon = True
        again.start()

    def start(self):
        self.print("Auris bootloader 0.0.1")
        self.print("hold BOOT for 10 seconds to remove all phones")

    def line(self, _fd, _name, on):
        if on:
            self.down_since = time.monotonic()
            if self.cable:
                self.print("panic: a test" if self.panics else "a new phone can pair for 60 seconds")
                # The simulated 10 seconds are short.
                threading.Timer(0.6, self.long).start()
        else:
            self.down_since = None

    def long(self):
        if self.down_since and self.resets:
            # As on the real board, where the first line is cut.
            self.print("faets Jul 29 2019 12:21:46")
            self.print("rst:0x3 (SW_RESET),boot:0x13 (SPI_FAST_FLASH_BOOT)")
            self.start()


def run(command, person=None, **board):
    """Runs mac_phone.py with this program and a simulated board. Gives its exit code and the board."""
    board = Board(**board)
    serial_port.line = board.line
    board.start()
    if person:
        threading.Timer(1.5, board.print, [person]).start()
    # What it asks from the person is not meant for who reads this test.
    with contextlib.redirect_stdout(io.StringIO()) as board.said:
        code = mac_phone.run(mac_phone.Device(board.theirs, board.shown.append), command, 30)
    return code, board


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
        return code, open(heard).read().splitlines(), board


mac_phone.CABLE_SECONDS, mac_phone.PERSON_SECONDS = 1, 3
code, answers, board = with_board(["@hold", "@press", "@press"])
check((code, answers) == (0, ["done"] * 3) and board.down_since is None, "the cable presses and holds BOOT, and lets go")
check(any("SW_RESET" in line for line in board.shown), "what the device says is shown")
code, answers, board = with_board(["@press"], person="a new phone can pair for 60 seconds", cable=False)
check((code, answers) == (0, ["done"]) and "PLEASE PRESS THE BUTTON" in board.said.getvalue(), "if the cable does not reach BOOT, the person presses it")
_, answers, _ = with_board(["@press"], cable=False)
check(answers == ["failed nobody has pressed BOOT"], "if nobody presses it, the phone hears that")
_, answers, _ = with_board(["@hold"], resets=False)
check(answers == ["failed the device was not reset"], "without a restart, the device has forgotten nothing")
code, answers, _ = with_board(["@press", "@left"], person="the connection has ended: Disconnected(1)")
check((code, answers) == (0, ["done", "done"]), "it waits until the device has noticed that the phone is gone")
_, answers, _ = with_board(["@what"])
check(answers == ["failed no such order: @what"], "an unknown order is refused")
code, board = run([phone, stand_in, "pressed"], leaves=True)
check(code == 0 and "phone test done over the radio, all passed" in board.said.getvalue(), "auris-phone gets the button from it")
code, board = run([phone, stand_in, "pressed"], leaves=True, cable=False)
check(code == 1 and "FAIL the device was not reset" in board.said.getvalue(), "auris-phone hears why it does not work")
mac_phone.CABLE_SECONDS, mac_phone.PERSON_SECONDS = 0.2, 0.2
check(with_board(["@press"], panics=True)[0] == 1, "a crash of the device is a failure")

print("FAIL" if failed else "ok   all of it without Bluetooth, and without a board")
sys.exit(1 if failed else 0)
