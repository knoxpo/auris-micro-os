"""Stands between the board and `auris-phone`, which plays the phone. Called by mac_phone_test.sh, through listen.sh.
Shows what both say, and presses BOOT when `auris-phone` asks for it: the USB cable has a line that pulls the same pin.
Arguments: port, 1 to reset first, seconds for everything, and the program with its arguments.

A line of the program that starts with @ is for this script. It answers `done`, or `failed` with a reason:
@press     presses BOOT, and waits until the device says that a phone can pair
@press 40  the same, but it has to happen within so many seconds
@hold      holds BOOT until the device has started again
@restart   resets the chip, and waits until the device has started. Its phones stay
@left      waits until the device has noticed that the phone is gone
@connected waits until the device says that a phone is connected
@stay 3600 waits so many seconds, and fails if a connection ends before that
@left 1    the same while another phone may be connected, which is then left

Any other start of the device is a failure. Its last line is "phone test done, FAILED" after every failure."""
import os, re, select, signal, subprocess, sys, termios, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import serial_port, test_log

READY = r"hold BOOT for 10 seconds to remove all phones"
PRESSED = r"a new phone can pair for 60 seconds"
# The chip restarts before its last line, "factory reset: Ok(())", is out. So the restart is what can be seen.
RESTARTED = r"rst:0x3 \(SW_RESET\)"
NOT_RESET = r"factory reset: E.*"
# Each start prints both, first the one of the ROM.
ROM, BANNER = r"rst:0x[0-9a-f]+ ", r"Auris bootloader "
CONNECTED, LEFT = r"^connected$", r"^the connection has ended: "
FAILED = "phone test done, FAILED"
# So long the device needs to notice, at most. After that, the person has to press.
CABLE_SECONDS, PERSON_SECONDS, LEFT_SECONDS = 4, 90, 40


def show(text):
    # At once, also if somebody saves it with a pipe.
    print(text, flush=True)


class Lines:
    """Joins bytes to lines."""

    def __init__(self):
        self.rest = b""

    def put(self, data):
        *whole, self.rest = (self.rest + data).split(b"\n")
        return [line.decode("utf-8", "replace").replace("\r", "") for line in whole]


class Device:
    def __init__(self, fd, show=show):
        self.fd, self.show = fd, show
        self.lines, self.new = Lines(), []
        # What a planned start still has to print, and the first thing that went wrong.
        self.planned, self.crash = [ROM, BANNER], None
        # How many connections are open. None if there was none since the last order to look.
        self.open = None
        # How many have ended that nobody has asked for yet.
        self.ended = 0

    def move(self, data):
        for line in self.lines.put(data):
            line = "".join(c for c in line if c.isprintable())
            self.show(f"  device | {line}")
            self.new.append(line)
            self.crash = self.crash or self.wrong(line)
            if re.search(CONNECTED, line):
                self.open = (self.open or 0) + 1
            elif re.search(LEFT, line) and self.open:
                self.open -= 1
                self.ended += 1

    def wrong(self, line):
        """Why this line may not come, or None."""
        if found := test_log.crashes(line.encode()) or re.findall(NOT_RESET, line):
            return found[0]
        if not re.search(f"{ROM}|{BANNER}", line):
            return None
        self.open = None
        for number, part in enumerate(self.planned):
            if re.search(part, line):
                self.planned = self.planned[number + 1 :]
                return None
        return f"a restart that was not planned: {line}"

    def wait(self, text, seconds, meanwhile=lambda: None):
        """The first new line with this text. It and all before it are not new any more. None if it does not come, or if the
        device crashes."""
        end = time.monotonic() + seconds
        while True:
            while self.new:
                if found := re.search(text, self.new.pop(0)):
                    return found
            if self.crash or time.monotonic() > end:
                return None
            self.move(serial_port.read(self.fd, 0.05))
            meanwhile()

    def boot(self, down):
        # RTS stays off, or the chip would reset.
        serial_port.line(self.fd, termios.TIOCM_DTR, down)


def tell(text):
    print(f"\n>>> {text}\n", flush=True)


def press(device, within=None):
    end = time.monotonic() + (PERSON_SECONDS if within is None else within)
    device.new.clear()
    device.boot(True)
    found = device.wait(PRESSED, 0.3)
    device.boot(False)
    if found or device.wait(PRESSED, min(CABLE_SECONDS, end - time.monotonic())):
        return None
    left = int(end - time.monotonic())
    if left > 0 and not device.crash:
        tell(f"PLEASE PRESS THE BUTTON BOOT on the board once, within {left} seconds. This board does not take it from the cable.")
        if device.wait(PRESSED, end - time.monotonic()):
            return None
    return device.crash or "nobody has pressed BOOT in time"


def hold(device):
    print("holding BOOT through the cable for 10 seconds, so that the device forgets all phones", flush=True)
    device.new.clear()
    device.planned = [RESTARTED, BANNER]
    device.boot(True)
    found = device.wait(RESTARTED, 10 + CABLE_SECONDS)
    device.boot(False)
    if not found and not device.crash:
        tell("PLEASE HOLD THE BUTTON BOOT on the board for 10 seconds. This board does not take it from the cable.")
        found = device.wait(RESTARTED, PERSON_SECONDS)
    if not found:
        return device.crash or "the device was not reset"
    if not device.wait(READY, 15):
        return device.crash or "the device did not start again"
    device.planned = []
    return device.crash


def left(device, others=0):
    # An older connection may have ended long ago, for example if the first try to connect failed.
    end = time.monotonic() + LEFT_SECONDS
    # With another phone that has left before, a free place alone does not say that this one is gone too.
    gone = lambda: device.open is not None and device.open <= others and (not others or device.ended)
    while not gone() and not device.crash and time.monotonic() < end:
        device.wait(LEFT, end - time.monotonic())
    if gone():
        device.ended = max(0, device.ended - 1) if others else 0
        # The other phone may have left too, and still ask for that.
        if not others:
            device.open = None
        return None
    return device.crash or "the device has not noticed that the phone is gone"


def connected(device):
    if device.open or device.wait(CONNECTED, PERSON_SECONDS):
        return None
    return device.crash or "no phone has connected"


def stay(device, seconds):
    if not device.open:
        return device.crash or "no phone is connected"
    started = time.monotonic()
    device.new.clear()
    if device.wait(LEFT, seconds):
        return f"the connection has ended after {time.monotonic() - started:.0f} seconds"
    return device.crash


def restart(device):
    device.new.clear()
    device.planned = [ROM, BANNER]
    serial_port.line(device.fd, termios.TIOCM_RTS, True)
    time.sleep(0.1)
    serial_port.line(device.fd, termios.TIOCM_RTS, False)
    if not device.wait(READY, 15):
        return device.crash or "the device did not start again"
    device.planned = []
    return device.crash


ORDERS = {"@press": press, "@hold": hold, "@left": left, "@restart": restart, "@connected": connected}


def obey(device, line):
    """Gives why it did not work, or None."""
    order, *number = line.split(" ")
    if order == "@press" and len(number) == 1 and number[0].isdecimal():
        return press(device, int(number[0]))
    if order == "@stay" and len(number) == 1 and number[0].isdecimal():
        return stay(device, int(number[0]))
    if line == "@left 1":
        return left(device, 1)
    return ORDERS[order](device) if order in ORDERS and not number else f"no such order: {line}"


def run(device, command, seconds):
    """Gives the exit code."""
    end = time.monotonic() + seconds
    if not device.wait(READY, 15) or device.crash:
        show(f"FAIL {device.crash or 'the example connect does not run on the board'}")
        show(FAILED)
        return 1
    device.planned = []
    tool = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, start_new_session=True)
    lines, why, last = Lines(), None, None
    try:
        while why is None:
            out = tool.stdout.fileno()
            if select.select([out], [], [], 0)[0]:
                data = os.read(out, 4096)
                if not data:
                    break
                for line in lines.put(data):
                    if not line.startswith("@"):
                        last = line
                        show(line)
                        continue
                    problem = obey(device, line)
                    answer = f"failed {problem}" if problem else "done"
                    try:
                        tool.stdin.write(f"{answer}\n".encode())
                        tool.stdin.flush()
                    except BrokenPipeError:
                        pass
            device.move(serial_port.read(device.fd, 0.05))
            why = device.crash
            if not why and time.monotonic() > end:
                why = f"it took longer than {seconds:g} seconds"
    finally:
        try:
            # A second to take the last answer: without it, what failed may never be said by the program.
            code = tool.wait(timeout=1 if why else 5)
        except subprocess.TimeoutExpired:
            os.killpg(tool.pid, signal.SIGTERM)
            code = tool.wait()
    # The last lines of the device.
    device.wait("$^", 0.5)
    why = why or device.crash
    if not why and code and last != FAILED:
        why = f"the program for the phone ended with {code}"
    if why:
        show(f"FAIL {why}")
        show(FAILED)
    return 1 if why or code else 0


if __name__ == "__main__":
    port, reset, seconds = sys.argv[1], sys.argv[2] == "1", float(sys.argv[3])
    try:
        fd = serial_port.open_port(port)
        try:
            serial_port.start(fd, reset)
            code = run(Device(fd), sys.argv[4:], seconds)
        finally:
            # A pin that stays low would keep the chip from starting.
            serial_port.line(fd, termios.TIOCM_DTR, False)
    except OSError as error:
        show(f"FAIL the cable or a program did not work: {error}")
        show(FAILED)
        code = 1
    sys.exit(code)
