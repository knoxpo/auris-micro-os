"""Runs a flash image in Espressif's emulator and prints its serial output.
Arguments: emulator, image, seconds at most, stop text.
With a stop text, it fails if that never came or if a test failed. Skipped tests are counted."""
import os, re, select, subprocess, sys, tempfile, time

qemu, image, seconds = sys.argv[1], sys.argv[2], float(sys.argv[3])
stop = sys.argv[4].encode() if len(sys.argv) > 4 else None

# The emulated chip has empty eFuses and would be revision 0.0. This file makes it 3.1.
# It has nothing to do with the eFuses of a real chip.
fuses = bytearray(124)
fuses[12:16] = (1 << 15).to_bytes(4, "little")
fuses[20:24] = (1 << 20 | 1 << 24).to_bytes(4, "little")

with tempfile.TemporaryDirectory() as folder:
    flash_file, fuse_file = os.path.join(folder, "flash"), os.path.join(folder, "fuses")
    with open(image, "rb") as f:
        flash = f.read()
    with open(flash_file, "wb") as f:
        f.write(flash.ljust(4 << 20, b"\xff"))
    with open(fuse_file, "wb") as f:
        f.write(fuses)
    # Every instruction takes 4 ns, as if none ever waited. So a run does not depend on how busy
    # this computer is, and is the same each time.
    emulator = subprocess.Popen(
        [qemu, "-machine", "esp32", "-display", "none", "-monitor", "none", "-serial", "stdio",
         "-icount", "shift=2,sleep=off",
         "-drive", f"file={flash_file},if=mtd,format=raw",
         "-drive", f"file={fuse_file},if=none,format=raw,id=efuse",
         "-global", "driver=nvram.esp32.efuse,property=drive,value=efuse"],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE)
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

count = {name: len(re.findall(rb"^%s " % name, seen, re.MULTILINE))
         for name in (b"pass", b"FAIL", b"skip")}
print(f"\nemulator, not hardware: {count[b'pass']} passed, {count[b'FAIL']} failed, "
      f"{count[b'skip']} skipped")
if stop:
    if stop not in seen:
        print(f"FAIL the text \"{stop.decode()}\" never came")
    sys.exit(1 if stop not in seen or count[b"FAIL"] or b"done, FAILED" in seen else 0)
