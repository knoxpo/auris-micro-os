---
description: Add a package to your project, and see first what it brings and what of it runs on your computer.
branch: phase/5-packages-and-power
code: [tools/cli/src/add.rs, tools/cli/tests/add.rs, scripts/registry_test.sh, proposals/private-registry.md]
---

# auris add

```bash
auris add acme-pressure
```

Run it in a project. It shows what the package is, every other package that comes along, where each one is from, and which of them run code on your computer. Then it asks. Before you say yes, nothing of the new packages runs and your project does not change.

```text
acme-pressure 1.0.0, from auris-private
  driver, needs an I2C bus, fits esp32 and micro
  Also new: small 1.0.0, from crates.io
  Runs code on this computer when it is built: nothing
Add it?
  Yes  change Cargo.toml and Cargo.lock
  No   change nothing
```

## Where packages come from

Without an option, it looks in your private registry. [auris publish](publish.md#once-on-each-computer) says how to set one up. `auris add` does not pull the checkout, so do that first if a package is new:

```bash
git -C ~/auris-packages pull --ff-only
```

| Option | Meaning |
|---|---|
| `--registry <NAME>` | Another registry. `crates-io` is crates.io |
| `--git <URL>` | A Git repository, with `--tag <TAG>` or `--rev <COMMIT>` to fix the version |
| `--path <DIR>` | A folder on your computer |
| `--features <LIST>` | Features to turn on, such as `a,b` |
| `--no-default-features` | Without the features that are on by default |
| `--allow-build-scripts` | Adds it without asking, even if packages run code on your computer |
| `--checkout <DIR>` | The checkout whose names it compares with. Without it, the folder in the variable `AURIS_CHECKOUT`, or `~/auris-packages` |

A version goes behind the name, such as `acme-pressure@1.2`.

`--checkout` does not change where the package comes from. The settings for Cargo decide that. If they name another folder, and the checkout does not have the package, `auris add` stops.

It always adds to the project, which is the folder with `auris.toml`. In the folder of another package inside the project it stops, because `cargo add` there would mean that package.

## Packages that run code on your computer

Some packages have a build script, or macros. Cargo runs both on your computer while it builds, with all that you may do there. So `auris add` names them, also those far behind the package that you asked for, and the first answer is no:

```text
  Runs code on this computer when it is built: acme-sensor 1.0.0, with a build script
```

If nobody can answer, as in a script, such a package is not added and the exit code is 2. `--allow-build-scripts` allows it. A package that runs no code is added without a question then.

A package can also bring others that only Windows or Linux needs, for example. Your computer does not build them, but the next person's can. They have a line of their own, and one that runs code makes the first answer no too:

```text
  Only for other systems: small-os 1.0.0, from crates.io, with a build script
```

A package that is needed only with a compiler flag, such as `--cfg special`, is in that list too. `auris add` does not look at the flags of your project, so with this flag its build script can run on this computer as well.

**This protects you only while you add a package.** `cargo build`, `auris build` and editors run build scripts without asking. For `auris build`, a project can [refuse all of them](build.md#packages-that-it-refuses). So look at somebody else's project before you open or build it.

**The same goes for `auris add` in somebody else's project.** It uses the settings for Cargo in that project, from `.cargo/config.toml`. It does not start a compiler that they name. But other settings there can still start a program or load a library, such as one for passwords. So look at that file first.

## One copy of auris-device

A driver for a [kind of device](../drivers/device-classes.md) depends on `auris-device`. Auris brings that package itself, so the driver must not take a second copy from the registry. `auris add` writes the entry that sees to it, if the project does not have it, with the address of your registry and the place that `auris` comes from:

```toml
[patch."sparse+https://packages.auris.knoxpo.com/index/"]
auris-device = { git = "https://github.com/knoxpo/auris-micro-os", tag = "v..." }
```

An Auris from before the kinds of devices has no `auris-device`. Its projects get no entry. A driver that needs the package is refused there, with the advice to update Auris.

If a driver needs a newer `auris-device` than your Auris has, `auris add` says to update Auris, and changes nothing. A program does not add `auris-device`: it uses it as `auris::device`.

## What it refuses

These end with exit code 1, and your project stays as it is:

| Refused | Why |
|---|---|
| A package from crates.io whose name has the prefix of your registry, or is in it | It is somebody else's package, perhaps after a typing mistake. This counts for packages that come along too, also for those that only other systems need |
| A package from a registry with the name of one of Auris, such as `auris-kernel` | Except `auris-device`, Auris is in no registry |
| `auris-device` itself, or a driver that needs a newer one than your Auris has | It comes with `auris`, and there can be only one copy |
| A package from Git that brings one with a name of Auris or of your registry, from another address | You did not choose that address. It is right if you added it yourself, or if the project has such packages from there already |
| A package from `auris-private` that the checkout does not have | The names were compared with another registry than the one Cargo uses |
| A package that does not fit the chip or the profile of the project, or has wrong metadata | [`auris build`](build.md) would refuse it too |
| A package that runs code, if the project says `build_scripts = "refuse"` | The project does not want any. This is stricter than [`auris build`](build.md#packages-that-it-refuses): it counts also for a package that only a test or another system needs. `--allow-build-scripts` does not change that |
| A project whose own settings give `auris-private` another address than yours | It could show packages of somebody else under that name. So it also stops if only the project names one, and your own settings do not |
| A project that is only one part of a larger Cargo workspace | Its `Cargo.toml` alone does not say everything. Use `cargo add` there |

Without a checkout of the registry, it cannot compare names with it, and says so.

If a registry changes while the question is open, Cargo can choose something that you have not seen. `auris add` then puts `Cargo.toml` and `Cargo.lock` back and tells you.

## How it looks without changing anything

It makes a copy of your `Cargo.toml` and `Cargo.lock` in a folder below `~/.auris/work` and lets Cargo add the package there. Cargo downloads the packages for that, but runs nothing of them. An editor does not see the copy, and it is deleted at the end. It would build a changed project at once, and run the build scripts with it.

## What is tested

On one Mac, with registries that the tests make themselves and without a network: the questions and refusals above, and a driver that was published, added to a project from `auris new` and built into an image for the ESP32. That image ran in the emulator, where the driver measured with a simulated sensor, and not on a board. Not tried: a registry on a real host, a download over the network, an editor that is open meanwhile, Windows and Linux. Ctrl-C at the question changes nothing. In the short moment after it, while Cargo changes the project, it can leave `Cargo.toml` changed.
