"""A second AES-CCM, written from FIPS 197 and SP 800-38C, only to check the others. Slow."""
def _mul(a, b):
    r = 0
    while b:
        if b & 1: r ^= a
        a = a << 1 ^ (0x11B if a & 0x80 else 0)
        b >>= 1
    return r
def _sbox():
    out = []
    for x in range(256):
        inv = next((y for y in range(256) if _mul(x, y) == 1), 0)
        out.append(0x63 ^ inv ^ (r := (inv << 1 | inv >> 7) & 255) ^ (r := (r << 1 | r >> 7) & 255)
                   ^ (r := (r << 1 | r >> 7) & 255) ^ ((r << 1 | r >> 7) & 255))
    return out
S = _sbox()
M2 = [_mul(x, 2) for x in range(256)]
M3 = [_mul(x, 3) for x in range(256)]
def expand(key):
    n = len(key) // 4
    w = [list(key[4 * i:4 * i + 4]) for i in range(n)]
    rc = 1
    for i in range(n, 4 * (n + 7)):
        t = w[-1][:]
        if i % n == 0:
            t = [S[b] for b in t[1:] + t[:1]]; t[0] ^= rc; rc = _mul(rc, 2)
        elif n > 6 and i % n == 4:
            t = [S[b] for b in t]
        w.append([a ^ b for a, b in zip(w[i - n], t)])
    return [sum(w[i:i + 4], []) for i in range(0, len(w), 4)]
def block(keys, data):
    s = [a ^ b for a, b in zip(data, keys[0])]
    for k in keys[1:-1]:
        s = [S[s[(i + 4 * (i % 4)) % 16]] for i in range(16)]
        o = []
        for c in range(0, 16, 4):
            a, b, d, e = s[c:c + 4]
            o += [M2[a] ^ M3[b] ^ d ^ e, a ^ M2[b] ^ M3[d] ^ e, a ^ b ^ M2[d] ^ M3[e], M3[a] ^ b ^ d ^ M2[e]]
        s = [a ^ b for a, b in zip(o, k)]
    s = [S[s[(i + 4 * (i % 4)) % 16]] for i in range(16)]
    return bytes(a ^ b for a, b in zip(s, keys[-1]))
def seal(key, nonce, extra, text, tag):
    keys, q = expand(key), 15 - len(nonce)
    flags = (64 if extra else 0) + 8 * ((tag - 2) // 2) + q - 1
    b = bytes([flags]) + nonce + len(text).to_bytes(q, "big")
    if extra:
        n = len(extra)
        a = (n.to_bytes(2, "big") if n < 0xFF00 else b"\xff\xfe" + n.to_bytes(4, "big")) + extra
        b += a + bytes(-len(a) % 16)
    b += text + bytes(-len(text) % 16)
    x = bytes(16)
    for i in range(0, len(b), 16):
        x = block(keys, bytes(p ^ r for p, r in zip(x, b[i:i + 16])))
    ctr = lambda i: block(keys, bytes([q - 1]) + nonce + i.to_bytes(q, "big"))
    out = b"".join(bytes(p ^ r for p, r in zip(text[i:i + 16], ctr(i // 16 + 1))) for i in range(0, len(text), 16))
    return out + bytes(p ^ r for p, r in zip(x, ctr(0)))[:tag]
