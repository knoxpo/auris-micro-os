---
description: The development board that Auris is tested on.
branch: main
code: [boards/esp32-devkit-v1/board.toml, targets/esp32-wroom-32.toml, tools/cli/src/new.rs]
---

# The DevKit V1 board

This is the board that Auris is developed and tested on.

| | |
|---|---|
| Name for `--board` | `esp32-devkit-v1` |
| Module | ESP32-WROOM-32, 4 MB of flash |
| USB to serial | CP2102 |

## Use it

```bash
auris new device --profile micro --board esp32-devkit-v1 --os-path <the repository>
```

`--board` selects the target as well, so `--target` is not needed.

## Before you buy or use one

Boards with the same name can carry an older chip. Auris needs **revision 3.0 or newer**, and a chip cannot be updated. To see which one you have, with the board connected:

```bash
auris doctor --port /dev/cu.usbserial-0001
```

This restarts the board. The board of the project has revision 3.1.
