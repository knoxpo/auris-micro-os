"""Prints the board's serial output. Arguments: port, 1 to reset first, seconds, stop text."""
import os, sys, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import serial_port

port, reset, seconds = sys.argv[1], sys.argv[2] == "1", float(sys.argv[3])
stop = sys.argv[4].encode() if len(sys.argv) > 4 else None

fd = serial_port.open_port(port)
serial_port.start(fd, reset)
seen, end = b"", time.time() + seconds
while time.time() < end:
    data = serial_port.read(fd, 0.1)
    if not data:
        continue
    seen += data
    sys.stdout.write(data.decode("utf-8", "replace").replace("\r", ""))
    sys.stdout.flush()
    if stop and stop in seen:
        end = min(end, time.time() + 0.3)
sys.exit(0 if not stop or stop in seen else 1)
