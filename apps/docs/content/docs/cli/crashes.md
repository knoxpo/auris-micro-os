---
description: Read what the last crashes left on the board, without the program running.
branch: phase/4-ota-core
code: [tools/cli/src/crashes.rs, crates/crash/src/lib.rs]
---

# auris inspect crashes

```bash
auris inspect crashes
```

Reads the [crash records](../kernel/crash-records.md) from the flash of the board, the latest first. It writes nothing there, but it restarts the board. The program does not have to run, so this works too when it crashes at every start.

If a new version is still [on trial](../ota/trial.md), the restart ends the trial, and the old version comes back.

```text
Crashes on the board on /dev/cu.usbserial-0001, the latest first

7. missed deadline in "sensor", 93.120 s after the start
   no check-in for 500 ms
   build    15b24a11e030fa0b
   stack    812 of 4096 bytes used
   least room left on the stack of "screen", 1904 of 2048 bytes used
```

Run it in the folder of the project. The place of the records depends on its [profile](../boards/profiles.md).

| Line | Means |
|---|---|
| `7.` | The number of this record on the device |
| `build` | The program that crashed. [`auris build`](build.md) shows the same number |
| `at` | The instruction that failed, after a processor exception. The memory address that it used is in the message. `--json` calls it `address` |
| `stack` | The most that the thread ever used of its stack |

`--json` prints all fields for a script. `--port` chooses the board.

Tests on the computer use a stand-in for the program that reads the flash. Nobody has run this command with a real board yet.
