---
description: Add package repositories of other people or your own, list them and remove them.
branch: phase/5-packages-and-power
code: [tools/cli/src/marketplace.rs, tools/cli/tests/marketplace.rs, scripts/registry_test.sh, proposals/marketplace.md]
---

# auris marketplace

```bash
auris marketplace add acme/auris-packages
auris marketplace list
auris marketplace remove acme/auris-packages
```

A marketplace is a repository on GitHub with packages for Auris. It is a Git repository of plain files that Cargo reads as a registry. It owns every package name that starts with its prefix, such as `acme-`. The official one is `knoxpo/auris-packages`, with the prefix `auris-`. It is built in, so you need no `add` to use its packages.

## Add one

`auris marketplace add owner/repo` clones the repository with your own `git`, so a private one works if `git` can read it. It runs nothing of the packages. It shows this, and asks:

```text
acme/auris-packages has the names acme-... at sparse+https://raw.githubusercontent.com/acme/auris-packages/main/index/
Its packages can run code on this computer when they are built.
Nobody at Auris checks them. Its owner can change what it offers at any time.
```

The clone is in `~/.auris/marketplaces/<owner>/<repo>`, and the list in `~/.auris/marketplaces.toml`.

| Option | Meaning |
|---|---|
| `--yes` | Adds it without asking. Needed where nobody can answer |
| `--allow-other-address` | Also if its address is outside the repository. At the keyboard, `add` asks whether it is a domain of the owner. Auris cannot check the answer |

Then [`auris add`](add.md) takes a name with its prefix from there.

## The file of a marketplace

The repository has a folder `index` with `config.json`, the packed packages beside it, a `.gitattributes` with `* -text`, and `marketplace.toml`:

```toml
prefix = "acme-"
address = "sparse+https://raw.githubusercontent.com/acme/auris-packages/main/index/"
# private = true
```

The address goes into the `Cargo.toml` and `Cargo.lock` of every project, so take one that you keep. It is `https`, with the host in small letters and a `/` at the end.

## What is refused

| Refused | Why |
|---|---|
| The prefix `auris-` or `crates-io-` | They would look like Auris or crates.io |
| A prefix that is the same as, starts with, or is the start of the prefix of another added one | Both would own the same names |
| A prefix that starts the name of a crate that Auris brings, such as `embedded-` or `esp-` | It would own that crate |
| The address of crates.io, of the official marketplace or of another added one | One address can only be one marketplace |
| An address at `raw.githubusercontent.com` that is not the raw files of the repository itself, or at `github.com` or `github.io` of another owner | GitHub itself says that it is not from this owner |

`auris add` and `auris publish` pull the clone first, with `--ff-only`. Without a network they say that what they know can be old. If the pull fails for another reason, such as a rewritten history or a deleted repository, they stop. If `marketplace.toml` has other values than when you added it, they stop too. Then remove the marketplace and add it again, which shows the values. Somebody else can take a name of an owner or a repository that was freed on GitHub.

A project whose Cargo settings have a line `paths` gets no package from a marketplace: that line puts a folder in the place of a package.

## A private one

With `private = true`, Cargo cannot fetch the files over the web, so it reads them from the clone. `add` shows two `[source]` tables, and after "Yes" writes them into the settings of Cargo, `~/.cargo/config.toml`. It never overwrites a table: with a mirror for this address already, it stops. If Cargo does not work with the new lines, they are taken out again. `remove` takes them out, and leaves your comments there. If you have added something else to those two tables, it stops and asks you to take them out yourself. If `add` is stopped half way, `remove` cleans up.

## Remove one

`remove` deletes the entry, the clone and the settings of a private one. Your projects and their `Cargo.lock` stay as they are. A clone with commits or changes that are not pushed is deleted only with `--discard`, because they are lost then. The official marketplace is built in and stays. After you have added it, `remove` takes away its clone and its settings, so you can also use it when that clone is broken or says something else.

## What is not there

There are no signed indexes, no mirrors, no central list or search, no command that updates or creates a marketplace, and no short form for other hosts than GitHub.

## What is tested

On one Mac, with folders that stand for GitHub and for the addresses, and without a network: each refusal, a private marketplace that is built from its clone, two marketplaces with a package that needs one of the other, and an image for the ESP32 in the emulator. Not tried: a real repository on GitHub, a private repository with a login, the real official address, Windows and Linux.
