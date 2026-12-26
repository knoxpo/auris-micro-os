"""Runs examples/esp32/stress-test on the board and judges it. `stress.sh` starts this.
Arguments: port, 1 to reset first, build ID, seed, raw log, result file, seconds, and "faults" to
also make each fault on purpose, which the board must notice.

The result is pass, fail or inconclusive. It is a pass only if the board itself says so after all
the time in one go, and both clocks agree. Whatever is lost on the way is never a pass."""
import os, re, sys, time

# The board may miss the command, or get it too early. Then it starts something else, or nothing.
STARTS = 5
START_SECONDS = 15

# What the board must say about each fault, by its number in src/faults.rs.
FAULTS = {1: "Overdue, control, Sleep", 2: "Count, permits", 3: "Masked, second timer",
          4: "has overrun its stack", 5: "Order, queue", 6: "Lost, handler 1, Permit",
          7: "Lost, handler 2, Receive", 8: "Lost, handler 3, Notification",
          9: "Lost, handler 3, Flags", 10: "Lost, take"}
# The crystals of both sides may be wrong by this much together, and a little more.
ALLOWED_PPM = 200
ALLOWED_SECONDS = 1


def checksum(text):
    value = 0x811C9DC5
    for byte in text.encode("latin-1"):
        value = (value ^ byte) * 0x01000193 & 0xFFFFFFFF
    return value


class Run:
    """What the board has said in one run. Times are of this computer, in seconds."""

    def __init__(self, build, seconds, seed, fault=0):
        self.start = f"stress start, build={build} seconds={seconds} seed={seed} fault={fault}"
        self.build, self.seconds, self.seed = build, seconds, seed
        self.rest = ""
        self.started = self.ended = self.wrong_start = False
        self.failures, self.doubts, self.worst = [], [], []
        self.last = {}
        self.first_seen = self.last_seen = None
        self.lost = self.damaged = 0

    def feed(self, data, now):
        self.rest += data.decode("latin-1")
        *lines, self.rest = self.rest.split("\n")
        for line in lines:
            self.line(line.strip("\r"), now)

    def doubt(self, text):
        if text not in self.doubts:
            self.doubts.append(text)

    def line(self, line, now):
        if not self.started:
            self.started = line == self.start
            if not self.started and "stress start" in line:
                self.wrong_start = True
                self.doubt(f"the board started something else: {line}")
            return
        if "panic at " in line or "exception: " in line:
            self.failures.append(line)
        elif "Auris bootloader" in line or "stress ready" in line or "stress start" in line:
            self.doubt("the board has restarted")
        elif match := re.fullmatch(r"worst (.+): (\d+) of (\d+) us", line):
            self.worst = [w for w in self.worst if w[0] != match[1]] + [match.groups()]
        elif match := re.fullmatch(r"((status|result pass|result FAIL) .*) sum=([0-9a-f]{8})", line):
            if checksum(match[1]) != int(match[3], 16):
                self.damaged += 1
            elif match[2] == "result FAIL":
                self.failures.append(match[1])
                self.ended = True
            else:
                self.totals(match[2], match[1], now)
        elif line.startswith(("status", "result")):
            self.damaged += 1

    def totals(self, kind, text, now):
        new = dict(re.findall(r"(\w+)=(\S+)", text))
        if new["build"] != self.build or new["seed"] != str(self.seed):
            self.doubt(f"another program or seed: {new['build']}, {new['seed']}")
        number, up = int(new["line"]), int(new["up"])
        before = int(self.last.get("line", 0))
        if number <= before or up < int(self.last.get("up", 0)):
            self.doubt("the board has started again from the beginning")
        self.lost += max(0, number - before - 1)
        self.last = new
        if kind == "status":
            self.last_seen = (now, up / 1000)
            self.first_seen = self.first_seen or self.last_seen
        else:
            self.ended = True
            if up < self.seconds * 1000:
                self.doubt(f"it ended early, after {up / 1000} s")

    def clocks(self):
        """Seconds on this computer and on the board, between the first and last status line."""
        if not self.first_seen:
            return 0, 0
        return tuple(b - a for a, b in zip(self.first_seen, self.last_seen))

    def verdict(self):
        if self.failures:
            return "fail", self.failures
        doubts = list(self.doubts)
        if not self.started:
            doubts.append("the board never started the run")
        elif not self.ended:
            doubts.append("the final line never came")
        here, there = self.clocks()
        # The first status line comes after 10 seconds, and the last up to 10 before the end.
        if there < self.seconds * 0.9 - 20:
            doubts.append(f"the clocks were only compared for {there:.0f} s")
        elif abs(here - there) > ALLOWED_SECONDS + here * ALLOWED_PPM / 1e6:
            doubts.append(f"{here:.3f} s here were {there:.3f} s on the board")
        return ("inconclusive", doubts) if doubts else ("pass", [])


def now():
    # Also counts while this computer sleeps, unlike time.monotonic().
    return time.clock_gettime(time.CLOCK_MONOTONIC)


def listen(serial_port, port, log, build, seconds, seed, fault=0):
    """Runs the test once. macOS may deliver old output of the board many times over, and an answer
    to that comes too early. So if the board does not start what it should, this tries again."""
    for _ in range(STARTS):
        run = Run(build, seconds, seed, fault)
        listen_once(serial_port, port, log, run, fault)
        if run.started:
            break
        log.write(b"\n[wrong start]\n")
    return run


def listen_once(serial_port, port, log, run, fault):
    fd = serial_port.open_port(port)
    serial_port.start(fd, True)
    seen, sent, heard = b"", False, now()
    start_by = heard + START_SECONDS
    end = heard + run.seconds * (1 + ALLOWED_PPM / 1e6) + 40
    while now() < end and not run.ended:
        if not run.started and (run.wrong_start or now() > start_by):
            break
        try:
            if fd is None:
                fd = serial_port.open_port(port)
                serial_port.start(fd, False)
                log.write(b"\n[port opened again]\n")
            data = serial_port.read(fd, 0.5)
        except OSError:
            data = b""
            heard = 0
        if data:
            heard = now()
            log.write(data)
            log.flush()
            run.feed(data, heard)
            seen = (seen + data)[-200:]
            if not sent and b"stress ready" in seen:
                os.write(fd, f"run {run.seconds} {run.seed} {fault}\n".encode())
                sent = True
        elif now() - heard > 30:
            # The adapter may have gone and come back. Opening it does not reset the board.
            if fd is not None:
                os.close(fd)
                fd = None
            heard = now()
            time.sleep(1)
    if fd is not None:
        os.close(fd)


def main():
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import serial_port

    port, reset, build, seed, log_path, result_path, seconds = sys.argv[1:8]
    seed, seconds = int(seed), int(seconds)
    with_faults = sys.argv[8:] == ["faults"]
    good = True
    with open(log_path, "wb") as log:
        began = time.strftime("%Y-%m-%d %H:%M:%S %z")
        run = listen(serial_port, port, log, build, seconds, seed)
        result, why = run.verdict()
        here, there = run.clocks()
        report = [f"result {result}"] + [f"because {w}" for w in why] + [
            f"settings build: {build}", f"settings seed: {seed}",
            f"settings wanted: {seconds} s of board time in one go",
            f"settings began: {began}, ended: {time.strftime('%Y-%m-%d %H:%M:%S %z')}",
            f"result clocks: {here:.3f} s here, {there:.3f} s on the board",
            f"result status lines: {run.lost} lost, {run.damaged} damaged",
        ] + [f"result {k}: {v}" for k, v in run.last.items() if k not in ("build", "seed", "line")
        ] + [f"worst {name}: {worst} of {limit} us" for name, worst, limit in run.worst]
        text = "\n".join(report) + "\n"
        print(text, end="", flush=True)
        with open(result_path, "w") as f:
            f.write(text)
        good &= result == "pass"
        for fault, wanted in FAULTS.items() if with_faults else ():
            run = listen(serial_port, port, log, build, 60, seed, fault)
            result, why = run.verdict()
            noticed = result == "fail" and any(wanted in w for w in why)
            good &= noticed
            print("pass" if noticed else "FAIL", f"fault {fault} is noticed: {why}", flush=True)
    sys.exit(0 if good else 1)


if __name__ == "__main__":
    main()
