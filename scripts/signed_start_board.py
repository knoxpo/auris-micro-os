"""Signed start on a real board, for signed_start_board.sh. Writes only flash, never a fuse.
Arguments: port, the `auris` command, the project, and a folder for the files of this run."""
import os, subprocess, sys, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import serial_port

port, auris, project, work = sys.argv[1:]
RUNS, WAITS = b"hello, running for", b"waiting for `auris ota recover`"
ON, REFUSED = b"signed start is on, key", b"slot A: not signed with this key, or changed since"
PROGRAM, END = 0x20000, 0x100000
home = {"own": f"{work}/own", "other": f"{work}/other", "none": f"{work}/none"}
failed = 0


def check(good, name):
    global failed
    failed += not good
    print("pass" if good else "FAIL", name, flush=True)


def run(*arguments, key="own", good=True):
    env = {**os.environ, "AURIS_HOME": home[key], "AURIS_PORT": port}
    done = subprocess.run([auris, *arguments], cwd=project, env=env, capture_output=True, text=True)
    out = done.stdout + done.stderr
    if (done.returncode == 0) != good:
        print(out)
        sys.exit(f"FAILED: auris {' '.join(arguments)} ended with {done.returncode}")
    return out


def start(*until):
    """What a start prints, and the seconds from the reset to the text that ends it."""
    fd = serial_port.open_port(port)
    begin = time.time()
    serial_port.start(fd, True)
    seen, end = b"", time.time() + 20
    while time.time() < end and not any(text in seen for text in until):
        seen += serial_port.read(fd, 0.01) or b""
    os.close(fd)
    return seen, time.time() - begin


def usual_time():
    """The middle one of seven starts, and how far they are apart."""
    all = sorted(start(RUNS)[1] for _ in range(7))
    return all[3], all[-1] - all[0]


def write(image):
    """Only the program and its record, as somebody with another tool would."""
    name = f"{work}/write.bin"
    with open(name, "wb") as file:
        file.write(image)
    command = ["espflash", "write-bin", "--chip", "esp32", "--port", port, "--non-interactive",
               "--baud", "460800", hex(PROGRAM), name]
    subprocess.run(command, check=True, capture_output=True)


def program(key):
    run("build", key=key)
    with open(f"{os.environ['CARGO_TARGET_DIR']}/auris/flash.bin", "rb") as file:
        return file.read()[PROGRAM:END]


unsigned = program("none")
other = program("other")
signed = program("own")
check(len({unsigned, other, signed}) == 3, "three programs that differ in their signature")
flipped = bytearray(signed)
flipped[0x1000] ^= 1

run("flash", "--no-input", "--signed-start", "off")
seen, _ = start(RUNS)
check(RUNS in seen and ON not in seen, "off: the program starts")
off, apart = usual_time()
print(f"off: {off * 1000:.0f} ms from the reset to the first line of the program, within {apart * 1000:.0f} ms")

run("flash", "--no-input", "--signed-start", "on")
seen, _ = start(RUNS)
check(RUNS in seen and ON in seen, "on: the signed program starts")
on, apart = usual_time()
print(f"on: {on * 1000:.0f} ms, within {apart * 1000:.0f} ms")

for name, image in ("unsigned", unsigned), ("signed with another key", other), ("changed by one bit", flipped):
    write(image)
    seen, _ = start(WAITS, RUNS)
    reason = [line for line in seen.decode("utf-8", "replace").splitlines() if line.startswith("slot A:")]
    check(WAITS in seen and RUNS not in seen, f"on: a program that is {name} does not start: {reason}")
write(signed)
seen, _ = start(RUNS, WAITS)
check(RUNS in seen, "on: the signed program starts again")

run("flash", "--no-input")
seen, _ = start(RUNS, WAITS)
check(RUNS in seen and ON in seen, "without the option, the switch stays on")

# The way out has to work even with a damaged key.
key = f"{home['own']}/keys/device.start.pem"
with open(key, "w") as file:
    file.write("damaged")
run("flash", "--no-input", "--signed-start", "off")
seen, _ = start(RUNS, WAITS)
check(RUNS in seen and ON not in seen, "off again, with a damaged key: the program starts")
print("signed start board tests done,", "FAILED" if failed else "all passed")
sys.exit(1 if failed else 0)
