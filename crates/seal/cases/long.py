"""Writes long.txt: the longest message as the first reply, with the keys of the examples in
proposals/connect-sealing.md, sealed by ccm_ref.py. Usage: python3 long.py > long.txt"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ccm_ref import seal

count = (1).to_bytes(4, "little")
text = bytes(i * 7 % 256 for i in range(488))
sealed = count + seal(bytes(range(0xD0, 0xE0)), b"\x03" + bytes(8) + count, b"", text, 16)
for i in range(0, len(sealed), 32):
    print(sealed[i:i + 32].hex())
