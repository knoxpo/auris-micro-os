"""Runs the programs of two phones at the same time, as one program that mac_phone.py can start. The Android phone joins
first, and the iPhone starts when it has left. What they ask goes to mac_phone.py one after the other, and the answer to the
one that has asked. A real app is almost never in front. So when a phone is connected beside the other one, its app goes to
the background, and has to stay there until the end.
Arguments, with `--` between them: what hides the app on the Android phone, its command, and the same two for the iPhone."""
import re, subprocess, sys, threading

asking, printing = threading.Lock(), threading.Lock()
joined = threading.Event()


def show(line):
    with printing:
        sys.stdout.write(line + "\n")
        sys.stdout.flush()


def play(name, hide, command, passed):
    tool = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, errors="replace")
    last = ""
    # Whether this phone is beside the other one, and where its app has been since it was hidden.
    beside, places = False, None
    for line in tool.stdout:
        line = line.rstrip("\n")
        if not line.startswith("@"):
            # The tool for the iPhone says something after it.
            last = line if line.startswith("phone test done") else last
            show(f"{name} | {line}")
            if place := re.search("app: it is (.*)", line):
                places is None or places.append(place[1])
            beside = beside or line.startswith("Two phones at once")
            if beside and places is None and line.startswith("ok   connected"):
                places = []
                if subprocess.run(hide, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL).returncode:
                    show(f"{name} | its app could not be hidden")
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
    code = tool.wait()
    if places != ["in the background"]:
        show(f"FAIL {name}: its app was not in the background until the end")
    elif code == 0 and last.endswith("all passed"):
        passed.append(name)
    else:
        show(f"FAIL {name}: its test did not pass")


def main():
    parts = [[]]
    for word in sys.argv[1:]:
        parts.append([]) if word == "--" else parts[-1].append(word)
    hide_android, play_android, hide_iphone, play_iphone = parts
    passed = []
    android = threading.Thread(target=play, args=["Android", hide_android, play_android, passed])
    android.start()
    while android.is_alive() and not joined.wait(0.1):
        pass
    if joined.is_set():
        play("iPhone", hide_iphone, play_iphone, passed)
    # If the other phone has stopped, this one notices and ends too.
    android.join()
    if len(passed) != 2:
        show("phone test done, FAILED")
        sys.exit(1)
    show("phone test done with two phones at once and both apps in the background, all passed")


if __name__ == "__main__":
    main()
