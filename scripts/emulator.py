"""Runs a flash image in Espressif's emulator and prints its serial output.
Arguments: emulator, image, size of the profile, seconds at most, stop text.
The 4 MiB of flash behind the profile hold a pattern, and it fails if any of that has changed.
With a stop text, it fails if that never came, if a test failed, or if the program crashed or restarted
without a plan. Skipped tests are counted."""
import os, re, select, sys, tempfile, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import qemu, test_log

program, image, size, seconds = sys.argv[1], sys.argv[2], int(sys.argv[3]), float(sys.argv[4])
stop = sys.argv[5].encode() if len(sys.argv) > 5 else None

with tempfile.TemporaryDirectory() as folder:
    with open(image, "rb") as f:
        flash_file = qemu.flash_file(folder, f.read(), size)
    emulator = qemu.start(program, folder)
    out = emulator.stdout.fileno()
    seen, end = b"", time.monotonic() + seconds
    try:
        while (left := end - time.monotonic()) > 0:
            if not select.select([out], [], [], left)[0]:
                break
            data = os.read(out, 4096)
            if not data:
                print(f"\nthe emulator has ended by itself, with status {emulator.wait()}")
                break
            data = bytes(b for b in data if b in b"\t\n" or 32 <= b < 127)
            seen += data
            sys.stdout.write(data.decode())
            sys.stdout.flush()
            if stop and stop in seen:
                end = min(end, time.monotonic() + 0.3)
    finally:
        emulator.kill()
        emulator.wait()
    outside_kept = qemu.kept_outside(flash_file, size)

count = {name: len(re.findall(rb"^%s " % name, seen, re.MULTILINE))
         for name in (b"pass", b"FAIL", b"skip")}
print(f"\nemulator, not hardware: {count[b'pass']} passed, {count[b'FAIL']} failed, "
      f"{count[b'skip']} skipped")
if not outside_kept:
    print(f"FAIL something behind the first {size // 1024} KiB of flash was written")
if stop:
    if stop not in seen:
        print(f"FAIL the text \"{stop.decode()}\" never came")
    crashes = test_log.crashes(seen, stop)
    for crash in crashes:
        print(f"FAIL {crash}")
    sys.exit(1 if not outside_kept or stop not in seen or crashes or count[b"FAIL"] or b"done, FAILED" in seen else 0)
sys.exit(0 if outside_kept else 1)
