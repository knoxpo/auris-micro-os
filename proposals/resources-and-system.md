# Proposal: one tree of names, and managing what runs

Status: agreed on 2 January 2027, with [all eight recommendations](#decided-on-2-january-2027) and one addition:
`systemctl` is an alias of `app`. Nothing is built.

The owner supplied a specification for a shared tree of names (`/dev`, `/sys`, `/etc` and so on), a shell, the start of
the device and a manager for services, for all profiles. This page compares its sections 3 to 13 with what Auris has,
and proposes the smallest useful steps.

Compared with `main` at `430d4d12` and with the branch `feature/phase-5-rest` at `648abf70`. That branch is still being
worked on. **[P5]** marks what was only there. The code was read, and nothing was run for this
page. All sizes come from the documents and benchmarks that are named beside them.

## In short

- **Most of the parts exist, but not under one tree.** Start, recovery, signed updates, settings, board files, device
  classes, crash records, files and the shell are there. Each has names and commands of its own.
- **Three things are really missing:** the tree of names, handles with rights, and a manager that starts and stops
  something while the device runs.
- **Build the tree first, small and only for reading.** It shows what the system already knows. Programs keep their
  typed calls, because the compiler checks those and a path is only checked when the program runs.
- **Build handles, rights and the manager once, as a part of the [application runtime](applications-and-profiles.md).**
  Its tickets AR-02, AR-06, AR-07 and AR-09 to AR-11 already plan them for installed applications.
- **The specification differs from earlier decisions in [13 places](#where-it-conflicts-with-what-was-decided).** For
  most of them, the decision stays.

## What exists, and what does not

**Exists** means that it does the job of that part, perhaps under another name. **Partly** says what is missing.
**Conflict** has a number from the [table below](#where-it-conflicts-with-what-was-decided).

### Section 3: the tree

No tree over all resources exists. A search for `/proc`, `/sys`, `systemctl` and device paths in `crates`, `docs`,
`apps/docs`, `tools` and `proposals` of both branches found nothing. This is what would be behind each name:

| Name | State | What there is |
|---|---|---|
| `/` | Missing | Nothing that finds a resource by a path |
| `/bin` | Partly | `help` lists all commands, from [commands.rs](../crates/shell/src/commands.rs) and [program.rs](../crates/shell/src/program.rs). They are no entries in a tree |
| `/boot` | Partly | The facts are in [record.rs](../crates/boot/src/record.rs) and [layout.rs](../ports/esp32/chip/src/layout.rs). `version` shows the version and whether it is on trial |
| `/dev` | Partly | Devices have names in the [board file](../docs/board-files.md), for the compiler only. The running device does not list them |
| `/etc` | Partly | `auris.toml` and the board file, when building. Values that can change are [settings](../docs/storage.md) |
| `/lib` | Missing | Shared libraries that are loaded on their own are [not planned](applications-and-profiles.md#words) |
| `/sys` | Partly | `version`, `uptime`, `threads`, `crashes` and `power` in [commands.rs](../crates/shell/src/commands.rs), and `pins` from the board module [P5] |
| `/proc` | Partly | `ThreadInfo` in [thread.rs](../crates/kernel/src/thread.rs): name, priority, blocked or not, and stack |
| `/apps` | Partly | Static apps with names in [program.rs](../crates/shell/src/program.rs). Installed ones are planned in AR-07 |
| `/run` | Missing | State is in variables of the program |
| `/var` | Partly | Volumes in flash, `crates/auris/src/storage.rs` [P5]. No places for each application |
| `/home` | Missing | There are no users |
| `/tmp` | Partly | A volume in RAM with a fixed size, `crates/auris/src/storage.rs` [P5] |
| `/mnt` | Partly | Volumes have names and are mounted by the program, `tools/board/src/storage.rs` [P5]. Disks outside the chip wait |
| The area that is reserved for larger devices | Nothing to do | No such code exists. See [the boundary](#the-boundary-for-larger-devices) |

**3.1, rules for the tree: partly.** `crates/fs/src/lib.rs` [P5] limits a name to 64 bytes and refuses `.` and `..`. A disk
that has gone and a damaged volume have errors of their own. Writing to RAM in place of flash cannot happen, because the
project names the medium. Missing: absolute paths, listing in pages over several sources, and fixed numbers for
resources. Links do not exist, and nothing needs them yet.

### Section 4: hardware and system

| Part | State | What there is, and what is missing |
|---|---|---|
| 4.1 `/sys` | Partly | As above. Mounts are in `crates/auris/src/storage.rs` [P5], and the reason of the last reset in [reset.rs](../ports/esp32/chip/src/reset.rs), which no command shows. Clocks, interrupts and DMA are not listed |
| 4.2 `/dev` | Partly, and **conflict 1** | The board module gives a program typed devices. Drivers exist for pins, ADC, PWM, UART, I2C, SPI, pulses and 1-Wire. CAN, USB, Ethernet, display, audio and DAC have none |
| 4.3 Layers | Exists | Chip in [ports/esp32/chip](../ports/esp32/chip), kernel side in [ports/esp32/kernel](../ports/esp32/kernel), drivers in [drivers](../drivers), common interfaces in [crates/device](../crates/device/src/lib.rs). No device manager runs on the device: the build does its work |
| 4.4 Board file | Exists, with another format: **conflict 2** | [Board files](../docs/board-files.md) with the checks HW-001 to HW-010 and three warnings: pins, buses, addresses, pull-ups, double use. Power demand is not checked |
| 4.5 Life of a device | Partly | `Board::take` gives all devices once, and [peripheral.rs](../ports/esp32/chip/src/peripheral.rs) keeps one owner for each part of the chip. Errors such as `NoAnswer` and `Restarted` are in [crates/device](../crates/device/src/lib.rs). Missing: a state for each device that others can read, removing a device, and limits for dangerous outputs |

### Section 5: start and firmware

| Part | State | What there is, and what is missing |
|---|---|---|
| 5.1 `/boot` | Partly | The facts are there, but not as a list to read |
| 5.2 Order of the start | Exists | [Bootloader](../ports/esp32/bootloader/src/main.rs), then [start](../ports/esp32/start/src/lib.rs). The board file is checked when building, so the device does not check it again. The manager of services is missing |
| 5.3 Places in flash | Exists | [layout.rs](../ports/esp32/chip/src/layout.rs) for four layouts, Nano with one slot. Signed updates, a trial and the way back: [crates/ota](../crates/ota/src/lib.rs), [crates/boot](../crates/boot/src/lib.rs). A lowest accepted epoch is in [epoch.rs](../crates/ota/src/epoch.rs). It stops accidents, and nobody with a cable |
| 5.4 Recovery | Exists | [recovery.rs](../crates/boot/src/recovery.rs) takes a new program over the cable |
| 5.4 Targets for the start | Missing | There is one way to start. Nothing chooses a set of services |

### Section 6: configuration, packages and data

| Part | State | What there is, and what is missing |
|---|---|---|
| 6.1 Configuration | Partly, and **conflict 3** | The build checks `auris.toml`. Settings survive a power cut, have a type and a default: [crates/storage](../crates/storage/src/lib.rs), and `crates/storage/src/typed.rs` [P5]. Missing: ranges, and a check across several settings |
| 6.1 Passwords and keys | Partly | Pairing keys are in the store, and no command shows them. Nothing there is encrypted |
| 6.2 Applications | Missing, planned | AR-04 to AR-08: package, place in flash, loader, manager, checks |
| 6.3 Tasks | Partly | Threads have a number with a generation in [sched.rs](../crates/kernel/src/sched.rs), so an old name never means a new thread. Memory and rights for each are missing |
| 6.3 Messages and events | Partly | `Queue`, `Mutex` and semaphores in [sync.rs](../crates/kernel/src/sync.rs), inside one program. Between applications: AE-01 |
| 6.3 Logs | Partly | A bounded buffer in [buffer.rs](../crates/log/src/buffer.rs), and crash records in flash in [crates/crash](../crates/crash/src/lib.rs). No log is kept in flash |

### Section 7: the contract for resources

| Part | State | What there is, and what is missing |
|---|---|---|
| 7.1 Providers | Missing | The nearest is the trait `Device` in [commands.rs](../crates/shell/src/commands.rs), which a chip fills for the shell. Files: **conflict 4** |
| 7.2 Kinds of resources | Partly | Each kind has an interface of its own: files, settings, device classes, queues. No common description |
| 7.3 Identity | Partly | Device classes have names with a version, such as `sensor.light.v1`. Resources have no number |
| 7.4 Handles | Missing | Open files know which mount they belong to, `crates/fs/src/lib.rs` [P5]. Devices are Rust values with one owner. No handle carries rights |
| 7.5 Errors | Partly | Files, settings and devices each have a clear list of errors. No common list |
| 7.5 Limits and time | Exists | Fixed tables, no general heap. Waiting takes a `Deadline`, in [time.rs](../crates/kernel/src/time.rs). Four files can be open in a volume [P5] |
| 7.5 Power cuts | Exists | Settings in [crates/storage](../crates/storage/src/lib.rs), files in `crates/fs` [P5]. Real power cuts while files are written [were not tested](#what-was-not-checked) |

### Section 8: shell

| Part | State | What there is, and what is missing |
|---|---|---|
| 8.1 Terminal | Exists on the cable | `auris shell` with history and Tab on the computer, and a plain prompt: [crates/shell](../crates/shell/src/shell.rs). In a release only by choice, and signed. Remote: **conflict 5** |
| 8.2 Commands | Partly, and **conflict 6** | See the next table |
| 8.3 Scripts | Missing, and **conflict 7** | `auris shell "threads"` runs in a script on the computer, with an exit code |
| 8.4 Behavior | Partly | Exit codes 0 to 3, exact arguments, output with a limit. Missing: output for programs. `--json` only wraps the text |

| Commands of the specification | Today |
|---|---|
| `ls`, `cat`, `cp`, `mv`, `rm`, `mkdir` | The same names, in volumes only [P5] |
| `rmdir`, `df`, `touch` | `rm` for an empty folder, `space`, and `write` [P5] |
| `ps`, `top` | `threads`. Processor time only if the program asks for it, with [times.rs](../crates/kernel/src/times.rs) |
| `uname`, `uptime`, `dmesg`, `reboot` | `version`, `uptime`, `crashes`, `restart` |
| `help`, `history` | `help`. The history is on the computer |
| `powerctl`, `boardctl` | `power`, and `pins` [P5], only to read |
| `otactl`, `pkgctl` | `auris ota` and `auris add`, on the computer |
| `appctl`, `systemctl` | `app`, planned in AR-11. `systemctl` becomes an alias of it |
| `pwd`, `cd`, `stat`, `tree`, `find`, `grep`, `du`, `free`, `which`, `devctl`, `resctl`, `logctl` | Missing |
| `mount`, `umount`, `sync` | Missing on purpose: the shell never mounts a volume |
| `chmod`, `chown`, `id`, `whoami`, `secctl` | Missing: there are no users |
| `kill`, `jobs`, `fg`, `bg` | Missing. The kernel cannot stop a thread: **conflict 8** |
| `echo`, `env`, `export`, `alias`, `exit`, `ash` | Missing. They belong to scripts, except `exit`, which is Ctrl-D |
| `netctl`, `radioctl` | Missing |

### Section 9: manager of services

| Part | State | What there is, and what is missing |
|---|---|---|
| 9.1 Kinds of units | Missing | Services of the system are tables such as `[services.power]` in `auris.toml`. Work by time is in [schedule.rs](../crates/clock/src/schedule.rs) |
| 9.2 Description of a unit | Partly, planned | Threads have a name, a priority and a stack in the code. AR-04 plans a `manifest.toml` for a package |
| 9.3 Commands | Missing, planned | AR-11: `start`, `stop`, `restart`, `enable`, `disable`, `list` and `info` behind `app`. **Conflicts 6 and 8** |
| 9.4 Supervision | Partly | [crates/supervisor](../crates/supervisor/src/lib.rs) notices a thread that no longer answers and restarts the whole device. It has no order, no dependencies and no limit for restarts. AR-10 plans a watchdog and a limit for each application |

### Section 10: security

| Part | State | What there is, and what is missing |
|---|---|---|
| 10.1 Who may do what | Partly, and **conflict 9** | In a release, each shell command is signed by the owner of a key: [access.rs](../crates/shell/src/access.rs). AR-09 plans permissions for applications. A record of who did what is missing |
| 10.2 A tree for each application | Missing | AR-09 plans a short list of permitted devices and settings instead |
| 10.2 Real isolation | Missing, and said so | The ESP32 cannot lock in a native application. The [agreed plan](applications-and-profiles.md#applications) says it |
| 10.3 Safety | Partly | Outputs go off at a panic and before `restart`. The shell cannot change a pin. Limits for the outputs are up to the program |

### Section 11: profiles

| Part | State | What there is, and what is missing |
|---|---|---|
| Flash budgets | Exists, same numbers for Nano, Lite and Micro | [profile.rs](../tools/board/src/profile.rs) and the [build report](../docs/build-report.md). Micro Plus: **conflict 10** |
| RAM budgets | Partly | The build report checks the regions of the ESP32. No profile has a minimum for RAM |
| Table of features | Partly, and **conflict 11** | Cargo features and `auris.toml` choose. The build refuses code for the radio, the ADC, updates or the battery that nobody asked for, in [extras.rs](../tools/cli/src/extras.rs) |
| Measured sizes | Partly | Flash, memory and stacks are measured. The time to find a path does not exist yet |

### Section 12: folders of the repository

**Exists in another form, conflict 12.** `crates`, `ports`, `drivers`, `boards` and `tools` hold almost everything in the list.
Only the tree of names, rights and the manager would be new.

### Section 13: order and checks

**Conflict 13** is about the order. The phases of the specification compare like this:

| Phase there | State here |
|---|---|
| 0 Inventory | This page |
| 1 Resource core | Missing |
| 2 Hardware | Partly: everything but the tree |
| 3 Start and configuration | Partly: everything but `/boot` and the check of settings together |
| 4 First shell | Exists, without moving through a tree |
| 5 System manager | Missing. Only supervision exists |
| 6 Storage and applications | Storage partly [P5], applications planned in AR |
| 7 Security | Partly: signed commands. The rest is planned in AR-08 and AR-09 |
| 8 Validation | Partly: tests on the computer, in the emulator and on the ESP32 for what exists |

Its list of 16 checks at the end, in the same order:

| Check | Today |
|---|---|
| Nothing of the reserved area in small profiles | Holds, because no such code exists. No test looks for it |
| The start needs no shell and no writable files | Holds |
| The tree works without writable storage | Nothing to check yet |
| One identity for a device, by number and by name | Missing |
| Hardware that is not there is absent or refused | Holds when building |
| Bad paths and old handles are refused | Partly: names of files, and numbers of threads |
| What is not allowed fails | Partly: the signed shell. Programs have no rights |
| Limits, time limits and errors that agree | Partly: no common errors |
| Conflicts of drivers, and circles between services | Partly: drivers only |
| The shell looks around and manages | Partly: it looks |
| States are real | Holds for threads |
| Settings survive failures | Holds in tests on the computer that cut the power |
| Tests of updates fit the real layout | Holds for all four layouts |
| Logs are bounded and hold no secrets | Bounded. Secrets are up to the program |
| Sizes and times are recorded | Holds for what exists |
| Isolation is only claimed if proven | Holds: none is claimed |

## What to reuse

| For | Take | Instead of |
|---|---|---|
| Values in the tree | The trait `Device` in [commands.rs](../crates/shell/src/commands.rs) | A second way to ask the kernel |
| Names of devices | The list that `pins` uses, made in [module.rs](../tools/board/src/module.rs) [P5] | A table that is written by hand |
| Numbers that are used again | The generation of `ThreadId` in [sched.rs](../crates/kernel/src/sched.rs) | A new scheme |
| Files | `crates/fs` and the volumes of `auris.toml` [P5] | Another file system |
| Persistent configuration | [Settings](../docs/storage.md) | TOML files on the device |
| Who is allowed | The keys of the [device shell](device-shell.md#signing-in) | Passwords and users |
| Failures | [crates/supervisor](../crates/supervisor/src/lib.rs) and crash records | A second watchdog |
| Services | The manager of AR-06 and AR-07 | A second manager |

## Steps

Each is small, and each can be the last one. Step 2 needs only what is in `main`. Steps 3 and 4 need the files and the list
of pins of phase 5. So their branch takes in `feature/phase-5-rest`, and goes to `main` only after phase 5 has.

### 1. Agree on the names

Done: [the page](../docs/names.md) has each name, what belongs there, and which file is the source. Names without a source stay
out. No code.

**Proof:** each name on the page has a source that exists.

### 2. The tree, as a package of its own

A small package without a chip, a heap or `unsafe`. It finds a path, lists a folder in pages into a buffer of the caller,
and reads one value as text. It only reads. Paths are absolute, and have a fixed greatest length and depth.

It has no handles yet, because nothing would hold one: a value is read in one call.

**Proof:** tests on the computer for names that are empty, too long or not UTF-8, for `..` above the root, for folders
larger than the buffer, and for two names of one thing. `hello` stays the same to the byte.

### 3. What the system knows, in the shell

```
lamp> ls /
boot  mnt  proc  sys
lamp> cat /sys/uptime
```

- `/sys`: version, uptime, reason of the last reset. `/boot`: slot, trial, layout. `/proc`: the threads. The layout names the
  profile. The name of the board is not there, because no program knows it yet.
- `/mnt/data/a.txt` is the same file as `data/a.txt` today. The short form stays.
- The commands belong to the program, like those for files and `pins`. Who does not name them pays nothing.
- No key, no secret, no raw memory and no setting of the system is in the tree.

**Proof:** in the emulator and on the ESP32, each value is the same as that of the command that exists. A test walks
the whole tree, and finds no name that the page of step 1 does not have.

### 4. The devices of the board file

`/dev/status_led` and `/dev/gpio/23` show the same device: its driver, its class and its pins. It is a list, and nothing
is switched or measured through it. The state is shown only where the system knows it, otherwise "not known".

**Proof:** a test goes through every device of a board file by both names. A device that is not in the file is not in the
tree. No pin changes meanwhile.

### 5. Handles and rights, with AR-02 and AR-09

An installed application opens a device of the board file by its name, because no compiler can check both sides together.
It gets a number with a generation. The rights come from its permitted list, and each call checks them.

**Proof:** the tests of AR-09, and also: a handle from before a restart of the application is refused, and so is one of
another application.

### 6. Managing applications, with AR-06, AR-07, AR-10 and AR-11

States as in section 9.4, a limit for restarts, and the difference between what was asked for and what is. Which
application needs which other one comes with AE-01.

`systemctl` is an alias of `app` in the shell of the device: `systemctl start meter` does exactly what `app start meter`
does. It is the same code behind a second name, with the same words, the same rights and the same answers. A word that
`app` does not have is refused, and `help` names it as an alias. It manages installed applications only, and no part of
the firmware.

**Proof:** the tests of AR-10. Also: after the last allowed restart the application stays stopped, with the reason, and
a part of the system cannot be stopped. Each word gives the same result behind `app` and behind `systemctl`.

## What it costs

**None of these steps is measured, because none exists.** What is known from parts that are alike:

| Part that exists | Flash | RAM | From |
|---|---|---|---|
| `hello`, to compare | 41,024 bytes in Micro, 36,416 in Nano | Not in that source | [Nano and Lite](nano-and-lite.md) |
| Open shell, with nothing else on the cable | 13,712 bytes in Micro, 16,288 in Nano | 3,072 of its 6,144 bytes of stack, in the emulator | [Device shell](device-shell.md) |
| Commands for files | About 3.5 KB | 5,488 of 8,192 bytes of stack, for the whole shell | `proposals/device-shell.md` and `benchmarks/files-esp32.txt` [P5] |
| Files, volumes and both disks | 15,960 bytes | 3.1 KiB of stack, calculated | `benchmarks/volume-test-esp32.txt` and `proposals/storage-api.md` [P5] |
| Processor time for `threads` | About 850 bytes, and 532 of instruction memory | 512 bytes | `apps/docs/content/docs/cli/tasks.md` |

What that means for each profile:

| Step | Nano | Lite | Micro | Micro Plus |
|---|---|---|---|---|
| 1 | None | None | None | None |
| 2 to 4 together | Not measured. The shell has 96 bytes left of its 16 KiB, so the tree has to be counted by itself and stay off unless chosen | Not measured | Not measured. Tight beside Bluetooth, see below | Not measured. The profile does not exist yet |
| 5 and 6 | None: no installed applications | None at first. Installed applications are optional after v0.1 | Not measured. AR-01 measures the loader first | Not measured |

- **Micro with Bluetooth** was [planned with 634 to 688 KiB](applications-and-profiles.md#applications) of its 704. That
  leaves 16 to 70 KiB for the tree and the whole application runtime.
- **The file system** has 424 bytes left of its limit of 16 KiB, so the tree must not add code there.
- **Limit for steps 2 to 4: 5 KiB of flash together, in every profile, and no fixed RAM of their own.** It was 4 KiB,
  chosen because the commands for files take about 3.5 KB. The system, the threads and the files took 4,080 bytes of it,
  so there was no room for the devices. `scripts/shell_test.sh` measures it with the three devices of its board file and
  fails above it. Each further device takes about 160 bytes more.

## What to leave out, or do later

| What | When | Why |
|---|---|---|
| `/bin`, `/lib`, `/home` | Leave out | `help` lists the commands. There are no shared libraries and no users |
| `/etc` with files | Leave out | Settings and `auris.toml` do this. A device needs no parser for TOML |
| `/run`, `/tmp`, `/var`, `/apps` | With AR-05 and AR-07 | They only make sense when applications come and go |
| Reading a sensor or switching a light by path | With step 5 | Each device has one owner. A second one would undo its work |
| `cd` and `pwd` | After step 4, in `auris shell` on the computer | Each command has a session of its own on the device, so the computer has to remember the folder |
| Scripts on the device, pipes, jobs | Later, with a plan of its own | The computer can already run scripts. On the device it takes an interpreter and limits for it |
| `chmod`, `chown`, users and groups | Leave out | The format for files has no owner. A key says who is allowed |
| Several targets for the start | With Micro Plus, if needed | Recovery already has its own way |
| Events from the tree | With AE-01 | So that there is one way for messages |
| A record of who did what | With AR-08 | Installing is the first thing that is worth recording |
| CAN, USB, Ethernet, display, audio, DAC | When a device needs one | No device to test with was named |
| Cards and other outside disks | Step 6 of the storage plan | It needs a real device to test with |
| Output for programs, in place of text | With AR-11 | The tools need it for lists of applications |

### The boundary for larger devices

The specification reserves one area of the tree for larger devices, and forbids it in Nano, Lite, Micro and Micro Plus.
Nothing has to be built for that. This page does not name the area, because the repository is public. A test that looks
for it in finished programs makes sense once such code exists.

## Where it conflicts with what was decided

| | The specification | Decided or built before | Agreed |
|---|---|---|---|
| 1 | A program opens `/dev/sensors/temperature` while it runs | The compiler checks each device of the [board file](../docs/board-files.md), and one thread owns it | Keep. Paths only for reading the list, and for installed applications |
| 2 | `[resources.status_led]` with `class = "gpio"` and `pin` | `[devices.status_led]` with `driver` and `bind`, and [device classes](device-classes.md), agreed on 29 December 2026 | Keep |
| 3 | TOML files in `/etc` on the device, also for units | `auris.toml` is read when building, and settings are typed values | Keep |
| 4 | LittleFS and FAT as possible file systems | A file system of our own, decided on 27 December 2026 | Keep. FAT only if cards have to be read by a computer, with a new decision |
| 5 | A remote terminal, if the device has a network | The shell is [only on the cable](device-shell.md#safety). Bluetooth has pairing and roles of its own | Keep |
| 6 | `systemctl`, `reboot`, `ps`, `dmesg`, `otactl`, `pkgctl` | `app`, `restart`, `threads`, `crashes`, `auris ota`, `auris add` | Keep one name for each thing. The one exception is `systemctl`, as an alias of `app` |
| 7 | Scripts with variables, conditions and loops on the device | [Not in the first version](device-shell.md#not-in-the-first-version) of the shell | Keep |
| 8 | Stop and restart each service | The kernel [cannot stop a thread](device-shell.md#what-there-will-not-be), because its locks and buses would stay taken. The supervisor restarts the whole device | Keep for the firmware. Only installed applications can be stopped, because AR-06 gives back what they held |
| 9 | Users, groups, `chmod`, and a prompt with `admin@` | A key for each person, and no roles in the first version | Keep |
| 10 | Micro Plus: 240 MHz, 512 KiB of RAM, 4 MiB of flash | The limits are open until a benchmark sets them. [profile.rs](../tools/board/src/profile.rs) plans 4 to 16 MiB | Take the numbers as a wish into the plan for Micro Plus |
| 11 | No installed applications in Lite | [Optional after v0.1](applications-and-profiles.md#what-a-profile-can-do-with-applications), agreed on 1 January 2027 | Keep |
| 12 | New top folders such as `hal`, `rvfs` and `system-manager` | `crates`, `ports`, `drivers`, `tools` | Keep, and add one package |
| 13 | Eight phases of its own | One piece at a time. AR comes after M7 and before v0.1 | Steps 2 to 4 first, and the rest inside of AR |

Two smaller points. The specification says "secure boot", and public text here says "signed start" and "signed updates".
And the page of the [device shell](device-shell.md#what-there-will-not-be) still says that `threads` never shows processor
time, although that has been built since, as a choice of the program.

## What was not checked

- Nothing was built or run for this page.
- Files with a real power cut, and a signed release with the commands for files, are open in
  `benchmarks/files-esp32.txt` [P5].
- The tickets were read, and may change before AR starts.
- Names and commands can still change, because phase 5 is at work on the shell and the files.

## Decided on 2 January 2027

1. **The tree is only for looking, and programs keep their typed calls.** The compiler finds a missing device before it
   reaches a customer, and a path cannot.
2. **Handles, rights and the manager are a part of the application runtime, and do not come before it.** Otherwise there
   would be two managers and two lists of rights.
3. **Steps 2 to 4 come before AR-02.** Applications need the names of the devices. *Changed the same day:* they start at
   once, and not only after M7. What they need of phases 5 and 6 is merged into their branch first.
4. **The words that exist stay, with `app start` and `app stop`. `systemctl` is an alias of `app`.** The alias was added by
   the owner, for people who know it from Linux. It promises no units of systemd.
5. **No part of the firmware is stopped while the device runs, only installed applications.** The kernel cannot give back
   what a stopped thread held.
6. **Scripts on the device, users with `chmod`, and a remote terminal stay out for now.** Each needs a plan of its own, and
   the computer and the keys cover the need today.
7. **5 KiB of flash is the limit for steps 2 to 4, and the tree is off unless a program names it.** Nano and Micro with
   Bluetooth have little room, and nobody should pay for what they do not use. The devices are a choice of their own,
   also off unless a program names them. The limit was 4 KiB at first, and was raised on the same day for the devices.
8. **This page may be in the public repository.** It leaves out the reserved area, and the profiles that it names are
   already public.
