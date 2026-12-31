"""Writes a flash image in which slot A was selected for a trial and has not started yet, as after an update.
Arguments: the image, the place of the slot choice, and the new file."""
import sys, zlib

image, place, out = sys.argv[1], int(sys.argv[2], 0), sys.argv[3]
with open(image, "rb") as f:
    flash = bytearray(f.read())
# As crates/boot/src/record.rs writes it: format 1, number 1, slot A. Then three states, none of them set.
record = b"AUSE" + b"".join(n.to_bytes(4, "little") for n in (1, 1, 0))
record += zlib.crc32(record).to_bytes(4, "little") + b"\xff" * 12
flash[place:place + len(record)] = record
with open(out, "wb") as f:
    f.write(flash)
