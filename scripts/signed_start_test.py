"""The tests of signed start in Espressif's emulator. Called by signed_start_test.sh. Arguments: the
emulator, auris-pack, the folder with keys and builds, the layout, its size, the start of slot A, and
if there is one, the start of slot B and of the slot choice. crates/boot/tests/signed.rs has more cases."""
import os, select, subprocess, sys, tempfile, time, zlib

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import qemu

emulator, pack_program, work, layout = sys.argv[1:5]
size, slot_a, *second = (int(number, 0) for number in sys.argv[5:])
BOOTLOADER = 0x1000
RUNS = b"hello, running for"
WAITS = b"no program can start, waiting for `auris ota recover`"
# The ROM ends with one of these if it does not start the bootloader.
ROM_REFUSES = b"secure boot verification failed"
ROM_AGREES = b"secure boot verification succeeded"
SIGNED_BY = 1280
failed = []


def check(passed, name, seen=b""):
    print(f"{'pass' if passed else 'FAIL'} {name}", flush=True)
    if not passed:
        failed.append(name)
        print("     " + seen.decode(errors="replace").replace("\n", "\n     "))


def pack(*args):
    return subprocess.run([pack_program, *args], check=True, stdout=subprocess.PIPE).stdout


def read(name):
    with open(os.path.join(work, name), "rb") as f:
        return f.read()


def made(command, *args):
    """What this command of auris-pack writes to its last argument."""
    out = os.path.join(work, "made.bin")
    pack(command, *args, out)
    return read("made.bin")


def saved(name, data):
    with open(os.path.join(work, name), "wb") as f:
        f.write(data)
    return f.name


def flip(data, at):
    return data[:at] + bytes([data[at] ^ 1]) + data[at + 1:]


def key(name):
    return os.path.join(work, name + ".pem")


class Device:
    """A chip in a folder. `fuses` is the SHA-256 of the key that its ROM wants, or None."""

    def __init__(self, folder, bootloader, program, fuses=None):
        self.folder, self.fuses = folder, fuses
        self.flash = qemu.flash_file(folder, b"", size)
        self.write(BOOTLOADER, bootloader)
        self.write(slot_a, slot("a", program, "0.0.1"))

    def write(self, start, data):
        with open(self.flash, "r+b") as f:
            f.seek(start)
            f.write(data)

    def bootloader(self, bootloader):
        # All of its region, so that no signature of another one stays.
        room = 0x9000 if layout == "nano" else 0xD000
        self.write(BOOTLOADER, bootloader.ljust(room, b"\xff"))

    def update(self, program, version):
        """What an update leaves: slot A confirmed, and another program in slot B, not yet tried."""
        slot_b, choice = second
        confirmed = bytearray(made("select", "a", "0"))
        confirmed[20:28] = bytes(8)
        self.write(choice, bytes(confirmed).ljust(4096, b"\xff"))
        self.write(slot_b, slot("b", program, version))
        self.write(choice + 4096, made("select", "b", "1").ljust(4096, b"\xff"))

    def start(self):
        """Turns the chip on, and off again when it has said what it does."""
        chip = qemu.start(emulator, self.folder, secure_boot=self.fuses)
        with open(os.path.join(self.folder, "fuses"), "rb") as f:
            fuses = f.read()
        seen, end = b"", time.monotonic() + 120
        # Silence is no refusal, so this waits for one of these texts.
        while not any(text in seen for text in (RUNS, WAITS, ROM_REFUSES)):
            left = end - time.monotonic()
            if left <= 0 or not select.select([chip.stdout], [], [], left)[0]:
                seen += b"\n(nothing more for two minutes)"
                break
            data = os.read(chip.stdout.fileno(), 4096)
            if not data:
                break
            seen += data
        chip.kill()
        chip.wait()
        with open(os.path.join(self.folder, "fuses"), "rb") as f:
            if f.read() != fuses:
                check(False, "nothing writes the fuses", seen)
        return seen


def slot(name, program, version):
    return made("slot", layout, name, saved("program.bin", program), version)


def runs(seen, name, *texts):
    check(RUNS in seen and all(text in seen for text in texts), name, seen)


def refuses(seen, name, *texts):
    check(WAITS in seen and RUNS not in seen and all(text in seen for text in texts), name, seen)


off, on, on_for_other = (read(f"{name}/boot.bin") for name in ("off", "own", "other"))
plain = read("off/app.bin")


def signed(who, version="0.0.1"):
    return made("sign", layout, key(who), os.path.join(work, "off/app.bin"), version)


good = signed("own")
NOT_SIGNED = b"not signed with this key, or changed since"
# Each has a whole record in flash, as somebody would write it who can write flash.
BAD = {
    "an unsigned program": plain,
    "a program with one changed bit": flip(good, 1000),
    "a program with one changed bit in its signature": flip(good, len(good) - 300),
    "a program signed with another key": signed("other"),
}


def with_new_check(program):
    """One changed bit in the RSA number, and a CRC that fits it."""
    block = bytearray(flip(program[-1216:], 900))
    block[1196:1200] = zlib.crc32(block[:1196]).to_bytes(4, "little")
    return program[:-1216] + bytes(block)


BAD["a program with a made-up signature"] = with_new_check(good)


def programs(device, layer, bad):
    """What the bootloader does with programs while signed start is on. The bootloader stays."""
    runs(device.start(), f"{layer}: a signed program starts", b"signed start is on, key ")
    for name in bad:
        program = BAD[name]
        device.write(slot_a, slot("a", program, "0.0.1"))
        refuses(device.start(), f"{layer}: {name} is refused", b"slot A: " + NOT_SIGNED)
    device.write(slot_a, slot("a", good, "0.0.1"))
    if not second:
        return
    device.update(signed("own", "0.0.2"), "0.0.2")
    runs(device.start(), f"{layer}: a signed update starts on trial", b"slot B, version 0.0.2, Trial")
    runs(device.start(), f"{layer}: it did not confirm itself, so the old program is back",
         b"slot A, version 0.0.1, ")
    for name, program in list(BAD.items())[:2]:
        device.update(program, "0.0.1")
        runs(device.start(), f"{layer}: {name} as an update is refused, and the old one runs",
             b"slot B: " + NOT_SIGNED, b"slot A, version 0.0.1, ")


def layer_1(folder):
    device = Device(folder, off, plain)
    seen = device.start()
    runs(seen, "off: an unsigned program starts")
    check(b"signed start" not in seen, "off: the bootloader says nothing about it", seen)
    for name in "a signed program", "a program signed with another key":
        device.write(slot_a, slot("a", BAD.get(name, good), "0.0.1"))
        runs(device.start(), f"off: {name} starts")
    device.write(slot_a, slot("a", plain, "0.0.1"))
    device.bootloader(on)
    refuses(device.start(), "turned on: the unsigned program does not start any more", b"slot A: " + NOT_SIGNED)
    device.bootloader(off)
    runs(device.start(), "turned off again: it starts")
    device.write(slot_a, slot("a", good, "0.0.1"))
    device.bootloader(on)
    programs(device, "on", BAD)
    device.write(slot_a, slot("a", good, "0.0.1"))
    device.bootloader(on_for_other)
    refuses(device.start(), "on with another key: the program of the first key is refused")


def layer_2(folder):
    fuses = bytes.fromhex(pack("start-key", key("own")).decode())

    def sign(who, bootloader):
        return made("sign-bootloader", layout, key(who), saved("boot.bin", bootloader))

    signed_on = sign("own", on)
    device = Device(folder, signed_on, good, fuses)
    seen = device.start()
    runs(seen, "chip: a signed bootloader starts a signed program", ROM_AGREES)
    runs(Device(folder, signed_on, good).start(), "no fuses: the same bootloader starts it as well")
    device = Device(folder, signed_on, good, fuses)
    end = len(signed_on) - 4096
    for name, bootloader in {
        "an unsigned bootloader": on,
        "the bootloader without signed start": off,
        "a bootloader with one changed bit": flip(signed_on, 2000),
        "a bootloader with one changed bit in the filling": flip(signed_on, end - 1),
        "a bootloader with a changed signature": flip(signed_on, end + 900),
        "a bootloader signed with another key": sign("other", on_for_other),
    }.items():
        device.bootloader(bootloader)
        seen = device.start()
        check(ROM_REFUSES in seen and b"Auris bootloader" not in seen and RUNS not in seen,
              f"chip: {name} is refused", seen)
    device.bootloader(signed_on)
    programs(device, "chip and on", ["an unsigned program", "a program signed with another key"])
    refused = subprocess.run([pack_program, "sign-bootloader", layout, key("own"), saved("boot.bin", off),
                              os.path.join(work, "never.bin")], stderr=subprocess.PIPE)
    check(refused.returncode == 1 and b"without signed start" in refused.stderr,
          "auris-pack signs no bootloader without signed start", refused.stderr)


for test in layer_1, layer_2:
    with tempfile.TemporaryDirectory() as folder:
        test(folder)
print("signed start tests done in the emulator, not on hardware, " + ("FAILED" if failed else "all passed"))
sys.exit(1 if failed else 0)
