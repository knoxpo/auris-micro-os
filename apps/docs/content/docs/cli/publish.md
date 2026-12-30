---
description: Put a package of your own into a private registry, where other projects can use it.
branch: phase/5-packages-and-power
code: [tools/cli/src/publish.rs, tools/cli/tests/publish.rs, proposals/private-registry.md]
---

# auris publish

```bash
auris publish
```

Run it in the folder of a package. It checks the package, packs it with Cargo and adds it to a private registry, in one commit. It never pushes. Nobody else has the package until you do that yourself.

The registry is a Git repository of plain files, and you work in a checkout of it. Cargo reads the files as they are, so no server is needed. The [proposal](https://github.com/knoxpo/auris-micro-os/blob/phase/5-packages-and-power/proposals/private-registry.md) has the format and the reasons.

## Once on each computer

Clone the repository of your registry to `~/auris-packages`. Then tell Cargo about it, in `~/.cargo/config.toml`:

```toml
[registries.auris-private]
index = "sparse+https://packages.example.com/index/"

[source.auris-private]
registry = "sparse+https://packages.example.com/index/"
replace-with = "checkout"

[source.checkout]
local-registry = "/path/to/auris-packages"
```

The address goes into every `Cargo.lock`, so take one on a domain that you keep. Nothing has to answer there. Write the path out, because Cargo does not know `~`.

The checkout needs two things: the folder `index` with its `config.json`, and the file `prefix`. It holds the word that every package name starts with, such as `acme`.

If your checkout is in another folder, set the variable `AURIS_CHECKOUT` to it. Then `auris add`, `auris build` and `auris publish` find it. The path for Cargo above has to be the same.

## The package

```toml
[package]
name = "acme-pressure"
version = "1.0.0"
edition = "2024"
publish = ["auris-private"]     # Cargo then refuses to send it to crates.io

[package.metadata.auris]
schema = 1
kind = "library"
```

[Packages](https://github.com/knoxpo/auris-micro-os/blob/phase/5-packages-and-power/docs/packages.md) describes the last table. Commit everything first, also `Cargo.lock`. Then others can make the same package again and compare it. Without that file in Git, the package is refused.

A new version changes two files. After you raise `version`, run this and commit both:

```bash
cargo update --workspace
```

## What it does

1. It pulls the checkout with `--ff-only`. Without a remote it pulls nothing, and says so.
2. It checks the package, and packs it with `cargo package`. This also builds the packed copy on your computer.
3. It adds the package and its line in the index to the checkout, in one commit.

For a [driver that a board file can name](../../../../../docs/packages.md#drivers-for-board-files), step 2 also writes the call that a board file would lead to, and compiles it against the packed copy, with the versions in your `Cargo.lock`. So a type, a name or a class in `Cargo.toml` that the code does not have is refused here, and not in somebody's project. Each option has its default or its first value there. Nothing of the driver runs.

```text
Added acme-pressure 1.0.0 to auris-private
  checkout  /Users/you/auris-packages
  file      acme-pressure-1.0.0.crate, 922 bytes
  SHA-256   a162586787e7c634bebb63bf96b17e8e986eaaadbbaa4d9ef467451949339263
  commit    7b0082f
  packed    .cargo_vcs_info.json
            .gitignore
            Cargo.lock
            Cargo.toml
            Cargo.toml.orig
            src/lib.rs

Nobody else has it yet. Look at the packed files, and then push:
  git -C /Users/you/auris-packages push
```

If something fails, the package is not added. What the pull brought stays. The same goes for Ctrl-C from step 2 on: the command takes back what it has begun, and ends with exit code 130.

If the command is killed or the computer goes off in the short moment of step 3, half a package can stay in the checkout. The next `auris publish` then refuses to go on and lists it. Do not commit it. This puts it aside:

```bash
git -C ~/auris-packages stash --include-untracked
```

| Option | Meaning |
|---|---|
| `--checkout <DIR>` | The checkout of the registry. Without it, the folder in the variable `AURIS_CHECKOUT`, or `~/auris-packages` |

## What it refuses

These end with exit code 1 and change nothing in the checkout, except for what the pull brings:

| Refused | Why |
|---|---|
| A version that is there already | A version is never replaced. Raise `version` |
| No `[package.metadata.auris]`, or a wrong one | `auris build` would refuse it too |
| `publish` that is not exactly `["auris-private"]` | The package could go to crates.io by mistake |
| A name without the prefix, or with anything but small letters, digits and `-` | The prefix keeps your names apart from those on crates.io |
| The name of a package of Auris itself, such as `auris-kernel` | Two packages would have one name |
| A dependency from Git, or from a folder without a version and `registry = "auris-private"` | Cargo would drop the address or the folder, and take a package of that name from crates.io |
| A dependency from crates.io whose name has the prefix, or is in the registry | It is somebody else's package, or `registry` was forgotten |
| A dependency on Auris itself, except `auris-device` | The rest of Auris is in no registry yet. Such a package stays a Git package |
| `auris-device` from anywhere else than `auris-private` | A project could not put the copy of Auris in its place |
| A class of version 2 or later in `provides` without version 1 | The driver would not work in programs that exist |
| A driver whose call from a board file does not compile | Every project that uses it would fail |
| A `.cargo` folder in the package | It can hold a token |
| A link in the package, a file in a linked folder, and a `readme` or `license-file` outside the package | Cargo packs what they lead to. That can be a private file |
| A file name with characters that a screen does not show | You could not see in the list what is packed |
| Changes that are not committed, in the package, in the `Cargo.toml` and `Cargo.lock` of its workspace, or in the checkout | Nobody could compare the package with its source, or they would end up in the commit |
| A `Cargo.lock` that is not in Git, or does not fit `Cargo.toml` | Nobody could make the same package again |
| A dependency from `auris-private` that is not there yet | Publish that one first |
| A link in the index of the checkout | Writing would follow it out of the checkout |
| C code without `c_code = true` | Users have to know about it |

A dependency only for tests may come from Git or a folder, if it has no version. Cargo leaves it out of the package.

## auris-device

A driver for a [kind of device](../drivers/device-classes.md) depends on `auris-device`, the one package of Auris that a registry has. It comes from the folder `crates/device` of the repository of Auris, and `auris publish` there publishes it. It has to be in the registry, and pushed, before a driver that depends on it.

```toml
auris-device = { version = "0.1", registry = "auris-private" }
```

The drivers in the repository of Auris also name its folder. They write the address of the registry as `registry-index`, and not `registry`, so that a build of the repository needs no settings for Cargo.

## If somebody else was faster

Git then refuses your push. The next `auris publish` cannot pull, and lists your commits that were never pushed. Throw them away and publish again. **The first command deletes everything in the checkout that is not pushed:**

```bash
git -C ~/auris-packages reset --hard '@{upstream}'
auris publish
```

If it says that somebody has rewritten the history of the remote, do not do that. A package that was published can be another one now. Find out first what happened.

## Use the package

```bash
auris add acme-pressure
```

[`auris add`](add.md) shows first what comes along with it. With plain Cargo, always write `cargo add acme-pressure --registry auris-private`. Without `--registry`, Cargo looks on crates.io, where somebody else can have a package of the same name. [`auris build`](build.md#packages-that-it-refuses) refuses that one, but `cargo build` and editors do not.

## If a version is bad

There is no command for this yet. In the checkout, open the file of the package below `index`, such as `index/ac/me/acme-pressure`. Write `"yanked":true` in place of `"yanked":false` in the line of the version, then commit and push.

Projects that have this version in `Cargo.lock` still build. New ones do not get it, and `cargo update` goes back to an older one that fits. The package file stays where it is.

## What is tested

On one Mac, with registries that the tests make themselves: each refusal above, Ctrl-C while Cargo builds and while Git commits, a remote in another folder, that Cargo finds, unpacks and builds the published package, a yanked version, and a package that was changed afterwards. Not tried: a registry on a real host, Windows and Linux.
