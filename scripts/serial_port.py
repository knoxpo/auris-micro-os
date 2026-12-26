"""The board's serial port, with nothing but the standard library."""
import fcntl, os, select, struct, termios, time


def open_port(port):
    fd = os.open(port, os.O_RDWR | os.O_NOCTTY | os.O_NONBLOCK)
    try:
        attrs = termios.tcgetattr(fd)
        attrs[0] = attrs[1] = attrs[3] = 0
        attrs[2] = termios.CS8 | termios.CREAD | termios.CLOCAL
        attrs[4] = attrs[5] = termios.B115200
        termios.tcsetattr(fd, termios.TCSANOW, attrs)
    except termios.error as e:
        # Not an OSError by itself. It happens if the adapter goes away at this moment.
        os.close(fd)
        raise OSError(*e.args) from e
    return fd


def line(fd, name, on):
    fcntl.ioctl(fd, termios.TIOCMBIS if on else termios.TIOCMBIC, struct.pack("I", name))


def read(fd, seconds):
    """What has arrived, or nothing after this long."""
    if select.select([fd], [], [], seconds)[0]:
        try:
            return os.read(fd, 4096)
        except BlockingIOError:
            pass
    return b""


def discard_until_quiet(fd):
    """Soon after another program has used the port, macOS delivers the same few bytes many
    times over, which looks like a board that keeps resetting. New data from the chip ends
    that, so the chip must run meanwhile. One that never stops printing is cut off."""
    quiet, end = time.time() + 0.3, time.time() + 3
    while time.time() < min(quiet, end):
        if read(fd, 0.02):
            quiet = time.time() + 0.3


def start(fd, reset):
    """Opening the port turns both lines on, which the board ignores. RTS on with DTR off holds
    the chip in reset. DTR on with RTS off selects download mode at the next reset."""
    if reset:
        discard_until_quiet(fd)
        line(fd, termios.TIOCM_DTR, False)
        time.sleep(0.1)
        termios.tcflush(fd, termios.TCIFLUSH)
        line(fd, termios.TIOCM_RTS, False)
    else:
        # RTS first: the other way round would reset the chip.
        line(fd, termios.TIOCM_RTS, False)
        line(fd, termios.TIOCM_DTR, False)
