"""Stands between the board and `auris-phone`, which plays the phone. Called by mac_phone_test.sh, through listen.sh.
Shows what both say, and presses BOOT when `auris-phone` asks for it: the USB cable has a line that pulls the same pin.
Arguments: port, 1 to reset first, seconds for everything, and the program with its arguments.

A line of the program that starts with @ is for this script. It answers `done`, or `failed` with a reason:
@press  presses BOOT, and waits until the device says that a phone can pair
@hold   holds BOOT until the device has forgotten all phones and has started again
@left   waits until the device has noticed that the phone is gone"""
import os, re, select, signal, subprocess, sys, termios, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import serial_port, test_log

READY = r"hold BOOT for 10 seconds to remove all phones"
PRESSED = r"a new phone can pair for 60 seconds"
# The chip restarts before its last line, "factory reset: Ok(())", is out. So the restart is what can be seen.
RESTARTED = r"rst:0x3 \(SW_RESET\)"
LEFT = r"the connection has ended: .*"
# So long the device needs to notice, at most. After that, the person has to press.
CABLE_SECONDS, PERSON_SECONDS = 4, 90


class Lines:
    """Joins bytes to lines."""

    def __init__(self):
        self.rest = b""

    def put(self, data):
        *whole, self.rest = (self.rest + data).split(b"\n")
        return [line.decode("utf-8", "replace").replace("\r", "") for line in whole]


class Device:
    def __init__(self, fd, show=print):
        self.fd, self.show = fd, show
        self.lines, self.new, self.seen = Lines(), [], b""

    def move(self, data):
        self.seen += data
        for line in self.lines.put(data):
            self.show(f"  device | {''.join(c for c in line if c.isprintable())}")
            self.new.append(line)

    def wait(self, text, seconds, meanwhile=lambda: None):
        """The first new line with this text. It and all before it are not new any more. None if it does not come."""
        end = time.monotonic() + seconds
        while True:
            while self.new:
                if found := re.search(text, self.new.pop(0)):
                    return found
            if time.monotonic() > end:
                return None
            self.move(serial_port.read(self.fd, 0.05))
            meanwhile()

    def boot(self, down):
        # RTS stays off, or the chip would reset.
        serial_port.line(self.fd, termios.TIOCM_DTR, down)

    def crash(self):
        found = test_log.crashes(self.seen, b"")
        return found[0] if found else None


def tell(text):
    print(f"\n>>> {text}\n", flush=True)


def press(device):
    device.new.clear()
    device.boot(True)
    found = device.wait(PRESSED, 0.3)
    device.boot(False)
    if found or device.wait(PRESSED, CABLE_SECONDS):
        return None
    tell("PLEASE PRESS THE BUTTON BOOT on the board once. This board does not take it from the cable.")
    return None if device.wait(PRESSED, PERSON_SECONDS) else "nobody has pressed BOOT"


def hold(device):
    print("holding BOOT through the cable for 10 seconds, so that the device forgets all phones", flush=True)
    device.new.clear()
    device.boot(True)
    found = device.wait(RESTARTED, 10 + CABLE_SECONDS)
    device.boot(False)
    if not found:
        tell("PLEASE HOLD THE BUTTON BOOT on the board for 10 seconds. This board does not take it from the cable.")
        found = device.wait(RESTARTED, PERSON_SECONDS)
    if not found:
        return "the device was not reset"
    if crash := device.crash():
        return crash
    if not device.wait(READY, 15):
        return "the device did not start again"
    # That restart was planned.
    device.seen = b""
    return None


def left(device):
    return None if device.wait(LEFT, 40) else "the device has not noticed that the phone is gone"


ORDERS = {"@press": press, "@hold": hold, "@left": left}


def run(device, command, seconds):
    """Gives the exit code."""
    end = time.monotonic() + seconds
    if not device.wait(READY, 15):
        print("FAIL the example connect does not run on the board")
        return 1
    device.seen = b""
    tool = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, start_new_session=True)
    lines, why = Lines(), None
    try:
        while why is None:
            out = tool.stdout.fileno()
            if select.select([out], [], [], 0)[0]:
                data = os.read(out, 4096)
                if not data:
                    break
                for line in lines.put(data):
                    if not line.startswith("@"):
                        print(line, flush=True)
                        continue
                    problem = ORDERS[line](device) if line in ORDERS else f"no such order: {line}"
                    answer = f"failed {problem}" if problem else "done"
                    try:
                        tool.stdin.write(f"{answer}\n".encode())
                        tool.stdin.flush()
                    except BrokenPipeError:
                        pass
            device.move(serial_port.read(device.fd, 0.05))
            why = device.crash()
            if time.monotonic() > end:
                why = f"it took longer than {seconds:g} seconds"
    finally:
        try:
            code = tool.wait(timeout=0 if why else 5)
        except subprocess.TimeoutExpired:
            os.killpg(tool.pid, signal.SIGTERM)
            code = tool.wait()
    # The last lines of the device.
    device.wait("$^", 0.5)
    if why := why or device.crash():
        print(f"FAIL {why}")
        return 1
    return code if code >= 0 else 1


if __name__ == "__main__":
    port, reset, seconds = sys.argv[1], sys.argv[2] == "1", float(sys.argv[3])
    fd = serial_port.open_port(port)
    serial_port.start(fd, reset)
    try:
        sys.exit(run(Device(fd), sys.argv[4:], seconds))
    finally:
        # A pin that stays low would keep the chip from starting.
        serial_port.line(fd, termios.TIOCM_DTR, False)
