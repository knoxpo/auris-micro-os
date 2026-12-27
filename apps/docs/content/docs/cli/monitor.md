---
description: Restart the board and show what it prints.
branch: main
code: [tools/cli/src/monitor.rs, tools/cli/src/main.rs]
---

# auris monitor

```bash
auris monitor
```

Restarts the board and shows its output at 115200 baud, until you press Ctrl-C.

| Option | Meaning |
|---|---|
| `--port <PORT>` | The [serial port](index.md#which-port) of the board |
| `--no-reset` | Does not restart the board |
| `--seconds <N>` | Stops after this time |
| `--until <TEXT>` | Stops when the output contains this text |
| `--json` | Prints one JSON object for each line, and one at the end |

## In scripts

With `--until`, the command fails if the text never comes. Together with `--seconds`, that makes a test. Without `--seconds`, it can wait forever.

```bash
auris monitor --seconds 10 --until "hello, running for 3 s"
```

## If nothing comes

The chip itself prints a few lines at every start. With `--seconds`, the command ends with exit code 3 if there was no output at all after a restart. Without it, the command waits until you press Ctrl-C. Check the power of the board and the cable.
