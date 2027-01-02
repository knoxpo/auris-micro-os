"""The proof of a known phone, written a second time from proposals/connect-pairing.md, with only the
library of Python. Prints the cases of known_phone.txt, or as many random ones as the argument says.
Usage: python3 -I known_phone.py [number of random cases]"""
import hashlib, hmac, os, secrets, struct, sys

NAME = b"auris known phone 1: "


def case(take, hello, welcome, role):
    device, phone, key, app_number, device_number = take(16), take(16), take(32), take(32), take(32)
    start = hashlib.sha256(
        NAME + b"start\0" + struct.pack("<I", len(hello)) + hello + struct.pack("<I", len(welcome)) + welcome
    ).digest()
    said = start + device + phone + bytes([role]) + app_number + device_number

    def value(name, last=b""):
        return hmac.new(key, NAME + name + b"\0" + said + last, "sha256").digest()

    return [
        ("hello", hello),
        ("welcome", welcome),
        ("device", device),
        ("phone", phone),
        ("key", key),
        ("role", bytes([role])),
        ("app_number", app_number),
        ("device_number", device_number),
        ("first_prove", b"\x10" + phone + app_number),
        ("continue", b"\x10" + device_number + value(b"proof of auris device")),
        ("second_prove", b"\x11" + value(b"proof of auris app")),
        ("to_app", value(b"key from auris device", b"\x01")),
        ("to_device", value(b"key from auris app", b"\x01")),
    ]


def counted(number):
    """Bytes for a fixed case, which count up from a number."""
    state = [number]

    def take(length):
        found = bytes((state[0] + n) % 256 for n in range(length))
        state[0] += length
        return found

    return take


def from_label():
    """The ID and key that the first case of label_code.txt gives a phone, and numbers that count up."""
    with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "label_code.txt")) as file:
        lines = dict(reversed([line.split() for line in file]))
    others, order = counted(40), iter([None, "phone_id", "phone_key", None, None])

    def take(length):
        name = next(order)
        return bytes.fromhex(lines[name]) if name else others(length)

    return take


def cases():
    if len(sys.argv) > 1:
        for _ in range(int(sys.argv[1])):
            sizes = [secrets.randbelow(80) for _ in range(2)]
            yield case(secrets.token_bytes, *map(secrets.token_bytes, sizes), 1 + secrets.randbelow(2))
        return
    # Hello and Welcome of proposals/connect-protocol.md, without their frame.
    hello = bytes.fromhex("00010100 0100 0101 0002")
    welcome = bytes.fromhex("00810100 0100 0101 0002")
    yield case(counted(1), hello, welcome + b"\x02", 2)
    yield case(counted(100), hello, welcome + b"\x01", 1)
    # The device did not recognise the phone, as after a new Bluetooth pairing.
    yield case(counted(200), hello, welcome + b"\x00", 2)
    # The same phone as in the first case of label_code.txt.
    yield case(from_label(), hello, welcome + b"\x02", 2)


for number, values in enumerate(cases()):
    if number:
        print()
    for name, value in values:
        print(name, value.hex())
