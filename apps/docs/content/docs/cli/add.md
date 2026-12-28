---
description: Add a package to your project, and see first what it brings and what of it runs on your computer.
branch: phase/5-packages-and-power
code: [tools/cli/src/add.rs, tools/cli/tests/add.rs, scripts/registry_test.sh, proposals/private-registry.md]
---

# auris add

```bash
auris add acme-pressure
```

Run it in a project. It shows what the package is, every other package that comes along, where each one is from, and which of them run code on your computer. Then it asks. Before you say yes, nothing of them runs and your project does not change.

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
| `--checkout <DIR>` | The checkout of the registry. Without it, `~/auris-packages` |

A version goes behind the name, such as `acme-pressure@1.2`.

## Packages that run code on your computer

Some packages have a build script, or macros. Cargo runs both on your computer while it builds, with all that you may do there. So `auris add` names them, also those far behind the package that you asked for, and the first answer is no:

```text
  Runs code on this computer when it is built: acme-sensor 1.0.0, with a build script
```

If nobody can answer, as in a script, such a package is not added and the exit code is 2. `--allow-build-scripts` allows it. A package that runs no code is added without a question then.

**This protects you only while you add a package.** `cargo build`, `auris build` and editors run build scripts without asking. So look at somebody else's project before you open or build it.

## What it refuses

These end with exit code 1, and your project stays as it is:

| Refused | Why |
|---|---|
| A package from crates.io whose name has the prefix of your registry, or is in it | It is somebody else's package, perhaps after a typing mistake. This counts for packages that come along too |
| A package from a registry with the name of one of Auris, such as `auris-kernel` | Auris is in no registry yet |
| A package that does not fit the chip or the profile of the project, or has wrong metadata | [`auris build`](build.md) would refuse it too |
| A project whose own settings give `auris-private` another address than yours | It could show packages of somebody else under that name |
| A project that is only one part of a larger Cargo workspace | Its `Cargo.toml` alone does not say everything. Use `cargo add` there |

Without a checkout of the registry, it cannot compare names with it, and says so.

If a registry changes while the question is open, Cargo can choose something that you have not seen. `auris add` then puts `Cargo.toml` and `Cargo.lock` back and tells you.

## How it looks without changing anything

It makes a copy of your `Cargo.toml` and `Cargo.lock` in a temporary folder and lets Cargo add the package there. Cargo downloads the packages for that, but runs nothing of them. An editor does not see the copy. It would build a changed project at once, and run the build scripts with it.

## What is tested

On one Mac, with registries that the tests make themselves and without a network: the questions and refusals above, and a driver that was published, added to a project from `auris new` and built into an image for the ESP32. That image was not run. Not tried: a registry on a real host, a download over the network, an editor that is open meanwhile, Windows and Linux. Ctrl-C at the question changes nothing. In the short moment after it, while Cargo changes the project, it can leave `Cargo.toml` changed.
