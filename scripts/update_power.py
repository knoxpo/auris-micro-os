"""Updates of a device that asks the power service first. update_line.py starts it with the mode `power`. It needs
nobody and no wires. The device begins as one on mains, and each update makes another one of it:
  0.0.1  on mains. Takes the update
  0.0.2  on a battery whose voltage is made up. It falls in the middle, and before the restart
  0.0.3  on a battery with the real service, asked only before the restart. The board has no battery, so it
         never restarts by itself
  0.0.4  the same, asked from the start on. It refuses, before anything is sent"""
import time

import power_cuts
from power_cuts import GOOD, ON_TRIAL, until_good, whole

PART, READY, DONE, REFUSED = 3, 130, 131, 132
# From the protocol: too little power.
POWER = 14
# For how long the power service has to see a good voltage first, with a little for the clock of the computer.
HOLD = 9.5


def run(tools, slots):
    line, check = tools.line, tools.check
    cable = (power_cuts.Cable(line.device, tools.port) if tools.real else power_cuts.StandIn(line.device, tools.work))

    def update(version):
        begin = time.monotonic()
        status, out = tools.end(tools.install(version))
        return begin, status, out

    def said(text, since):
        return line.line(text, since, 0)

    def messages(kind, since):
        return [m for m in line.messages if m[0] >= since and m[1] == kind]

    if not check("0.0.1 runs, on mains", line.running(0) == ("0.0.1", GOOD) and said(b"update power: mains", 0)):
        return
    begin, status, out = update("0.0.2")
    if not check("on mains: it takes the update", status == 0 and not messages(REFUSED, begin)
                 and until_good(line, begin) == ("0.0.2", GOOD), out):
        return

    # The first yes takes 10 s of a good voltage.
    if not check("on a made-up battery: it is enough after a while",
                 line.line(b"made-up battery, 3900 mV, Enough", begin, 60)):
        return
    begin, status, out = update("0.0.3")
    refused = messages(REFUSED, begin)
    parts, ready, done = messages(PART, begin), messages(READY, begin), messages(DONE, begin)
    check("the voltage falls in the middle: it takes no more parts, and says why",
          refused and parts and parts[0][0] < refused[0][0] < parts[-1][0]
          and {m[3][0] for m in refused} == {POWER}, f"{refused}\n{out}")
    if refused:
        after = [m for m in ready if m[0] > refused[0][0]]
        reached = max((int.from_bytes(m[3][4:8], "little") for m in ready if m[0] < refused[0][0]), default=0)
        low = after[0][0] - refused[0][0] if after else 0
        check(f"it goes on after {low:.1f} s of enough voltage again, from {reached // 1024} KiB on",
              after and low > HOLD and int.from_bytes(after[0][3][4:8], "little") >= reached > 0, out)
    restart = line.line(b"restarting with the new version", begin, 0)
    waited = restart - done[0][0] if restart and done else 0
    check(f"the voltage falls after the last part: it restarts only after {waited:.1f} s, with enough again",
          waited > HOLD, out)
    if not check("0.0.3 is installed", status == 0 and until_good(line, begin) == ("0.0.3", GOOD), out):
        return

    begin, status, out = update("0.0.4")
    check("a board without a battery, asked before the restart: it has the new version and does not restart",
          status == 3 and "has not restarted yet" in out and messages(DONE, begin)
          and said(b"enough for the update: no", begin)
          and said(b"restarting with the new version", begin) is None, out)
    check("      0.0.3 still runs", line.running(time.monotonic())[0] == "0.0.3")
    line.device.reset()
    reset = time.monotonic() + 0.05
    check("      after a reset, 0.0.4 starts on trial", line.running(reset) == ("0.0.4", ON_TRIAL))
    if not check("      0.0.4 stays", until_good(line, reset) == ("0.0.4", GOOD)):
        return

    begin, status, out = update("0.0.5")
    check("a board without a battery: it refuses the update, and says why",
          status == 1 and "too little power" in out and {m[3][0] for m in messages(REFUSED, begin)} == {POWER}, out)
    check("      no part was sent", not messages(PART, begin) and not messages(READY, begin))
    check("      0.0.4 still runs", line.running(time.monotonic()) == ("0.0.4", GOOD))
    slot = whole(cable, tools.work, "0.0.3", slots)
    check(f"      0.0.3 is still whole in the other slot{f', slot {slot}' if slot else ''}", slot)
    until_good(line, time.monotonic())
