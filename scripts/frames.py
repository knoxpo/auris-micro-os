"""The frames of the serial line, as crates/link makes them. Used by the tests that talk to a program
without `auris`."""
import zlib


def encode(kind, number, message=b""):
    content = bytes([1, kind]) + number.to_bytes(2, "little") + message
    content += zlib.crc32(content).to_bytes(4, "little")
    out = bytearray()
    # Each block starts with the distance to the next zero, which is left out.
    for block in content.split(b"\0"):
        while len(block) >= 254:
            out += b"\xff" + block[:254]
            block = block[254:]
        out += bytes([len(block) + 1]) + block
    return b"\0" + bytes(out) + b"\0"


def decode(data):
    """Kind, number and message, or None for text and damaged frames."""
    out, at = bytearray(), 0
    while at < len(data):
        distance = data[at]
        out += data[at + 1:at + distance]
        at += distance
        if distance != 255 and at < len(data):
            out.append(0)
    if at != len(data) or len(out) < 8 or out[0] != 1:
        return None
    if zlib.crc32(out[:-4]) != int.from_bytes(out[-4:], "little"):
        return None
    return out[1], int.from_bytes(out[2:4], "little"), bytes(out[4:-4])
