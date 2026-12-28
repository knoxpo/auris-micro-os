"""Starts Espressif's emulator with 4 MiB of flash in a file. Used by the tests that need no
board."""
import os, subprocess

FLASH = 4 << 20


def flash_file(folder, image, size):
    """Writes the flash: the image, and behind the `size` bytes of the profile a pattern."""
    name = os.path.join(folder, "flash")
    with open(name, "wb") as f:
        f.write(image.ljust(size, b"\xff") + b"\x55" * (FLASH - size))
    return name


def kept_outside(name, size):
    """Whether nothing behind the profile was written."""
    with open(name, "rb") as f:
        f.seek(size)
        return f.read() == b"\x55" * (FLASH - size)


def start(program, folder, sleep=False, secure_boot=None):
    """Starts the chip with the flash in this folder. Its serial line is the input and output.

    Every instruction takes 4 ns, as if none ever waited. So a run does not depend on how busy this
    computer is, and without input it is the same each time. With `sleep`, a chip that has nothing to
    do waits as long as a real one. Without, it skips that time, but its clock stops while it
    only waits for input.

    With `secure_boot`, the SHA-256 of a public key, the ROM of the emulated chip starts only a
    bootloader that is signed with this key."""
    # The emulated chip has empty eFuses and would be revision 0.0. This file makes it 3.1.
    # It has nothing to do with the eFuses of a real chip.
    fuses = bytearray(124)
    fuses[12:16] = (1 << 15).to_bytes(4, "little")
    fuses[20:24] = (1 << 20 | 1 << 24).to_bytes(4, "little")
    if secure_boot:
        # As Secure Boot v2 has it: the bit that turns it on, and the key in block 2.
        fuses[24:28] = (1 << 5).to_bytes(4, "little")
        fuses[60:92] = secure_boot
    fuse_file = os.path.join(folder, "fuses")
    with open(fuse_file, "wb") as f:
        f.write(fuses)
    return subprocess.Popen(
        [program, "-machine", "esp32", "-display", "none", "-monitor", "none", "-serial", "stdio",
         "-icount", f"shift=2,sleep={'on' if sleep else 'off'}",
         "-drive", f"file={os.path.join(folder, 'flash')},if=mtd,format=raw",
         "-drive", f"file={fuse_file},if=none,format=raw,id=efuse",
         "-global", "driver=nvram.esp32.efuse,property=drive,value=efuse"],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE)
