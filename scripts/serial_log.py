"""Reads the board's serial output with nothing but the standard library."""
import fcntl, os, select, struct, sys, termios, time

port, reset, seconds = sys.argv[1], sys.argv[2] == "1", float(sys.argv[3])
stop = sys.argv[4].encode() if len(sys.argv) > 4 else None

fd = os.open(port, os.O_RDWR | os.O_NOCTTY | os.O_NONBLOCK)
attrs = termios.tcgetattr(fd)
attrs[0] = attrs[1] = attrs[3] = 0
attrs[2] = termios.CS8 | termios.CREAD | termios.CLOCAL
attrs[4] = attrs[5] = termios.B115200
termios.tcsetattr(fd, termios.TCSANOW, attrs)


def line(name, on):
    fcntl.ioctl(fd, termios.TIOCMBIS if on else termios.TIOCMBIC, struct.pack("I", name))


# DTR off keeps the chip out of download mode. RTS on holds it in reset.
line(termios.TIOCM_DTR, False)
if reset:
    line(termios.TIOCM_RTS, True)
    time.sleep(0.1)
    termios.tcflush(fd, termios.TCIFLUSH)
line(termios.TIOCM_RTS, False)

seen, end = b"", time.time() + seconds
while time.time() < end:
    if select.select([fd], [], [], 0.1)[0]:
        try:
            data = os.read(fd, 4096)
        except BlockingIOError:
            continue
        seen += data
        sys.stdout.write(data.decode("utf-8", "replace").replace("\r", ""))
        sys.stdout.flush()
        if stop and stop in seen:
            end = min(end, time.time() + 0.3)
sys.exit(0 if not stop or stop in seen else 1)
