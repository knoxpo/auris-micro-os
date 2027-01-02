"""Checks that every Rust example of some pages of the documentation is in the program page-examples or in a
package of examples/packages, word for word. These are built for the ESP32 with the others, so the examples on
these pages compile."""
import re, sys

PROGRAM = "examples/esp32/page-examples/src/"
PACKAGES = "examples/packages/"
DRIVERS = "apps/docs/content/docs/drivers/"
PAGES = {
    "apps/docs/content/docs/sdk/devices.md": [PROGRAM + "main.rs"],
    "apps/docs/content/docs/sdk/storage.md": ["examples/esp32/files/src/main.rs", PROGRAM + "files.rs", PROGRAM + "main.rs"],
    DRIVERS + "serial-lines.md": [PROGRAM + "serial_lines.rs"],
    DRIVERS + "device-classes.md": [PROGRAM + "device_classes.rs"],
    DRIVERS + "use-a-driver.md": [PROGRAM + "driver_guides.rs"],
    DRIVERS + "create.md": [PACKAGES + "opt3001/src/lib.rs", PACKAGES + "opt3001/src/tests.rs", PROGRAM + "driver_guides.rs"],
    DRIVERS + "port-rust.md": [PACKAGES + "ported/src/lib.rs", PROGRAM + "driver_guides.rs"],
    DRIVERS + "port-c.md": [PACKAGES + "sht3x/src/lib.rs", PACKAGES + "sht3x/build.rs", PROGRAM + "driver_guides.rs"],
}


def plain(line):
    """Without the indentation, and without `pub`, which only the program needs."""
    return line.strip().removeprefix("pub ")


failed = 0
for page, files in PAGES.items():
    lines = []
    for file in files:
        with open(file) as program:
            lines += [plain(line) for line in program]
    with open(page) as text:
        examples = re.findall(r"^```rust\n(.*?)^```$", text.read(), re.M | re.S)
    if not examples:
        sys.exit(f"{page} has no example")
    for example in examples:
        # Parts with an empty line in between can be in different places.
        for part in example.split("\n\n"):
            wanted = [plain(line) for line in part.splitlines()]
            if not any(lines[n:n + len(wanted)] == wanted for n in range(len(lines))):
                print(f"{page}: this is not in {' or '.join(files)}:\n{part}\n")
                failed += 1
sys.exit(1 if failed else 0)
