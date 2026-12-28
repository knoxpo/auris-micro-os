"""Prints the board's serial output. Arguments: port, 1 to reset first, seconds, stop text.
With a stop text, it fails if that never came, if a test failed or was skipped, or if the program
crashed or restarted without a plan. Only the emulator may skip tests."""
import os, re, sys, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import serial_port, test_log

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
failed = re.search(rb"^(FAIL|skip)\b|done, FAILED", seen, re.MULTILINE)
crashes = test_log.crashes(seen, stop) if stop else []
for crash in crashes:
    print(f"\nFAIL {crash}")
sys.exit(1 if stop and (failed or crashes or stop not in seen) else 0)
