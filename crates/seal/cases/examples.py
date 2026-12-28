"""Prints the examples of proposals/connect-sealing.md, made with ccm_ref.py and not with the package."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ccm_ref import seal

FROM_APP, FROM_DEVICE = bytes(range(0xA0, 0xB0)), bytes(range(0xD0, 0xE0))


def show(name, data):
    print(f"```hex {name}")
    for i in range(0, len(data), 16):
        print(data[i:i + 16].hex(" ").upper())
    print("```\n")


def message(name, key, characteristic, counter, text, room):
    count = counter.to_bytes(4, "little")
    nonce = bytes([characteristic]) + bytes(8) + count
    sealed = count + seal(key, nonce, b"", text, 16)
    show(f"{name}-text", text)
    show(f"{name}-nonce", nonce)
    show(f"{name}-sealed", sealed)
    frames = [b"\xC0" + len(sealed).to_bytes(2, "little") + sealed[:room - 3]]
    rest = sealed[room - 3:]
    while rest:
        frames.append(bytes([len(frames)]) + rest[:room - 1])
        rest = rest[room - 1:]
    for i, frame in enumerate(frames, 1):
        show(f"{name}-frame-{i}", frame)


show("from-app", FROM_APP)
show("from-device", FROM_DEVICE)
message("request", FROM_APP, 2, 1, bytes.fromhex("40010700 28F401"), 20)
message("reply", FROM_DEVICE, 3, 1, bytes.fromhex("40810700"), 244)
message("telemetry", FROM_DEVICE, 4, 1, bytes.fromhex("42810000 0201 60EA0000 800E FBFF"), 244)
message("second-reply", FROM_DEVICE, 3, 2, bytes.fromhex("40810800"), 244)
