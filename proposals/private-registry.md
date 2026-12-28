# Proposal: private registry

Status: proposed on 28 December 2026. Nothing of this is built. [What was tried](#what-was-tried)
was done by hand and with throwaway scripts.

The plan (PRD 9.4) wants path and Git packages in v0.1, plus one self-hosted Cargo registry for
private use. A public index comes later.

## Recommendation

**A folder of plain files in a private Git repository.** It is a complete Cargo registry, without a
server program:

```
index/config.json                 the addresses, for a web server
index/ac/me/acme-pressure         one line of JSON for each version, with its checksum
acme-pressure-1.0.0.crate         the package, as `cargo package` makes it
acme-pressure-1.1.0.crate
```

- **Now:** each computer has a checkout, and Cargo reads the registry from there. Who can read the
  Git repository can read the packages, and who can push to it can publish.
- **Later, if somebody needs packages without Git:** any web server that can check a token serves the
  same folder. No project and no `Cargo.lock` changes. This was tried: a project that got its
  packages from a web server was then built from a checkout, with the same `Cargo.lock`.

Cargo does the versions, the lockfile, the checksums and yanking. Auris only adds `auris add` and
`auris publish`.

## The ways compared

Cargo here is the pinned 1.100.1.

| | Static files | Git index | Server program | Only Git packages |
|---|---|---|---|---|
| What it is | The folder above, from a checkout or a web server | A Git repository with the index. The packages still need a place of their own | A program with a database and Cargo's web interface | `git = "..."` with a tag in each project. Works today |
| Publish | Add two files, commit, push | The same, and put the package on the other place | `cargo publish` | Push a tag |
| Add | `cargo add x --registry name` | The same | The same | `cargo add x --git address --tag v1.0.0` |
| Update | `cargo update` | `cargo update` | `cargo update` | Change the tag by hand in every project. `cargo update` stays at the tag |
| Who can read | Git access, or a token at the web server | Git access for the index, and a token for the packages | A token | Git access |
| Who can publish | Who can push. A pull request can be required | The same | Accounts of the program | Who can push to the package |
| Cost to run | A private Git repository. Later a small web server | Both at once | A computer that is always on, with updates and backups | Nothing |
| Checksum in `Cargo.lock` | Yes | Yes | Yes | The commit instead. If a tag was moved, `cargo update` takes the new commit without a warning |
| Yank | One word in the index | The same | `cargo yank` | No |

- `cargo publish`, `cargo search` and `cargo yank` need a server program. With static files, Cargo
  says `registry does not support API commands`. `cargo package`, `add`, `info` and `update` work.
- A Git index has the work of a checkout and of a web server together, so it has no advantage here.
- Ready-made server programs exist. None was looked at, because each one is a service to look after.
- Git packages stay possible, and one kind of package [needs them](#packages-that-need-auris-itself).

## What a person does

Once on each computer, a clone and these lines in `~/.cargo/config.toml`:

```bash
git clone <private repository> ~/auris-packages
```

```toml
[registries.auris-private]
index = "sparse+https://packages.example.com/index/"

[source.auris-private]
registry = "sparse+https://packages.example.com/index/"
replace-with = "checkout"

[source.checkout]
local-registry = "/path/to/auris-packages"
```

The address goes into every `Cargo.lock`, so it has to be decided now, although nothing has to answer
there yet. It must be a domain that the owner keeps: on a computer without the last two tables, Cargo
asks that address.

### Before and after

Adding a package:

```bash
# Before: find the address and the tag, and look for a build script by hand
cargo add acme-pressure --git ssh://git@example.com/acme/pressure --tag v1.0.0

# After
git -C ~/auris-packages pull
auris add acme-pressure
```

```text
acme-pressure 1.0.0, from auris-private
  driver, needs an I2C bus, fits esp32 and micro
  Also new: embedded-hal 1.0.0, from crates.io
  Runs code on this computer when it is built: nothing
Add it? yes
```

Publishing:

```bash
# Before
git tag v1.1.0 && git push --tags
# ... and then a new tag in each project that uses it

# After, in the folder of the package
auris publish
git -C ~/auris-packages push
```

Updating, before `tag = "v1.1.0"` in each `Cargo.toml`, after:

```bash
git -C ~/auris-packages pull
cargo update acme-pressure
```

`auris publish` changes only the checkout and makes a commit there. The push stays with the person,
because it cannot be taken back.

## What Auris has to do

### `auris add`

1. Runs `cargo add` with `--registry` always written out, `auris-private` unless something else is
   asked for. `--registry crates-io`, `--git` and `--path` go on to Cargo.
2. Reads `cargo metadata`. This downloads the new packages, but runs nothing of them.
3. Shows every new package that runs code on this computer. That is a build script, which Cargo
   calls `custom-build`, and also a macro package, `proc-macro`. Packages that come along with the
   named one count too, and packages for build scripts only.
4. Runs the [checks of the metadata](../docs/packages.md#checks) that `auris build` has already.
5. Asks. After "no" or a failed check, `Cargo.toml` and `Cargo.lock` are as before. Without a
   terminal, a package that runs code needs `--allow-build-scripts`.

It has to use the project's own compiler, `esp`. Rust 1.100.1 itself refuses the `Cargo.toml` of an
Auris project, because `trim-paths` is not stable there.

The setting that PRD 9.2 wants is one line in `auris.toml`, `build_scripts = "refuse"`. `auris build`
checks it before Cargo compiles, for all packages but the project itself and those that Auris brings.

### `auris publish`

The plan calls it `auris package publish`. It refuses, before it writes anything:

- Metadata that `auris build` would refuse, or none at all.
- A version that is already there. Nothing is ever replaced.
- `publish` in `Cargo.toml` that is anything but `["auris-private"]`. With that line, Cargo itself
  refuses to send the package to crates.io.
- A dependency by path or Git without a version. Cargo refuses this as well.
- A name that breaks the rules below.
- Changes that are not committed, as `cargo package` does.

Then it runs `cargo package`, which also builds the package from its packed form, copies the file and
adds the line to the index. One trap is in that line: `cargo metadata` writes `null` for crates.io,
but in an index `null` means "this registry". It has to be translated.

### Names

A package called `acme-pressure` here can also exist on crates.io, made by somebody else. If a
`Cargo.toml` forgets `registry = "auris-private"`, Cargo takes that one without a word. This was seen
in the trial. So:

- Every package has a prefix of the owner. `auris-` is refused, because it means Auris itself. Only
  small letters, digits and `-`, and `-` and `_` count as the same.
- `auris add` always writes the registry down, and shows where each package comes from.
- `auris add`, `auris publish` and `auris build` refuse a package from crates.io if its name is also in
  the checkout.

A prefix cannot be reserved on crates.io. It only makes an accident unlikely, so the third rule is the
one that protects.

### Packages that need Auris itself

A project gets Auris from Git with a tag, and Cargo does not pack a package that has such a
dependency. With a version beside it, Cargo would drop the Git address and look for a package `auris`
on crates.io. So the registry takes drivers and libraries that use only `embedded-hal` and the like,
which is what the [driver rules](../docs/packages.md) ask for anyway. A service or a board that needs
the `auris` package stays a Git package until Auris itself is in a registry.

A package that uses another one of the registry has to name its version and registry, and the other one
has to be published first.

## When something goes wrong

| What | Then |
|---|---|
| The registry is away | With a checkout, nothing: it is on the computer. With a web server, a build with `--locked` still works if the packages were used before on this computer. `add`, `update` and a new computer fail after about 11 seconds and four tries |
| The registry is gone for good | Every checkout is a full copy with the history |
| A package file was changed | Cargo refuses it: `failed to verify the checksum` |
| The file and the index were both changed | A project with a `Cargo.lock` refuses it: `checksum changed between lock files`. A new project **accepts** it. Only the review of a push protects there, so force pushes have to be off |
| A version is bad | Set `"yanked":true` in its line. Projects that have it in `Cargo.lock` still build, and nobody else gets it, unless they ask for exactly that version. The file stays |
| Somebody loses access | They get nothing new. What they have cloned stays with them |

`cargo vendor` can also put all packages into a project. For an Auris project that is not enough by
itself: the packages of Rust's own library are missing, and the build stops.

## A web server later

The same folder, over HTTPS, and `"auth-required": true` in `index/config.json`. It was tried with a
small stand-in, which showed what the real one needs:

- It has to answer 401 without a token. With 404, as some hosts of private files do, Cargo never
  sends the token and says that the package does not exist.
- Cargo sends the token as it is in the header `Authorization`, for the index and for each package.
- Each computer has to name a place for the token, even if it is in `CARGO_REGISTRIES_<NAME>_TOKEN`.
  Without it, Cargo stops. `credential-provider = "cargo:token"` is a plain file that only its owner
  can read. Cargo also has ones for the password stores of macOS, Windows and Linux.
- A token with a name for each person, so that one can be taken away.
- Publishing stays a push to Git. The web server only gets a copy, and never accepts a package.

## Steps

| Step | Work | Done when |
|---|---|---|
| 1 | The private repository, with `index/config.json`, a `.gitattributes` with `* -text`, no force pushes, and the page for the setup | A second computer clones it, and Cargo finds a package in it |
| 2 | `auris publish` | One driver is published. Each refusal above has a test, and a second publish of the same version changes no file |
| 3 | `auris add` | It adds that driver to a new project from `auris new`, and `auris build` makes an image. A package with a build script is shown before the script runs, and after "no" both files are as before |
| 4 | The checks in `auris build`: names, and `build_scripts = "refuse"` | A test has a package with the same name from crates.io, and one with a build script. Both are refused before anything is compiled |
| 5 | A test of the whole way in `scripts/project_test.sh`, with a registry that it makes itself and no network | It publishes, adds, builds, yanks, and sees a changed package refused |
| 6 | Only if it is needed: the web server | A computer without the checkout builds the same project with the same `Cargo.lock`, and gets nothing without a token |

After step 5, the item in the roadmap is done. `remove`, `tree` and `update` can stay with Cargo. `search`
and a command for yanking can wait.

## Decisions for the owner

| Decision | Recommendation |
|---|---|
| Where is it hosted? | A new private Git repository at the host that this project uses already, read from checkouts. No web server until somebody needs one |
| Which address goes into `Cargo.lock`? | `packages.` on a domain that the owner has and keeps. Changing it later changes every `Cargo.lock` |
| Who may read? | Only people who work on these packages, and one key that can only read for automatic builds |
| Who may publish? | The owner alone at first. With a second person, every publish is a pull request that somebody else looks at |
| What is the registry called? | `auris-private`. It stands in every `Cargo.toml`. `auris` stays free for the public index |
| Which prefix do packages have? | A short word of the owner's company, not `auris-` and not the name of a product. The names are not in this public repository |
| What about packages that run code on the computer? | Show and ask, and let a project refuse them with a setting. Refusing them always would also stop C drivers, which need a build script |

## What was tried

On a Mac on 28 December 2026, with Cargo 1.100.1, a web server of a few lines of Python on localhost,
and a script of 30 lines in place of `auris publish`. The package was a copy of
`drivers/vl53l0x` called `trial-vl53l0x`, 5 KB packed. Packages from crates.io came from copies that
were already on the computer.

Worked:

- `cargo package`, `cargo add`, and a new program for this computer that prints a value from the
  driver.
- A new project from `auris new`, with a local copy of Auris: the package was added from a checkout
  with no server running, and `auris build` made an image for the ESP32. The program names a constant
  of the driver, so the linker kept no code of it. The image has no path of the computer and no
  address of the registry in it. It was not started.
- `auris build` read the metadata of a package from the registry, and refused one for another profile
  with HW-008.
- A changed package was refused by its checksum, from the web server and from the checkout. With
  the index changed too, `Cargo.lock` refused it, and a project without one accepted it.
- An update to 0.1.1. After it was yanked, a locked project still built with it, and a new one got 0.1.0.
- The registry away: all that the table above says about the web server.
- The token: none, a wrong one, the right one, and 404 in place of 401.
- A build script in a package behind the added one: `cargo add` and `cargo metadata` listed it and did
  not run it. `cargo build` did.
- `cargo publish` to a stand-in that accepts it. It sends the same facts about dependencies as the
  script writes.
- A Git index, and a Git package whose tag was moved.

Not tried: any real host, HTTPS, the password stores, Windows and Linux, two people who publish at the
same time, the image on an ESP32 or in the emulator, and an ESP32 build with the web server instead of
the checkout. No name was looked up on crates.io. The package of the same name was a stand-in.
