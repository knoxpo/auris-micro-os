---
description: Make a key, sign a release, and send it over the USB cable to a device that runs.
branch: phase/5-packages-and-power
code:
  - tools/cli/src/ota.rs
  - tools/cli/src/ota/key.rs
  - tools/cli/src/ota/release.rs
  - tools/cli/src/ota/link.rs
  - tools/cli/tests/ota.rs
---

# auris ota

Three commands bring a new version to a device while its program goes on running. The program has to [take updates](../ota/cable.md#add-it-to-a-program).

```bash
auris ota key                                       # once
auris ota sign                                      # for each version
auris ota install target/auris/lamp-0.2.0.ota
```

This works on the ESP32, from a Mac. [What was tested](../ota/cable.md#what-is-tested) has the details.

## auris ota key

Makes a pair of ECDSA P-256 keys. Without a name, the pair is called like the project.

| File | Where | What to do with it |
|---|---|---|
| Private key | `~/.auris/keys/<name>.key` | Keep it secret, and keep a copy. It signs |
| Public key | `<name>.pub` in the project | Put it in the program, and in git |

The public key belongs into one of two lists of the program. `auris` cannot know which one, so it prints the line for each. They differ by a `*`:

| List | Whoever has the private key can |
|---|---|
| `keys` of [`update::Product`](../ota/cable.md#add-it-to-a-program) | Replace the program on your devices |
| [`shell::Access`](../sdk/shell.md#the-key) | Run the commands of a release, with `auris shell` |

Never put one key into both. The shell refuses a key that is also for updates.

**The private key is not encrypted.** Whoever can read the file can do what the table says. Only your user can read it, but a backup or a stolen disk may hold it too. Encrypt the file yourself if you need more, and keep the only readable copy offline.

If you lose the private key, devices in the field take no more updates. You then have to write to each one over the cable with [`auris flash`](flash.md).

| Option | Meaning |
|---|---|
| `--file <FILE>` | Puts the private key somewhere else. A place that git would take is refused |
| `--id <N>` | The number of the key, which each release names. Without it, 1 |
| `--public` | Makes no new key, and writes the public one again |

No key is ever overwritten or printed. The variable `AURIS_HOME` replaces `~/.auris`.

On Windows, this command stops with an error. Auris cannot make a file there yet that only you can read.

## auris ota sign

Builds the project and writes one file, `target/auris/<product>-<version>.ota`. A device takes only a version that is higher than its own, so raise `version` in `Cargo.toml` first. Two signatures of the same build with the same key are the same, as RFC 6979 describes.

| Option | Meaning |
|---|---|
| `--key <FILE>` | The private key. Without it, the one called like the product |
| `--no-build` | Signs the result of the last build |
| `--locked` | As for [`auris build`](build.md) |
| `--file <FILE>` | Signs the program in this `flash.bin`, also outside a project |
| `--product <NAME>` | The name in the program. Without it, the name of the project |
| `--boards <LIST>` | The board revisions that it runs on, such as `1,2`. Without it, 1 |
| `--epoch <N>` | The security epoch, for a program that does not name one itself. A program with `auris::update` does, and then another number here is an error. Devices with a higher one refuse the release |
| `--sequence <N>` | The number of the release. No device checks it yet |
| `--out <FILE>` | Where the release goes |

Beside the release, it writes a file that ends in `.tools.json`, with the [versions of the tools](tools.md) that made the program. With `--file` nobody knows them, and it says so. The file is not signed, and no device reads it.

A program that names no epoch takes no updates over the cable. Devices would install it, and could not be updated that way again. So without `--epoch` it is not signed. Give a number if you mean it, or if your program uses `auris-ota` directly.

It always makes [a release](build.md#a-release), so a [shell](../sdk/shell.md#in-a-release) in it is left out or wants a signature. `--no-build` and `--file` refuse a program with an open shell, or with one that has no key. No option changes that.

A project for [Nano](../boards/profiles.md#nano) is refused, because its devices have one slot.

The file holds these bytes. Numbers have the lowest byte first:

| Bytes | Holds |
|---|---|
| 0 to 3 | The text `AURE` |
| 4 to 5 | The version of this format, 1 |
| 6 to 7 | The length of the manifest |
| 8 to 71 | The signature of the manifest |
| from 72 | The manifest, then the image. The manifest holds the length and the SHA-256 of the image |

## auris ota install

Checks the file, asks the device who it is, sends the release, and waits until the new version has proved itself. For 120 KiB, this took 22 seconds on the ESP32: 13 for the transfer, and the rest for the offer, the restart and the trial.

If the cable comes off or you press Ctrl-C during the transfer, the device goes on with its old version. Run the same command again, and it continues where the device last saved its progress, at most 64 KiB back.

A new version with a [supervisor](../sdk/supervisor.md) has 60 seconds for its self-test. The command waits for the result, for up to 90 seconds.

Once everything was sent, the device no longer needs the computer. It restarts with the new version by itself, also if you press Ctrl-C then. If you run the same command again and it says that the device runs this version already, the update has worked. That still ends with exit code 1, because `auris` sees only the number of the version there, and not whether it is the same build.

| Exit code | Meaning |
|---|---|
| 0 | The new version runs and has confirmed itself |
| 1 | The device refused the release, or went back to its old version, or its program was not ready, or you pressed Ctrl-C |
| 3 | No device answers, or it stopped answering. Or it has the new version, but has not restarted within 45 seconds, because its program does not agree yet |

`--port` chooses [the port](index.md#which-port). With `--json`, the result has `version`, `version_before`, `image_bytes` and `continued_at`, the byte where the transfer went on.

Close `auris monitor` first: only one program can have the port. While an update runs, the text of the device is not shown.

## auris ota recover

For a device on which no program can start. It sends a program to the bootloader, which checks a signature only with [signed start](../ota/signed-start.md). [Recovery over the cable](../ota/recovery.md) describes it. With `--release`, it sends [a release](build.md#a-release), whose shell is not open. A device with signed start on needs that if the program has a shell.
