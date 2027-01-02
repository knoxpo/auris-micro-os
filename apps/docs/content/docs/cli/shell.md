---
description: Type commands to the program that runs on the board.
branch: main
code:
  - tools/cli/src/shell.rs
  - tools/cli/src/shell/link.rs
  - tools/cli/src/shell/line.rs
  - tools/cli/src/shell/folder.rs
  - crates/shell/src/signed.rs
  - tools/cli/tests/shell.rs
---

# auris shell

```bash
auris shell
```

Asks the program on the board while it runs: which threads there are, how deep their stacks went, what the last crashes left behind. It does not restart the board.

The program needs [a thread for the shell](../sdk/shell.md), and can have [commands of its own](../sdk/shell.md#a-command-of-your-own). In a development build, whoever has the cable can use it. A [release](#a-release) wants a signature, or has none.

It works in the emulator and [on the ESP32](../../../../../benchmarks/shell-joined-esp32.txt), also with commands of a program, `--app`, `--timeout` and signing in. It compiles for Windows and Linux, and has not run there.

```
lamp 0.3.0, confirmed. Tab shows the commands, Ctrl-D ends
lamp> uptime
1 min 1 s
lamp> priority 1 5
panel has priority 5 until the next restart
```

If the program has [`[services.clock]`](../sdk/clock.md), the device also gets the time of this computer when you connect.

What the program prints appears above the line that you type, in a darker colour.

| Key | What it does |
|---|---|
| Up and Down | The lines from before. They are gone when you leave |
| Tab | Completes a command, with the name of its app, or a name in the [tree](#move-through-the-tree). Or lists all that fit |
| Left, Right, Home, End, Backspace, Delete | Change the line |
| Ctrl-W, Ctrl-U, Ctrl-K | Delete the word before the cursor, everything before it, or everything after it |
| Ctrl-L | Clears the screen |
| Ctrl-C | Drops the line. While a command runs, it stops waiting for it |
| Ctrl-D | Ends, if the line is empty |

## Move through the tree

With the [tree of names](../sdk/shell.md#the-tree-of-names) in the program, there are `cd` and `pwd`:

```
lamp> cd /proc/3
lamp /proc/3> cat stack
1,284 of 4,096
lamp /proc/3> cd ../../sys
lamp /sys> cat uptime
1 min 1 s
```

`auris` remembers the folder, and the device knows nothing of it. It always gets the whole path, and in a release, that is what is signed.

- **`cd` alone goes to `/`,** and `ls` alone lists the folder.
- **Only paths are changed:** those of `ls`, `cat` and `stat` of the tree, and of the [commands for files](../sdk/storage.md#in-the-shell). A command of your own gets its text as you typed it, also if it has one of these names.
- **In `/`, `data/a.txt` stays the file of the volume `data`.** In any other folder, a path is meant from there. So in `/`, `write`, `cp`, `mv`, `rm` and `mkdir` need the short name or the whole path.
- **After a restart or with another program,** the folder is `/` again. `auris` sees a restart by what the chip prints then.
- **A program with its own `cd` or `pwd`** keeps it, and then that one runs. Without the `stat` of the tree, there is no `cd` or `pwd`.

Scripts have no folder. `auris shell "ls /sys"` needs the whole path each time. `help` comes from the device, so it does not list `cd` and `pwd`, but Tab does.

## In scripts

```bash
auris shell "priority 1 5"
```

Runs one command, and prints only its output. What the program prints meanwhile is left out. A command with several words needs quotes.

| Option | Meaning |
|---|---|
| `--port <PORT>` | The [serial port](index.md#which-port) of the board |
| `--app <NAME>` | [Only one app](#one-app) of the program |
| `--timeout <N>` | Waits this many seconds for the end of the command, and not 60. It needs a command |
| `--key <FILE>` | The key for [the shell of a release](#a-release). Without it, `~/.auris/keys/<program>-shell.key` |
| `--json` | Prints the output in a JSON object. It needs a command |

| Exit code | Meaning |
|---|---|
| 0 | It worked |
| 1 | The device says no, such as `restart` while a version is on trial, or a command of the program that returns an error. Or nobody could [sign in](#a-release), so no command was sent |
| 2 | There is no such command or app, or not with these arguments |
| 3 | No shell answers, the time is over, or nobody knows if the command ran. Also if the device refuses the signature of a command after somebody has signed in |
| 130 | Ctrl-C ended it before the command was sent. `auris shell` without a command also ends with this while it still looks for a shell |

If Ctrl-C comes after the command was sent, the code is 3, because it may have run.

A script always comes to an end. A command in it has 60 seconds, or as many as `--timeout` says, up to a day. For each minute that has started, it may print 1 MiB, which is more than the cable brings in that time. After that, `auris` stops waiting, shows what came, and ends with 3. **The command may still run on the device,** and the shell answers nobody until it has ended.

If somebody types, there is no such limit, and Ctrl-C stops the waiting.

## One app

```bash
auris shell --app lights
auris shell "level 40" --app lights
```

A program can have [several apps](../sdk/shell.md#several-apps-in-one-program), each with commands of its own. With `--app`, nobody types the name of the app:

```
lamp 0.3.0, confirmed. Only the app lights. Tab shows the commands, Ctrl-D ends
lamp lights> level 40
the lights are at 40 %
```

- **Only the commands of this app are there,** and `help`, which lists them. So `restart` does not restart the device by a mistake.
- **Only what this app prints is shown.** These are the lines that start with its name, such as `lights: it is dark`, from [`shell::println!`](../sdk/reference/shell.md). All other lines are hidden, also those of a plain `println!`.
- **After a panic or a restart,** the next 25 lines are shown whoever prints them, so that you see what happened.
- If the device has no such app, `auris` names those that it has.

## A release

The [shell of a release](../sdk/shell.md#in-a-release) runs only what the owner of a key has signed. `auris shell` does that by itself. It asks the device for the name of its program, and takes the key of that name from `~/.auris/keys`, such as `lamp-shell.key`. [`auris ota key`](ota.md#auris-ota-key) makes it, and `--key` names another file. Nothing else changes, only that each command takes about 0.2 seconds longer.

If the device does not take the key, or has no random numbers, no command is sent, and `auris` says why. A key for updates does not open a shell.

**A second key** has another name, so name its file: `auris shell --key ~/.auris/keys/lamp-shell-service.key`.

A session with the device lasts a minute at most. `auris` opens a new one after half a minute, and you see nothing of that. When `auris shell` ends, it ends the session too, which can take up to a second if the device does not answer. Until then, a signed command that got lost [can still run](../sdk/shell.md#what-it-does).

No outside expert has reviewed the code for signing in. Nothing on the cable is hidden, and [the answers are not signed](../sdk/shell.md#what-it-does-not-do).

## A command runs once

The cable can lose or damage bytes. `auris` asks again until it gets an answer, and the device runs the command only the first time.

- **If output got lost,** `auris` says how many bytes are missing. The command still ran.
- **If the device restarts before it answers,** nobody knows if the command ran. `auris` says so and does not try again. Look first, for example with `threads`.
- **A command may take long.** The device says when it starts one, and then `auris` waits for its end, and asks for it every 3 seconds. If the device has restarted meanwhile, `auris` says that nobody knows if the command ended.
- **If the device does not even say that,** `auris` stops after about 15 seconds, and nobody knows if the command ran.

## If nothing answers

`auris` waits 8 seconds, and then says what it saw. After the first second it prints `Asking the device`, unless it runs a single command.

- **The program has no shell:** something was printed, but nothing answered. The program needs the feature `shell` and its thread. A more urgent thread that never rests also keeps the shell from answering, and so does an earlier command that still runs.
- **It is a release without a shell:** that is what `release = "off"` under `[services.shell]` in `auris.toml` does. A device in the field cannot say so. Look into the project that it was built from.
- **Nothing is printed either:** check the power and the cable.

If a shell answers but does not name its commands, `auris` asks for them for 5 seconds at most, and says so. Everything works then, only Tab does not know them all. When another program or version starts on the device, `auris` asks for its commands after the next command that you run.

## A window that gets narrower

If you make the window narrower while a long line is at the bottom, a part of the old line can stay above the new one. Many terminals wrap old lines again, and `auris` cannot see that. No output is lost, and Ctrl-L clears the screen.

## What the device cannot do

Codes from the device that would move the cursor, clear the screen, rename the window or type something never reach your terminal. Only colours do.
