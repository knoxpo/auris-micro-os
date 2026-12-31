"""Shows examples/esp32/log-test with the real `auris monitor`, and compares that with what the program says it
has written. log_test.sh starts it. Arguments: `auris`, the flash image, the folder with the texts, and then
either the port of the board, or the emulator and the size of the profile.
It ends by itself after LIMIT seconds, whatever the device does."""
import json, os, pty, re, signal, subprocess, sys, tempfile, time, tty

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import qemu, serial_port

LIMIT = 3 * 60
DONE = "log test: done"

failed = 0


def check(what, good, seen=""):
    global failed
    print("ok  " if good else "FAIL", what, flush=True)
    if not good:
        failed += 1
        print("     saw:", repr(seen)[:1500], flush=True)


class Pipe:
    """A pseudo terminal in place of the port."""

    def __init__(self):
        self.inside, self.outside = pty.openpty()
        tty.setraw(self.outside)
        self.port = os.ttyname(self.outside)

    def close(self):
        os.close(self.inside)
        os.close(self.outside)


def monitor(port, *args, held=False):
    """`auris monitor`, once it listens. `held` says that this script has the port open itself."""
    # Not a pipe, which would be full before anybody reads it.
    output = tempfile.TemporaryFile("w+")
    process = subprocess.Popen([auris, "monitor", "--port", port, "--json", "--seconds", "60", "--until", DONE, *args],
                               # Without `lsof`, which would find this script there.
                               env={**os.environ, "PATH": "" if held else os.environ["PATH"]},
                               stdin=subprocess.DEVNULL, stdout=output, stderr=subprocess.STDOUT)
    process.shown = output
    children.append(process)
    return process


def end(process):
    """Its lines, or an empty list if it did not end well."""
    code = process.wait(timeout=90)
    process.shown.seek(0)
    out = process.shown.read()
    check("auris monitor saw the end of the program", code == 0, (code, out[-1000:]))
    return [json.loads(line) for line in out.splitlines() if line.startswith("{")][:-1]


def replay(raw, *args):
    """What `auris monitor` shows for these bytes."""
    pipe = Pipe()
    process = monitor(pipe.port, "--no-reset", *args, held=True)
    time.sleep(1.5)
    while raw:
        raw = raw[os.write(pipe.inside, raw[:500]):]
    lines = end(process)
    pipe.close()
    return lines


def emulated():
    """All bytes of a run in the emulator, and what `auris monitor` shows for them. It gets them afterwards. On a
    busy computer, the emulator stands still in the middle of a frame, which no chip does."""
    raw = b""
    with tempfile.TemporaryDirectory() as folder:
        with open(image, "rb") as f:
            flash = qemu.flash_file(folder, f.read(), size)
        chip = qemu.start(emulator, folder)
        children.append(chip)
        while DONE.encode() + b"\n" not in raw and (data := os.read(chip.stdout.fileno(), 256)):
            raw += data
        chip.kill()
        chip.wait()
        check("nothing was written outside of the profile", qemu.kept_outside(flash, size))
    return replay(raw, "--log-texts", texts), raw


def on_board():
    """The same on the ESP32, but in two runs."""
    flash = subprocess.Popen(["scripts/flash.sh", "0", image])
    children.append(flash)
    if flash.wait() != 0:
        sys.exit("FAILED: the board was not written")
    lines = end(monitor(port, "--log-texts", texts))
    fd = serial_port.open_port(port)
    serial_port.start(fd, True)
    raw, stop = b"", time.monotonic() + 60
    while DONE.encode() + b"\n" not in raw and time.monotonic() < stop:
        raw += serial_port.read(fd, 0.05)
    os.close(fd)
    return lines, raw


def texts_of(lines, start=""):
    texts = [line["log"]["text"] for line in lines if "text" in line.get("log", {})]
    return [text for text in texts if text.startswith(start)]


def lost(lines):
    return sum(line.get("log", {}).get("lost", 0) for line in lines)


def check_all(lines):
    shown = [line["line"] for line in lines]
    crash = [i for i, line in enumerate(shown) if line.startswith("panic in thread")]
    reasons = ["made before anything ran", "made for this test", "made with a damaged log"]
    check("three panics, and each is reported with its own reason", len(crash) == 3
          and all(shown[i].endswith(why) for i, why in zip(crash, reasons)), [shown[i] for i in crash])
    if len(crash) != 3:
        return
    early, first, damaged, second = lines[:crash[0]], lines[crash[0]:crash[1]], lines[crash[1]:crash[2]], lines[crash[2]:]
    check("a panic before the thread of the log has run: its message arrives before the report",
          texts_of(early) == ["too early for the thread"] and lost(early) == 0, early)
    for part, why in [(first, reasons[0]), (damaged, reasons[1]), (second, reasons[2])]:
        records = [line["line"] for line in part if line["line"].startswith("last crash: ")]
        check(f"the record says: {why}", len(records) == 1 and records[0].startswith("last crash: Panic") and records[0].endswith(why), records)
    size = sum(len(line["line"]) for line in damaged)
    check("a damaged log ends soon", size < 20_000, size)
    # The second thread runs as soon as `main` waits, so its line can come before the messages.
    told = [line["line"] for line in second].count("another thread sends the log already, so this one ends")
    # Before that, what the damaged log has sent can still show up, as numbers.
    second = second[next((i for i, line in enumerate(second) if line.get("log", {}).get("text") == "first of many messages"), 0):]
    check("every message came with its text", not any("?" == line["line"][14:15] for line in early + first + second if "log" in line), shown)

    begin = ["first of many messages", "an error with -7 and {}", "a warning, 3.14 V, 0xbeef, ff",
             "18446744073709551615 -9223372036854775808 true 0 1.5 end"]
    for name, part in [("before the panic", first), ("after it", second)]:
        seen = texts_of(part)
        check(f"{name}: all kinds of values, from before the thread of the log ran", seen[:4] == begin, seen[:6])
        long = seen[4] if len(seen) > 4 else ""
        check(f"{name}: a long text is cut, and the value behind it is there",
              re.fullmatch(r"long: a text that is much longer than .*\u2026, 5", long), long)
        check(f"{name}: only the levels that were asked for",
              seen[5:6] == ["now a detail is there"] and not any("nobody" in text for text in seen), seen[5:8])
        times = [line["log"]["time_us"] for line in part if "time_us" in line.get("log", {})]
        check(f"{name}: the times only go up", times == sorted(times) and times, times)
    levels = [line["log"]["level"] for line in second if "level" in line.get("log", {})][:6]
    check("the levels", levels == ["info", "error", "warn", "info", "info", "debug"], levels)
    check("the file and the line are there",
          all(line["log"]["file"].endswith("src/test.rs") and line["log"]["line"] > 1 for line in second if "text" in line.get("log", {})))

    last = texts_of(first)[-5:]
    check("the last messages before a panic arrive before its report", last == [f"last words {n}" for n in range(5)], last)
    check("nothing was lost before the panic", lost(first) == 0, lost(first))

    burst = texts_of(second, "burst")
    dropped = 300 - len(burst)
    check(f"300 messages at once: {len(burst)} arrive, in order, and {dropped} do not",
          0 < len(burst) < 300 and burst == [f"burst {n}" for n in range(len(burst))], burst)
    after = [line["line"] for line in second]
    gap = f"--- {dropped} log messages were lost here ---"
    check("that shows before anything else is written", gap in after and "text 0 " in " ".join(after[after.index(gap):][:4]), after[:80])
    for name, count in [("main", 100), ("other", 200), ("handler", 100), ("logged", 200)]:
        seen = texts_of(second, name + " ")
        check(f"all {count} messages of `{name}`, in order", seen == [f"{name} {n}" for n in range(count)], seen)
    beside = [line for line in after if line.startswith("beside ")]
    printed = [line for line in after if line.startswith("printed ")]
    check("all lines of `printer`", printed == [f"printed {n}" for n in range(200)], printed)
    check(f"all {len(beside)} lines that a more urgent thread prints between the messages",
          len(beside) == 500 and beside == [f"beside {n}" for n in range(500)], beside)
    seen = [text for text in texts_of(second) if text.startswith(("alarm ", "below "))]
    parts = [[text for text in seen if text.startswith(name)] for name in ("alarm ", "below ")]
    check("a timer that interrupts a thread in its messages mixes up nothing, and both came in turn",
          parts == [[f"alarm {n}" for n in range(30, 0, -1)] * 30, [f"below {n}" for n in range(30)] * 30]
          and sum(a[0] != b[0] for a, b in zip(seen, seen[1:])) > 600, (sum(a[0] != b[0] for a, b in zip(seen, seen[1:])), seen))
    wrote = [int(m[1]) for line in after if (m := re.fullmatch(r"log test: wrote (\d+) messages", line))]
    end_at = next((i for i, line in enumerate(after) if line.startswith("log test: wrote")), 0)
    arrived = len(texts_of(second[:end_at]))
    check(f"written {wrote}, arrived {arrived} and lost {lost(second)} fit together",
          wrote == [arrived + lost(second)] and lost(second) == dropped)
    check("every line of text is whole", [line for line in after if line.startswith("text ")]
          == [f"text {n} of the program, which stays whole" for n in range(100)], after)
    check("a second thread for the log is told so", told == 1, told)
    print(*(line for line in after if line.startswith("log test:")), sep="\n", flush=True)


auris, image, texts, *rest = sys.argv[1:]
emulator, size = (rest[0], int(rest[1], 0)) if len(rest) == 2 else (None, None)
port = rest[0] if len(rest) == 1 else None
children = []


def too_late(*_):
    print(f"FAILED: not done after {LIMIT} seconds", flush=True)
    for child in children:
        if child.poll() is None:
            child.kill()
    os._exit(1)


signal.signal(signal.SIGALRM, too_late)
signal.alarm(LIMIT)
name = "emulator, not hardware" if emulator else "the ESP32"
print(f"{name}:", flush=True)
lines, raw = emulated() if emulator else on_board()
check_all(lines)

# Any other terminal shows all bytes. What the program prints is in there as before.
whole = sum(f"text {n} of the program, which stays whole\n".encode() in raw for n in range(100))
check("every line of text is whole for a plain terminal too", whole == 100, whole)

with tempfile.TemporaryDirectory() as empty:
    lines = replay(raw, "--log-texts", empty)
    notes = [line["line"] for line in lines if "problem" in line.get("log", {})]
    check("without the texts, it says so for each start, with the build ID",
          len(notes) == 4 and re.match(r"--- no texts for the log of build [0-9a-f]{16}: there is no ", notes[0]), notes)
    check("and shows numbers and values, and no text", not texts_of(lines)
          and re.search(r" \?      text 0x[0-9a-f]{4}: 2\.?", "\n".join(line["line"] for line in lines)), lines[:40])
    # The same texts, but from another build.
    with open(os.path.join(texts, os.listdir(texts)[0])) as f:
        head, rest = f.read().split("\n", 1)
    other = os.path.join(empty, "other.txt")
    with open(other, "w") as f:
        f.write(head[:-16] + "0011223344556677\n" + rest)
    lines = replay(raw, "--log-texts", other)
    check("the texts of another build are not used", not texts_of(lines)
          and sum("belongs to another build" in line["line"] for line in lines) == 4, lines[:40])

print(f"{name}: {'all passed' if not failed else f'FAILED, {failed} checks'}", flush=True)
sys.exit(failed != 0)
