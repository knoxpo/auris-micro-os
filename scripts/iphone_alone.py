"""Starts the test app on an iPhone and leaves it alone in the background, for one long connection. Nothing of the Mac stays
connected to the app. The board says whether the connection holds, and the app writes what it sees to a file, which is
fetched at the end. Runs as the program of mac_phone.py.
Arguments: the iPhone, and for how many seconds. Ends with 0 only if the board and the app agree that it has held."""
import os, re, subprocess, sys, tempfile, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from iphone_app import APP, CONTROL

STAY = "12"
# The app needs some seconds for its proof. Its time began before that of the board, so it gets some more.
PROOF_SECONDS, MORE_SECONDS = 10, 20
# So long the log is asked for, and how often. The app stays connected for 3 minutes after its result. Later, a locked
# iPhone sleeps and does not give it.
FETCH_SECONDS, AGAIN_SECONDS = 900, 5
DONE = "ok   it has lasted {} seconds"


def order(text):
    print(text, flush=True)
    answer = sys.stdin.readline().strip()
    return None if answer == "done" else answer.removeprefix("failed ") or "the Mac did not answer"


def control(*arguments):
    return subprocess.run([*CONTROL, *arguments], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0


def fetch(phone, done):
    """The log of the app, as soon as it has its result. Otherwise what there is at the end."""
    end, log, has_asked = time.monotonic() + FETCH_SECONDS, "", False
    with tempfile.TemporaryDirectory() as folder:
        path = os.path.join(folder, "log")
        while True:
            if control("copy", "from", "--timeout", "20", "--device", phone, "--domain-type", "appDataContainer", "--domain-identifier", APP,
                       "--source", "Documents/last-test.log", "--destination", path):
                log = open(path, encoding="utf-8", errors="replace").read()
            if done in log or "phone test done" in log or time.monotonic() > end:
                return log
            if not has_asked:
                print("\n>>> If this takes more than two minutes, UNLOCK the iPhone, but do not open the test app.\n", flush=True)
                has_asked = True
            time.sleep(AGAIN_SECONDS)


def play(phone, seconds):
    """Gives why it did not work, or None."""
    if not control("process", "launch", "--terminate-existing", "--device", phone, APP, STAY, str(seconds + MORE_SECONDS)):
        return "the test app did not start. The iPhone has to be unlocked"
    if why := order("@connected"):
        return why
    time.sleep(PROOF_SECONDS)
    if not control("process", "launch", "--device", phone, "com.apple.Preferences"):
        return "the app could not be hidden. The iPhone has to be unlocked"
    print(f"\n>>> The app is in the background. LOCK the iPhone and leave it near the board for {seconds / 60:g} minutes.\n", flush=True)
    why = order(f"@stay {seconds}")
    done = DONE.format(seconds + MORE_SECONDS)
    log = fetch(phone, done)
    print("What the app has seen:\n" + log, flush=True)
    places = re.findall("app: it is (.*)", log)
    if why:
        return why
    if places.count("in the background") != 1 or places[-1] != "in the background":
        return "the app was not in the background until the end"
    if done not in log:
        return "the board was still connected, but the app does not say that it has held"
    return None


def main():
    phone, seconds = sys.argv[1], int(sys.argv[2])
    why = play(phone, seconds)
    if why:
        print(f"FAIL {why}\nphone test done, FAILED", flush=True)
        sys.exit(1)
    print(f"phone test done in the background, connected for {seconds} seconds without a break, all passed", flush=True)


if __name__ == "__main__":
    main()
