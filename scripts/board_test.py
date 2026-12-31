"""Tests board.py with short commands in place of a board."""
import fcntl, os, re, signal, subprocess, sys, tempfile, time

here = os.path.dirname(os.path.abspath(__file__))
work = tempfile.TemporaryDirectory()
log = os.path.join(work.name, "log")
go = log + ".go"
os.environ.pop("AURIS_BOARD_TAKEN", None)
# The locks of the ports go there, and no port of this computer is meant.
os.environ["AURIS_HOME"] = os.path.join(work.name, "auris")
os.environ["PORT"] = os.path.join(work.name, "cu.usbserial-test")


def agent(name, check=60, hold=False):
    """Notes when it gets the board and when it is done with it. With `hold`, it keeps the
    board until release(), so that a busy computer cannot make the test fail."""
    wait = 'until [ -e "$0.go" ]; do sleep 0.02; done; rm "$0.go"' if hold else "sleep 0.05"
    script = f'echo "+{name}" >>"$0"; {wait}; echo "-{name}" >>"$0"'
    env = {**os.environ, "AURIS_AGENT": name, "AURIS_BOARD_CHECK": str(check)}
    return subprocess.Popen([sys.executable, "-I", f"{here}/board.py", f"{work.name}/board",
                             "bash", "-c", script, log], env=env, stderr=subprocess.PIPE, text=True)


def release():
    open(go, "w").close()


def status():
    return subprocess.run([sys.executable, "-I", f"{here}/board.py", f"{work.name}/board"],
                          capture_output=True, text=True, check=True).stdout


def until(text, where):
    end = time.time() + 10
    while text not in where():
        assert time.time() < end, f"no {text!r} in {where()!r}"
        time.sleep(0.02)


def read():
    return open(log).read() if os.path.exists(log) else ""


def take():
    text = read()
    if text:
        os.unlink(log)
    return text.split()


# Many at once: never two together, and nobody waits for the 60-second check.
start = time.time()
crowd = [agent(str(i)) for i in range(16)]
assert [a.wait(30) for a in crowd] == [0] * 16
events = take()
assert len(events) == 32
for on, off in zip(events[::2], events[1::2]):
    assert on[0] == "+" and off == "-" + on[1:], events
assert time.time() - start < 20, "the nudge did not work"

# First come, first served, also when one that waits gives up. The status names everyone.
line = []
for name in "abcd":
    line.append(agent(name, hold=name == "a"))
    until(f": {name}, branch", status)
shown = status()
assert re.findall(r"(in use|waiting): (\w)", shown) == [
    ("in use", "a"), ("waiting", "b"), ("waiting", "c"), ("waiting", "d")], shown
line[2].kill()
release()
assert [line[i].wait(10) for i in (0, 1, 3)] == [0] * 3
assert take() == ["+a", "-a", "+b", "-b", "+d", "-d"]

# The holder is killed: its command still has the board until it ends, then the next goes.
a = agent("a", hold=True)
until("+a", read)
b = agent("b")
until("waiting: b", status)
a.kill()
assert read().split() == ["+a"]
release()
assert b.wait(10) == 0
assert take() == ["+a", "-a", "+b", "-b"]

# Without a nudge, whoever waits looks again and says who has the board.
a = agent("a", hold=True)
until("+a", read)
b = agent("b", check=0.3)
said = "".join(b.stderr.readline() for _ in range(4))
release()
assert b.wait(10) == 0
said += b.stderr.read()
assert said.count("in use by a, branch") >= 2 and "free, your turn" in said, said
take()

# A command that is stopped or fails gives the board back and passes its status on.
a = agent("a", hold=True)
until("+a", read)
a.send_signal(signal.SIGTERM)
assert a.wait(10) == 128 + signal.SIGTERM
until("free", status)
take()

# `auris` has the port: the script waits for it, and then tells what it runs which port is locked.
lock = open(os.path.join(os.environ["AURIS_HOME"], "locks", "usbserial-test.lock"), "a")
fcntl.flock(lock, fcntl.LOCK_EX)
with open(lock.name[:-4] + "who", "w") as f:
    f.write("`auris test` elsewhere")
waiting = subprocess.Popen([sys.executable, "-I", f"{here}/board.py", f"{work.name}/board",
                            "bash", "-c", 'echo "$AURIS_PORT_LOCKED" >>"$0"', log],
                           stderr=subprocess.PIPE, text=True)
said = waiting.stderr.readline()
assert "in use by `auris test` elsewhere" in said, said
assert read() == ""
lock.close()
assert waiting.wait(10) == 0
assert take() == ["usbserial-test"]

print("board tests passed")
