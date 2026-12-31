"""Checks that every Rust example of three pages of the documentation is in the program page-examples, word
for word. That program is built for the ESP32 with the others, so the examples on these pages compile."""
import re, sys

PROGRAM = "examples/esp32/page-examples/src/"
PAGES = {
    "apps/docs/content/docs/sdk/devices.md": "main.rs",
    "apps/docs/content/docs/drivers/serial-lines.md": "serial_lines.rs",
    "apps/docs/content/docs/drivers/device-classes.md": "device_classes.rs",
}


def plain(line):
    """Without the indentation, and without `pub`, which only the program needs."""
    return line.strip().removeprefix("pub ")


failed = 0
for page, file in PAGES.items():
    with open(PROGRAM + file) as program:
        lines = [plain(line) for line in program]
    with open(page) as text:
        examples = re.findall(r"^```rust\n(.*?)^```$", text.read(), re.M | re.S)
    if not examples:
        sys.exit(f"{page} has no example")
    for example in examples:
        # Parts with an empty line in between can be in different places.
        for part in example.split("\n\n"):
            wanted = [plain(line) for line in part.splitlines()]
            if not any(lines[n:n + len(wanted)] == wanted for n in range(len(lines))):
                print(f"{page}: this is not in {PROGRAM}{file}:\n{part}\n")
                failed += 1
sys.exit(1 if failed else 0)
