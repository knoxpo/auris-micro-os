"""The proof of the label code, written a second time from RFC 9383 and proposals/connect-pairing.md, with only the
library of Python. It has both sides, is slow, and is only for tests.
Usage: python3 -I label_code.py            prints label_code.txt, the fixed cases
       python3 -I label_code.py rfc 200    random cases of SPAKE2+, with other names than ours
       python3 -I label_code.py auris 200  random cases of the whole proof"""
import hashlib, hmac, random, struct, sys

P = 0xFFFFFFFF00000001000000000000000000000000FFFFFFFFFFFFFFFFFFFFFFFF
ORDER = 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551
B = 0x5AC635D8AA3A93E7B3EBBD55769886BC651D06B0CC53B0F63BCE3C3E27D2604B
G = (
    0x6B17D1F2E12C4247F8BCE6E563A440F277037D812DEB33A0F4A13945D898C296,
    0x4FE342E2FE1A7F9B8EE7EB4A7C0F9E162BCE33576B315ECECBB6406837BF51F5,
)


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


def minus(point):
    return point[0], P - point[1]


def from_x(text):
    """A point as section 4 of the RFC prints M and N."""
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


def mac(key, data):
    return hmac.new(key, data, hashlib.sha256).digest()


def hkdf(key, name, length):
    key, block, out = mac(bytes(32), key), b"", b""
    while len(out) < length:
        block = mac(key, block + name + bytes([len(out) // 32 + 1]))
        out += block
    return out[:length]


def spake(context, prover, verifier, w0, w1, x, y):
    """Both sides. The prover and the verifier each calculate Z and V in their own way."""
    big_l = times(w1, G)
    share_p = add(times(x, G), times(w0, M))
    share_v = add(times(y, G), times(w0, N))
    at_v = add(share_p, minus(times(w0, M)))
    at_p = add(share_v, minus(times(w0, N)))
    z, v = times(y, at_v), times(y, big_l)
    assert (z, v) == (times(x, at_p), times(w1, at_p))
    parts = [context, prover, verifier, point(M), point(N), point(share_p), point(share_v), point(z), point(v), number(w0)]
    main = hashlib.sha256(b"".join(struct.pack("<Q", len(part)) + part for part in parts)).digest()
    keys = hkdf(main, b"ConfirmationKeys", 64)
    return {
        "record": number(w0) + point(big_l) + point(times(w0, M)) + point(times(w0, N)),
        "share_p": point(share_p),
        "share_v": point(share_v),
        "confirm_p": mac(keys[:32], point(share_v)),
        "confirm_v": mac(keys[32:], point(share_p)),
        "shared": hkdf(main, b"SharedKey", 32),
        "z": number(z[0]) + number(z[1]),
        "v": number(v[0]) + number(v[1]),
        "main": main,
        "confirm_keys": keys,
    }


def auris(cost, salt, hello, welcome, device, w0, w1, x, y):
    context = b"auris label code 1: context\0"
    context += struct.pack("<I", len(hello)) + hello + struct.pack("<I", len(welcome)) + welcome + cost + salt + device
    run = spake(context, b"auris app", b"auris device", w0, w1, x, y)

    def key(name):
        return hkdf(run["shared"], b"auris label code 1: " + name + b"\0", 32)

    return {
        "hello": hello,
        "welcome": welcome,
        "device": device,
        "w0": number(w0),
        "w1": number(w1),
        "x": number(x),
        "y": number(y),
        "record": b"\x01" + cost + salt + run["record"],
        "continue_1": b"\x00" + cost + salt,
        "prove_2": b"\x01" + run["share_p"],
        "continue_2": b"\x01" + run["share_v"] + run["confirm_v"] + device,
        "prove_3": b"\x02" + run["confirm_p"],
        "phone_id": key(b"phone id")[:16],
        "phone_key": key(b"phone key"),
        "to_app": key(b"key from auris device"),
        "to_device": key(b"key from auris app"),
        # Nobody sends or stores these. They are for a test that looks for them in memory.
        "z": run["z"],
        "v": run["v"],
        "main": run["main"],
        "confirm_keys": run["confirm_keys"],
        "shared": run["shared"],
    }


# Hello and Welcome of proposals/connect-protocol.md, without their frame. scrypt with N = 2**16, r = 8, p = 1.
HELLO = bytes.fromhex("00010100 0100 0101 0002")
WELCOME = bytes.fromhex("00810100 0100 0101 0002 00")
COST = bytes([16, 8, 1])


def main():
    # Always the same cases, so that a test which failed fails again.
    chance = random.Random(9383)

    def some(length):
        return bytes(chance.randrange(256) for _ in range(length))

    def numbers(n):
        """Four numbers, and at first the smallest and the largest in each place."""
        found = [chance.randrange(1, ORDER) for _ in range(4)]
        if n < 8:
            found[n % 4] = 1 if n < 4 else ORDER - 1
        return found

    if len(sys.argv) == 1:
        for n in (100, 101):
            # The first ID is that of the last case of known_phone.txt.
            salt, device = bytes(range(n, n + 16)), bytes(range(n - 60, n - 44))
            for name, value in auris(COST, salt, HELLO, WELCOME, device, *numbers(n)).items():
                print(name, value.hex())
        return
    for n in range(int(sys.argv[2])):
        if sys.argv[1] == "rfc":
            names = [some(chance.choice([0, 1, 16, 63, 64, 65, 200])) for _ in range(3)]
            secrets = numbers(n)
            fields = dict(zip(["context", "prover", "verifier"], names))
            fields.update(w0=number(secrets[0]), w1=number(secrets[1]), x=number(secrets[2]), y=number(secrets[3]))
            fields.update(spake(*names, *secrets))
        else:
            fields = auris(some(3), some(16), some(chance.randrange(80)), some(chance.randrange(80)), some(16), *numbers(n))
        for name, value in fields.items():
            print(name, value.hex())


main()
