"""Writes random.txt: cases sealed by ccm_ref.py, in the form of published.txt. These are those of 1,000 random
cases that have the sizes of this package. Usage: python3 random_cases.py > random.txt"""
import os, random, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ccm_ref import seal

r = random.Random(5)
b = r.randbytes
print("# Made by random_cases.py. The columns are as in published.txt.")
for i in range(1000):
    if i % 2:  # As in the messages: a characteristic, the counter, and up to 500 bytes.
        key = b(r.choice((16, 32)))
        nonce = bytes([r.randint(2, 4)]) + bytes(8) + r.choice((0, 1, 2**32 - 1, r.getrandbits(32))).to_bytes(4, "little")
        extra = b(r.choice((0, 0, 1, 3, 14, 15, 30)))
        text = b(r.choice((0, 4, 5, 15, 16, 17, 31, 32, 33, 128, 324, 487, 488, 500, r.randint(0, 500))))
        tag = 16
    else:
        key, nonce = b(r.choice((16, 24, 32))), b(r.randint(7, 13))
        extra = b(65280 + r.randint(-2, 40) if i < 8 else r.choice((0, r.randint(1, 40), r.randint(1, 400))))
        text = b(r.randint(0, 600))
        tag = r.randrange(4, 17, 2)
    if (len(key), len(nonce), tag) == (16, 13, 16):
        print(" ".join(["random"] + [v.hex() or "-" for v in (key, nonce, extra, text, seal(key, nonce, extra, text, tag))] + ["1"]))
