"""Runs the test app on an iPhone, as a program that mac_phone.py can start. What the app prints comes out here. An answer
on the input, `done` or `failed <why>`, goes to the app as a notification.
Arguments: the iPhone, the test, and a number for it. Ends with 0 only if the app says that all passed."""
import subprocess, sys, threading

APP = "com.knoxpo.auris.phone-test"
CONTROL = ["xcrun", "devicectl", "device"]


def answers(phone):
    for line in sys.stdin:
        name = "done" if line.strip() == "done" else "failed"
        command = [*CONTROL, "notification", "post", "--quiet", "--device", phone, "--name", f"dev.auris.test.{name}"]
        if subprocess.run(command, stdout=subprocess.DEVNULL).returncode:
            print("the iPhone did not get the answer", flush=True)


def main():
    phone, test, times = sys.argv[1:]
    threading.Thread(target=answers, args=[phone], daemon=True).start()
    command = [*CONTROL, "process", "launch", "--console", "--terminate-existing", "--device", phone, APP, test, times]
    app = subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, text=True, errors="replace")
    last = ""
    for line in app.stdout:
        line = line.rstrip()
        # Its own lines name the iPhone.
        if phone in line or "Waiting for the application" in line:
            continue
        if line.startswith("phone test done"):
            last = line
        print(line, flush=True)
    app.wait()
    sys.exit(0 if last.endswith("all passed") else 1)


if __name__ == "__main__":
    main()
