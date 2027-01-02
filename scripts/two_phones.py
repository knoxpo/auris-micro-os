"""Runs the programs of two phones at the same time, as one program that mac_phone.py can start. The Android phone joins
first, and the iPhone starts when it has left. What they ask goes to mac_phone.py one after the other, and the answer to the
one that has asked. Arguments: the command for the Android phone, `--`, and the one for the iPhone."""
import subprocess, sys, threading

asking, printing = threading.Lock(), threading.Lock()
joined = threading.Event()


def show(line):
    with printing:
        sys.stdout.write(line + "\n")
        sys.stdout.flush()


def play(name, command, passed):
    tool = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, errors="replace")
    last = ""
    for line in tool.stdout:
        line = line.rstrip("\n")
        if not line.startswith("@"):
            last = line
            show(f"{name} | {line}")
            continue
        with asking:
            # From then on, the other phone may be connected.
            show("@left 1" if line == "@left" and joined.is_set() else line)
            answer = sys.stdin.readline()
        if line == "@left" and answer == "done\n":
            joined.set()
        try:
            tool.stdin.write(answer)
            tool.stdin.flush()
        except BrokenPipeError:
            pass
    if tool.wait() == 0 and last.endswith("all passed"):
        passed.append(name)
    else:
        show(f"FAIL {name}: its test did not pass")


def main():
    at = sys.argv.index("--")
    passed = []
    android = threading.Thread(target=play, args=["Android", sys.argv[1:at], passed])
    android.start()
    while android.is_alive() and not joined.wait(0.1):
        pass
    if joined.is_set():
        play("iPhone", sys.argv[at + 1 :], passed)
    # If the other phone has stopped, this one notices and ends too.
    android.join()
    if len(passed) != 2:
        show("phone test done, FAILED")
        sys.exit(1)
    show("phone test done with two phones at once, all passed")


if __name__ == "__main__":
    main()
