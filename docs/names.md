# Names of resources

One tree of names shows what a device has and what it does. This page says which names there are, and where each one comes
from. A program gets it with `auris::tree!`, and its [shell](../apps/docs/content/docs/sdk/shell.md#the-tree-of-names) shows all
of it. The [proposal](../proposals/resources-and-system.md) has the reasons, and the
[roadmap](roadmap.md#ar-application-runtime) the state.

## Rules

- **The tree is for looking.** Nothing is changed, switched or measured through it. A program keeps its typed calls.
- **Each value has one source,** which is the code that a command of the shell already asks. The tree keeps no copy.
- **A name without a source is not there.** Hardware that the device does not have is absent.
- **A path is absolute and starts with `/`.** Only `auris shell` on the computer has [a folder](../apps/docs/content/docs/cli/shell.md#move-through-the-tree),
  and makes whole paths of it. Capital and small letters differ. `.` and `..` are no names, and a path with one
  of them is refused.
- **Never in the tree:** keys, secrets, raw memory, raw flash, and settings. Settings have commands of their own.
- A program has the tree only if it names its commands.

## The names

| Name | Shows | Source |
|---|---|---|
| `/boot/layout` | The flash layout, such as `micro` or `lite-1m` | `FLASH` in [lib.rs](../ports/esp32/chip/src/lib.rs) |
| `/boot/slot` | The slot that the program was started from | `running_slot` in [flash.rs](../ports/esp32/chip/src/flash.rs) |
| `/boot/state` | Whether this version is confirmed or on trial | `Device::version` in [commands.rs](../crates/shell/src/commands.rs) |
| `/dev/<device>/class` | What kind of device it is, or `not known` if the board file does not say it | The [board file](board-files.md) when the program was built, through [module.rs](../tools/board/src/module.rs) |
| `/dev/<device>/driver` | Its driver | The same |
| `/dev/<device>/pins` | Its pins, and the bus that it is on | The same |
| `/dev/gpio/<number>` | The device that has this pin. It is the same device as by its name | The same |
| `/mnt/<volume>/...` | The files of a volume of `auris.toml`, once the program has mounted it | [storage.rs](../crates/auris/src/storage.rs) |
| `/proc/<number>/name` | The name of the thread | `ThreadInfo` in [thread.rs](../crates/kernel/src/thread.rs) |
| `/proc/<number>/priority` | Its priority | The same |
| `/proc/<number>/stack` | The most stack it has used, and its size | The same |
| `/proc/<number>/state` | Running, ready or waiting | `Device::threads` in [commands.rs](../crates/shell/src/commands.rs) |
| `/sys/reset` | Why the chip started | `reason` in [reset.rs](../ports/esp32/chip/src/reset.rs) |
| `/sys/uptime` | The time since the start | `Device::uptime` in [commands.rs](../crates/shell/src/commands.rs) |
| `/sys/version` | The version of the program | `Device::version` in [commands.rs](../crates/shell/src/commands.rs) |

Two details to know:

- **A board file cannot name a device `gpio`,** because that is the folder of the pins.
- **`/dev` has what the board file says,** not what is connected. Nothing there asks a device whether it works. The pins of a
  bus belong to no device, so they are not in `/dev/gpio`.
- **`data/a.txt` stays** the short form of `/mnt/data/a.txt` in the commands for files.

## Names that are kept free

| Name | For | When |
|---|---|---|
| `/apps` | Installed applications | With their manager, AR-07 |
| `/run`, `/tmp`, `/var` | What an application keeps, for a while or for good | With their place in flash and their manager, AR-05 and AR-07 |

`/bin`, `/etc`, `/home` and `/lib` are not used. `help` lists the commands, `auris.toml` and the settings are the
configuration, and there are no users and no shared libraries.

## Commands

The commands of Auris keep their names. `systemctl` will be an alias of `app`, which manages installed applications (AR-11).
It is the only alias.
