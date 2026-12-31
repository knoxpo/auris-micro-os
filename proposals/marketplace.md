# Proposal: marketplaces

Status: proposed on 31 December 2026. The owner agreed with all eight recommendations the same day.
Steps 3 to 6 are built and were tried with folders on one Mac, without a network. Of step 1, only
the new word in `publish` of `auris-device` and the two drivers is done: the official address has no
valid certificate yet, and `auris-packages` has no `marketplace.toml`. Step 2 is not done. It builds on the
[private registry](private-registry.md), whose `auris add`, `auris publish` and checks are built.

## Recommendation

Yes, Auris can have this. A **marketplace** is a Git repository of plain files that is also a Cargo
registry. There is no server program. `auris-packages` is the first one, and anybody can make another.

```bash
auris marketplace add owner/repo
auris marketplace list
auris marketplace remove owner/repo
```

## The three models

| | Homebrew | apt repository | Claude Code plugin marketplace | Auris marketplace |
|---|---|---|---|---|
| What it is | A Git repository of formulae | Files on a web server | A Git repository with a list of plugins | A Git repository that is a Cargo registry |
| Adding one | `brew tap owner/repo` | A source line and a signing key | `/plugin marketplace add owner/repo` | `auris marketplace add owner/repo` |
| Same name twice | Write the full name | Priorities decide | `plugin@marketplace` | Each has its own prefix |
| Trust | You trust the repository | A signed index | You trust the repository | You trust the repository. `Cargo.lock` keeps checksums |

## What a person types

Use a package. `auris-` packages need no `add`, because Auris knows that marketplace.

```bash
auris marketplace add acme/auris-packages   # once on a computer
auris add acme-pressure                     # in the project
```

Publish to your own. Make a repository on the Git host with the files below, and then:

```bash
auris marketplace add me/auris-packages
auris publish                               # in the package, with publish = ["me"]
git -C ~/.auris/marketplaces/me/auris-packages push
```

`me` is the prefix without its `-`. As today, `auris publish` never pushes.

## What a marketplace repository holds

```
marketplace.toml            prefix = "acme-"  and  address = "sparse+https://.../index/"
index/config.json           where the package files are
index/ac/me/acme-pressure   one line for each version, with its checksum
acme-pressure-1.0.0.crate
.gitattributes              * -text
README.md
```

`marketplace.toml` takes the place of the file `prefix`. `private = true` marks a private one.

`owner/repo` is exactly two parts of letters, digits, `.`, `_` and `-`. No part is `.` or `..`, and none
starts with `-`. Capital letters do not make another marketplace.

`add` clones into `~/.auris/marketplaces/<owner>/<repo>` with the person's own `git`. `auris add` and
`auris publish` pull that clone first, with `--ff-only`. Offline they say that the names may be old.
If the pull fails for another reason, such as a rewritten history or a deleted repository, they stop and
show what `git` says. `add` keeps the prefix, the address and `private`. If a pull brings other values,
they stop too. The way out is `remove` and `add`, which shows the values again. A freed owner or
repository name on a Git host may be taken by somebody else (general knowledge, not tried).

`remove` deletes the settings, and the clone only of a marketplace in the list of added ones. Projects and `Cargo.lock` stay as they are.
`~/auris-packages` and `AURIS_CHECKOUT` go away.

## Can Cargo read it straight from a Git host?

**Yes, for a public one.** Cargo's sparse index is only files over HTTPS, and a Git host serves the
files of a public repository as they are. No server and no clone is needed to build.

Tried on 31 December 2026 on one Mac, with Cargo 1.100.1, its own `HOME` and `CARGO_HOME`, small
packages without other dependencies, and a Python web server on localhost that served folders laid out
like the repository:

| Tried | Result |
|---|---|
| `registry-index = "sparse+http://.../index/"` in `Cargo.toml`, no Cargo settings at all | Fetched and built |
| A package from marketplace B that depends on one from marketplace A | Built. Cargo fetched from A without asking |
| `--offline` after one build, and on an empty `CARGO_HOME` | Built, and failed |
| An address that does not exist, replaced in the settings by the localhost one | Built. `Cargo.lock` has the address that does not exist |
| The same, replaced by a folder on disk, `--offline` | Built |
| An address that answers only with redirects (302), also for the package file | Built. `Cargo.lock` has the address that redirects |
| `registry = "acme"` with no settings | Failed: `registry index was not found in any configuration` |
| An address that does not answer, with a `[patch]` that puts a folder in place of the package | **Failed.** Cargo still asks the address |
| One crate name from two registries in one program | Built |
| Settings that replace the official address, not yet one that exists, with a folder that has a false `auris-bh1750` | **Built the false one.** `Cargo.lock` shows the official address |
| A table `[source.crates-io]` with `replace-with` a folder that has a false `itoa` | **Built the false one.** `Cargo.lock` shows crates.io |
| Two tables for one address, or one with the address of crates.io | **Every `cargo build` tried failed,** also with no dependencies |

With `knoxpo/auris-packages` itself, `curl` read `index/config.json` and `prefix` from
`raw.githubusercontent.com`, and Cargo read its `config.json` and got 404 for `auris-device`, which is
right because nothing is published. The host answers with `cache-control: max-age=300`, so a new
version may show up to 5 minutes late. Three of six Cargo runs against it waited a minute or
more with `transfer too slow`. The cause was not found.

Not tried: downloading a package from a real Git host, redirects over HTTPS, any other Git host, rate
limits, a renamed repository, Windows, Linux and an editor. `pkg.auris.knoxpo.com` does not
resolve.

## The address, which is permanent

Each marketplace names one address in `marketplace.toml`. It is written into `Cargo.toml` and
`Cargo.lock` of every project, and into every published package that depends on another one. A version
is never replaced, so **an address in a published package stays there for good.**

| Marketplace | Address | Price |
|---|---|---|
| `auris-`, the official one | `sparse+https://pkg.auris.knoxpo.com/index/`, as decided | The domain has to be kept, and has to answer |
| Others, the simple way | The raw address of the repository on the Git host | The host, owner, name and branch can never change |
| Others, with a domain | Their own domain | As for the official one |

**Before the first real publish of `auris-device` and `auris-bh1750`**, `pkg.auris.knoxpo.com`
should answer, by redirects to the raw files or by serving a copy. The repository needs no change for
redirects, because `config.json` already names that domain. Without it, every computer needs the
settings and the clone of today, also just to build. Publishing under the raw GitHub address instead
needs no domain, but ties every package to GitHub for good. Also settle the word in
`publish = [...]` before: `auris-private` is wrong for a public marketplace.

`auris add` writes `registry-index = "<address>"` and not `registry = "<name>"`, so a project builds on
a new computer with plain `cargo`, with nothing added. The two light sensor packages already use it.

## What `add` refuses

The trials above show that these are not warnings. `add` checks them, and again after each pull.

- **An address** that is not `https`, or is the official one, crates.io in any form, or that of another
  added marketplace. `knoxpo/auris-packages` alone has the official one. An address that GitHub shows to be of
  somebody else (`raw.githubusercontent.com` outside the repository, or `github.com` and `github.io` of
  another owner) is refused. Any other address outside the added
  repository is shown, and `add` asks whether it is a domain of that owner. Auris cannot check the answer.
- **A prefix** that is the same as, starts with, or is the start of another added one. Also `auris-`,
  `crates-io-`, and one that starts the name of a crate that Auris itself brings, such as `embedded-`,
  `esp-` or `critical-`. There is no central list, so a computer takes only one of two equal prefixes.
  A prefix such as `serde-` passes, so the question shows the prefix and the address.

## Names

- Each marketplace has one prefix: small letters, digits and `-`, ending in `-`. `auris-` belongs to
  `knoxpo/auris-packages`, which is built into Auris and stays. `remove` only takes away its clone and settings.
- **A marketplace owns only the names with its prefix.** Other names in its index are ignored. This is
  narrower than today, where the registry also owns every name in its index.
- `auris add <name>` looks in the marketplace whose prefix fits, and else on crates.io. Today it looks in
  the registry unless told otherwise.
- **Dependency confusion.** `auris add`, `publish` and `build` refuse a package whose name has the
  prefix of an added marketplace and comes from anywhere else, crates.io included. The crates that Auris
  itself brings from crates.io are left out of this rule. Plain `cargo` and editors do not check it.
- One program with the same crate name from two places is refused, because a board file names a driver
  by its crate name alone. Cargo itself would allow it.
- **A dependency on another marketplace** is allowed. The index line names its address. `auris publish`
  wants that marketplace added. Every driver of somebody else that depends on `auris-device` does this. `auris add`
  shows each address that is new for the project, and asks. `auris build` only warns about one that was
  not added, so a cloned project still builds.

## Trust and warnings

A build script or a macro of a package **runs on your computer** with your rights. `marketplace add`
runs nothing, and says before it asks:

```text
acme/auris-packages has the names acme-... at sparse+https://.../index/
Its packages can run code on this computer when they are built.
Nobody at Auris checks them. Its owner can change what it offers at any time.
```

`auris add` keeps showing which packages run code, with "no" as the first answer, and
`build_scripts = "refuse"` stays. A changed version is refused by the checksum in `Cargo.lock`, but a new
project accepts it. Whoever holds the address decides what comes from it.

## Private marketplaces and offline

A Git host does not give Cargo the raw files of a private repository: it answers 404, and Cargo then
sends no token. So a private marketplace is read from the clone, which `git` can fetch with the
person's own login. `marketplace add` shows these lines and, after "yes", writes them into
`~/.cargo/config.toml`:

```toml
[source.auris-mp-1f3a9c]
registry = "sparse+https://.../index/"
replace-with = "auris-mp-1f3a9c-clone"

[source.auris-mp-1f3a9c-clone]
local-registry = "/home/<you>/.auris/marketplaces/acme/auris-packages"
```

The table names come from Auris, with a hash of the address, never from the prefix. `add` never
overwrites a table, and refuses if one already has this address, for example a mirror. Then it runs one
Cargo command, and takes its two tables out again if that fails.

A public marketplace needs no such lines. Offline, a build works with the packages that this computer
has fetched before (`cargo build --offline`). The same lines make a whole marketplace work offline.

## Steps

| Step | Work | Done when |
|---|---|---|
| 1 | The address of the official marketplace answers. `marketplace.toml` in `auris-packages`. The new word in `publish` of `auris-device` and the two drivers | An empty `CARGO_HOME` without settings reads the real address |
| 2 | Publish `auris-device` and `auris-bh1750`, by the owner | A second computer adds the driver and builds, with plain `cargo` |
| 3 | `auris marketplace add`, `list`, `remove` | Tests with local repositories cover each refusal and both broken settings, and `remove` leaves the Cargo settings as before `add` |
| 4 | `auris add` with every added marketplace, writing `registry-index`. For `cargo add`, Auris gives Cargo the name in a variable and then changes the line. Not tried | A project from it builds with an empty `CARGO_HOME` and no settings |
| 5 | The name checks in `add`, `publish`, `build` for every prefix | `scripts/registry_test.sh` has two marketplaces, a dependency between them, and a clash that is refused |
| 6 | Private ones | A project builds from a private clone with `--offline` |

The code is mostly in `tools/cli/src`: a new `marketplace.rs`. `publish.rs` loses its one fixed name and
checkout, `add.rs` and `sources.rs` take a list of owners, and `device_crate.rs` keeps the official
address.

## Left out

Signed indexes as in apt, mirrors, a central list or search, `marketplace update` (Auris pulls by
itself), a command that makes a new marketplace repository, and Git hosts other than GitHub in the short
form `owner/repo`.

## Decisions

The owner agreed with all eight recommendations on 31 December 2026.

| | Question | Decided |
|---|---|---|
| 1 | Make `pkg.auris.knoxpo.com` answer before the first publish? | Yes, with redirects to the raw files |
| 2 | What does `publish = [...]` say for the official one? | `auris` |
| 3 | What may others use as an address? | The raw address by default, their own domain if they declare one |
| 4 | `registry-index` in projects, or a name in `.cargo/config.toml` of each project? | `registry-index`. It is one place, and Cargo writes it into packages itself. It is not the usual way to write a dependency, so a test should watch each new Cargo |
| 5 | Must a marketplace have a prefix of its own? Which are refused? | Yes. Refused: `auris-`, `crates-io-` and the starts of what Auris brings |
| 6 | May a package depend on another marketplace? | Yes, shown and asked in `auris add` |
| 7 | May Auris write into `~/.cargo/config.toml` for a private one? | Yes, only those two tables, after "yes" |
| 8 | May a marketplace have names outside its prefix? | No |
