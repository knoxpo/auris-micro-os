"""Compares two programs for the ESP32: every part that gets loaded or takes memory has to be equal, with
its address. What only a debugger reads may differ. It has to differ somewhere, because the source does,
so that nobody compares a program with itself. Arguments: the two ELF files."""
import struct, sys


def loaded(data):
    """The name, address, size and contents of each such part."""
    assert data[:6] == b"\x7fELF\x01\x01", "not a program for the ESP32"
    table, = struct.unpack_from("<I", data, 32)
    size, count, names = struct.unpack_from("<HHH", data, 46)
    parts = [struct.unpack_from("<10I", data, table + size * i) for i in range(count)]
    names = parts[names][4]
    found = {}
    for name, kind, flags, address, offset, length, *_ in parts:
        if flags & 2 and length:  # SHF_ALLOC
            start = names + name
            text = data[start:data.index(0, start)].decode()
            zeroed = kind == 8  # SHT_NOBITS
            found[text] = address, length, None if zeroed else data[offset:offset + length]
    return found


files = [open(path, "rb").read() for path in sys.argv[1:3]]
one, other = map(loaded, files)
different = sorted(name for name in one.keys() | other.keys() if one.get(name) != other.get(name))
if different or not one:
    sys.exit(f"FAILED: these parts differ: {', '.join(different)}")
if files[0] == files[1]:
    sys.exit("FAILED: this is twice the same file")
print(f"the same bytes in {len(one)} parts, {sum(length for _, length, _ in one.values())} bytes in all")
