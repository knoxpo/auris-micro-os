"""From the code on the label to what the device stores, written from proposals/connect-label-keys.md, RFC 9383 and
RFC 7914, with only the library of Python. It is slow, clears nothing, and is only for tests. No outside expert has
reviewed it.
Usage: python3 -I label_keys.py              prints label_keys.txt, the fixed cases. It takes some minutes
       python3 -I label_keys.py random 20 7  20 random cases with a cheap hash, from the seed 7
       python3 -I label_keys.py scrypt       checks scrypt with three of the test values of RFC 7914
       python3 -I label_keys.py device flash.bin label.txt  checks what `auris provision` wrote: the first two sectors
                                             of the factory data, and the label file. With `slow` behind it, it also
                                             calculates the record if this Python has no scrypt of its own"""
import hashlib, random, re, struct, sys, zlib

P = 0xFFFFFFFF00000001000000000000000000000000FFFFFFFFFFFFFFFFFFFFFFFF
ORDER = 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551
B = 0x5AC635D8AA3A93E7B3EBBD55769886BC651D06B0CC53B0F63BCE3C3E27D2604B
G = (
    0x6B17D1F2E12C4247F8BCE6E563A440F277037D812DEB33A0F4A13945D898C296,
    0x4FE342E2FE1A7F9B8EE7EB4A7C0F9E162BCE33576B315ECECBB6406837BF51F5,
)
ALPHABET = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789"
PROVER, VERIFIER = b"auris app", b"auris device"
VERSION = b"\x01"
# scrypt with N = 2**16, r = 8, p = 1, so 64 MiB.
COST = bytes([16, 8, 1])


# RFC 7914


def salsa(words):
    """Salsa20/8. The order of the lines is that of section 3 of the RFC."""
    x = list(words)
    steps = []
    for a, b, c, d in ((4, 0, 12, 8), (9, 5, 1, 13), (14, 10, 6, 2), (3, 15, 11, 7)):
        steps += [(a, b, c, 7), (d, a, b, 9), (c, d, a, 13), (b, c, d, 18)]
    for a, b, c, d in ((1, 0, 3, 2), (6, 5, 4, 7), (11, 10, 9, 8), (12, 15, 14, 13)):
        steps += [(a, b, c, 7), (d, a, b, 9), (c, d, a, 13), (b, c, d, 18)]
    for _ in range(4):
        for to, one, two, turn in steps:
            value = (x[one] + x[two]) & 0xFFFFFFFF
            x[to] ^= (value << turn | value >> (32 - turn)) & 0xFFFFFFFF
    return [(a + b) & 0xFFFFFFFF for a, b in zip(x, words)]


def block_mix(words, r):
    last, blocks = words[-16:], []
    for at in range(0, 32 * r, 16):
        last = salsa([a ^ b for a, b in zip(last, words[at : at + 16])])
        blocks.append(last)
    return [word for block in blocks[0::2] + blocks[1::2] for word in block]


def ro_mix(block, n, r):
    x = list(struct.unpack("<%dI" % (32 * r), block))
    table = []
    for _ in range(n):
        table.append(struct.pack("<%dI" % (32 * r), *x))
        x = block_mix(x, r)
    for _ in range(n):
        # n is a power of 2 and below 2**32, so the lowest word is enough.
        other = struct.unpack("<%dI" % (32 * r), table[x[-16] % n])
        x = block_mix([a ^ b for a, b in zip(x, other)], r)
    return struct.pack("<%dI" % (32 * r), *x)


def scrypt(secret, salt, n, r, p, length):
    blocks = hashlib.pbkdf2_hmac("sha256", secret, salt, 1, p * 128 * r)
    mixed = b"".join(ro_mix(blocks[at : at + 128 * r], n, r) for at in range(0, len(blocks), 128 * r))
    return hashlib.pbkdf2_hmac("sha256", secret, mixed, 1, length)


# P-256


def add(a, b):
    """Two points. None is the identity."""
    if a is None or b is None:
        return b if a is None else a
    if a[0] == b[0]:
        if (a[1] + b[1]) % P == 0:
            return None
        slope = (3 * a[0] * a[0] - 3) * pow(2 * a[1], -1, P)
    else:
        slope = (b[1] - a[1]) * pow(b[0] - a[0], -1, P)
    x = (slope * slope - a[0] - b[0]) % P
    return x, (slope * (a[0] - x) - a[1]) % P


def times(number, point):
    result = None
    while number:
        if number & 1:
            result = add(result, point)
        point = add(point, point)
        number >>= 1
    return result


def from_x(text):
    """A point as section 4 of RFC 9383 prints M and N."""
    sign, x = int(text[:2], 16) & 1, int(text[2:], 16)
    square = (x**3 - 3 * x + B) % P
    y = pow(square, (P + 1) // 4, P)
    assert y * y % P == square
    return x, y if y & 1 == sign else P - y


M = from_x("02886e2f97ace46e55ba9dd7242579f2993b64e16ef3dcab95afd497333d8fa12f")
N = from_x("03d8bbd6c639c62937b04d997f38c3770719c629d7014d49a24b4f98baa1292b49")


def number(value):
    return value.to_bytes(32, "big")


def point(value):
    return b"\x04" + number(value[0]) + number(value[1])


# The label


def from_typed(text):
    """What the app makes of what a person typed or pasted. None if it is no code."""
    left_out = " \t\r\n\u00a0\u202f-\u2010\u2011\u2012\u2013\u2014\u2015\u2212"
    code = "".join(c for c in text if c not in left_out)
    # Only a to z, and never by the rules of a language: in Turkish, the capital of i is another letter.
    code = "".join(chr(ord(c) - 32) if "a" <= c <= "z" else c for c in code)
    return code if len(code) == 8 and all(c in ALPHABET for c in code) else None


def from_scanned(text):
    """What the app makes of the text of a QR code: the code, "newer", or None. Nothing is repaired here."""
    name, _, rest = text.partition(":")
    form, colon, code = rest.partition(":")
    if name != "AURIS" or not colon or not form or form[0] == "0" or any(c not in "0123456789" for c in form):
        return None
    if form != "1":
        return "newer"
    return code if len(code) == 8 and all(c in ALPHABET for c in code) else None


def from_answer(answer):
    """What the app makes of the first answer of a device: "taken", "newer", or None."""
    if answer[:1] != b"\x00":
        return "newer" if answer else None
    if len(answer) != 20:
        return None
    cost = answer[1:4]
    if any(theirs > ours for theirs, ours in zip(cost, COST)):
        return "newer"
    return "taken" if cost == COST else None


def password(code):
    """Section 3.2 of RFC 9383. Each length has 8 bytes, the lowest first."""
    return b"".join(struct.pack("<Q", len(part)) + part for part in (code, PROVER, VERIFIER))


def numbers(output):
    assert len(output) == 80
    return [int.from_bytes(half, "big") % ORDER for half in (output[:40], output[40:])]


def keys(output):
    """None if one of the numbers is zero. Then there is no record, and the app sends nothing."""
    w0, w1 = numbers(output)
    if w0 == 0 or w1 == 0:
        return None
    return {
        "w0": number(w0),
        "w1": number(w1),
        "l": point(times(w1, G)),
        "w0_m": point(times(w0, M)),
        "w0_n": point(times(w0, N)),
    }


def from_code(code, cost, salt):
    code = code.encode()
    output = scrypt(password(code), salt, 1 << cost[0], cost[1], cost[2], 80)
    made = keys(output)
    case = {"kind": b"code", "code": code, "qr": b"AURIS:1:" + code, "cost": cost, "salt": salt}
    case.update(password=password(code), output=output, **made)
    case["record"] = VERSION + cost + salt + b"".join(made[name] for name in ("w0", "l", "w0_m", "w0_n"))
    return case


def from_output(w0s, w1s):
    output = w0s.to_bytes(40, "big") + w1s.to_bytes(40, "big")
    return {"kind": b"output", "output": output, **(keys(output) or {"refused": b"\x01"})}


def result(value):
    if value in ("taken", "newer"):
        return {value: b"\x01"}
    return {"code": value.encode()} if value else {"refused": b"\x01"}


def typed(text):
    return {"kind": b"typed", "typed": text.encode(), **result(from_typed(text))}


def scanned(text):
    return {"kind": b"scanned", "scanned": text.encode(), **result(from_scanned(text))}


def answer(first, cost, salt):
    whole = first + cost + salt
    return {"kind": b"answer", "answer": whole, **result(from_answer(whole))}


def show(case):
    for name, value in case.items():
        print(name, value.hex())


def random_cases(count, seed):
    chance = random.Random(seed)

    def some(length):
        return bytes(chance.randrange(256) for _ in range(length))

    for _ in range(count):
        cost = bytes([chance.randrange(1, 7), chance.randrange(1, 9), chance.randrange(1, 4)])
        show(from_code("".join(chance.choice(ALPHABET) for _ in range(8)), cost, some(16)))
        show(from_output(int.from_bytes(some(40), "big"), int.from_bytes(some(40), "big")))


def fixed_cases():
    # Real cost. The same code with another salt, and the same salt with another code.
    first, second = bytes(range(0xA0, 0xB0)), bytes(range(0x10, 0x20))
    show(from_code("K7RM4XPC", COST, first))
    show(from_code("K7RM4XPC", COST, second))
    show(from_code("K7RM4XPD", COST, first))
    show(from_code("99999999", COST, bytes([255] * 16)))
    random_cases(8, 9383)
    # Zero, in each half and in each way that it can come. A half has 320 bits, so the order fits in many times.
    most = (1 << 320) - 1
    for zero in (0, ORDER, 2 * ORDER, most - most % ORDER):
        show(from_output(zero, 1))
        show(from_output(1, zero))
    show(from_output(0, 0))
    # Next to it, and the largest.
    for near in (1, ORDER - 1, ORDER + 1, 1 << 256, most):
        show(from_output(near, 2))
        show(from_output(2, near))
    for text in (
        "K7RM-4XPC", "K7RM4XPC", "k7rm-4xpc", "k7Rm 4xPc", " K7RM - 4XPC\n", "K7RM\u20134XPC", "K7RM\u00a04XPC",
        "llllllll", "K7RM-4XP", "K7RM-4XPCC", "", "K7RM-4XP0", "K7RM-4XPO", "K7RM-4XP1", "K7RM-4XPI", "K7RM-4XPi",
        "K7RM-4XPo", "K7RM-4XP\u0131", "\uff2b7RM-4XPC", "K7RM_4XPC", "K7RM:4XPC", "AURIS:1:K7RM4XPC", "AURIS:2:K7RM4XPC",
    ):
        show(typed(text))
    for text in (
        "AURIS:1:K7RM4XPC", "AURIS:1:99999999", "K7RM4XPC", "K7RM-4XPC", "k7rm-4xpc", "AURIS:1:k7rm4xpc",
        "AURIS:1:K7RM-4XPC", "auris:1:K7RM4XPC", "AURIS:1:K7RM4XPC ", "AURIS:1:K7RM4XPC\n", " AURIS:1:K7RM4XPC",
        "AURIS:1:K7RM4XP", "AURIS:1:K7RM4XPCC", "AURIS:1:K7RM4XP0", "AURIS:1:", "AURIS:1", "AURIS:", "",
        "https://example.com/", "AURIS:2:K7RM4XPC", "AURIS:2:", "AURIS:10:K7RM4XPCAB", "AURIS:2", "AURIS:0:K7RM4XPC",
        "AURIS:01:K7RM4XPC", "AURIS::K7RM4XPC", "AURIS:x:K7RM4XPC", "AURIS:\u0662:K7RM4XPC",
    ):
        show(scanned(text))
    # The real cost; one part higher; one part lower; one of each; another first byte; a wrong length.
    zero = b"\x00"
    for cost in ((16, 8, 1), (17, 8, 1), (16, 9, 1), (16, 8, 2), (255, 255, 255), (15, 8, 1), (16, 7, 1), (16, 8, 0),
                 (4, 8, 1), (0, 0, 0), (17, 8, 0), (15, 8, 2)):
        show(answer(zero, bytes(cost), first))
    show(answer(b"\x20", COST, first))
    show(answer(b"\x20", b"", b""))
    show(answer(zero, COST, first[:15]))
    show(answer(zero, COST, first + zero))
    show(answer(zero, b"", b""))
    show(answer(b"", b"", b""))


def rfc_7914(all_of_them):
    vectors = [
        (b"", b"", 16, 1, 1, "77d6576238657b203b19ca42c18a0497f16b4844e3074ae8dfdffa3fede21442"),
        (b"password", b"NaCl", 1024, 8, 16, "fdbabe1c9d3472007856e7190d01e9fe7c6ad7cbc8237830e77376634b373162"),
        (b"pleaseletmein", b"SodiumChloride", 16384, 8, 1, "7023bdcb3afd7348461c06cd81fd38ebfda8fbba904f8e3ea9b543f6545da1f2"),
    ]
    for secret, salt, n, r, p, expected in vectors if all_of_them else vectors[:1]:
        assert scrypt(secret, salt, n, r, p, 64).hex().startswith(expected), n


def device(flash, label, slow):
    """The factory data as crates/pairing/src/factory.rs describes it, and the label file, read a second time."""
    text = re.fullmatch(
        "auris label 1\ndevice ([0-9a-f]{32})\ncode (.{4})-(.{4})\nqr AURIS:1:(.{8})\n", open(label, newline="").read()
    )
    identity, code = bytes.fromhex(text[1]), text[2] + text[3]
    assert code == text[4] and from_typed(code) == code
    flash = open(flash, "rb").read()
    first, second = flash[:4096], flash[4096:]
    assert first == second and first[272:] == b"\xff" * 3824
    data, checksum = first[:268], struct.unpack("<I", first[268:272])[0]
    assert data[:20] == b"AFD1" + identity and data[-1] == 0 and zlib.crc32(data) == checksum
    record = data[20:267]
    assert record[:4] == VERSION + COST and any(record[4:20])
    if hasattr(hashlib, "scrypt") and not slow:
        global scrypt
        scrypt = lambda secret, salt, n, r, p, length: hashlib.scrypt(
            secret, salt=salt, n=n, r=r, p=p, maxmem=1 << 28, dklen=length
        )
    elif not slow:
        return "the format is right, the record was not calculated"
    assert from_code(code, COST, record[4:20])["record"] == record
    return "the format and the record are right"


arguments = sys.argv[1:]
rfc_7914(arguments == ["scrypt"])
if not arguments:
    fixed_cases()
elif arguments[0] == "random":
    random_cases(int(arguments[1]), int(arguments[2]))
elif arguments == ["scrypt"]:
    print("scrypt is right")
elif arguments[0] == "device":
    print(device(arguments[1], arguments[2], arguments[3:] == ["slow"]))
else:
    sys.exit(__doc__)
