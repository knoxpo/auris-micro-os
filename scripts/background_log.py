"""Passes lines on with the time of day, to find what has happened around a loss. Ends with 1 if the test app did not stay in
the background once it was there, or never was there."""
import sys, time

behind, wrong = False, None
for line in sys.stdin:
    print(time.strftime("%H:%M:%S"), line, end="", flush=True)
    if "app: it is in the background" in line:
        behind = True
    elif "app: it is in front" in line and behind:
        wrong = "the app came back to the front"
if wrong or not behind:
    print(f"FAIL {wrong or 'the app was never in the background'}\nphone test done, FAILED", flush=True)
    sys.exit(1)
