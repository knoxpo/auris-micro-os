# Proposal: private registry

Since 31 December 2026, [marketplaces](marketplace.md) take the place of the one private registry: the
name `auris-private`, `--checkout`, `AURIS_CHECKOUT` and the file `prefix` below are gone.

Status: proposed on 28 December 2026. The owner decided the place, the address and the prefix on
29 December 2026, see [Decisions](#decisions). Steps 2 to 5 are built: `auris publish`, `auris add`, the
checks in `auris build`, and a test of the whole way. They were tested on one Mac with registries that
the tests make themselves. No package is in the real registry yet.
[What was tried](#what-was-tried) before that was done by hand and with throwaway scripts.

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
  packages from a web server was then built from a checkout, with the same `Cargo.lock` and the same
  image for the ESP32.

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
  says `registry does not support API commands`, or with only a checkout, that it cannot reach the
  address. `cargo package`, `add`, `info` and `update` work.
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

The path has to be written out, because Cargo does not know `~`.

The owner's address is `pkg.auris.knoxpo.com`, in place of `packages.example.com` here. `auris`
has no address in its code. It takes the one in these settings.

The address goes into every `Cargo.lock`, so it is fixed from now on, although nothing has to answer
there yet. It must be a domain that the owner keeps: on a computer without the last two tables, Cargo
asks that address, and whoever has the domain then could answer with packages of their own.

### Before and after

Adding a package:

```bash
# Before: find the address and the tag, and look for a build script by hand
cargo add acme-pressure --git ssh://git@example.com/acme/pressure --tag v1.0.0

# After
git -C ~/auris-packages pull --ff-only
auris add acme-pressure
```

```text
acme-pressure 1.0.0, from auris-private
  driver, needs an I2C bus, fits esp32 and micro
  Also new: embedded-hal 1.0.0, from crates.io
  Runs code on this computer when it is built: nothing
Add it?
  Yes  change Cargo.toml and Cargo.lock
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
git -C ~/auris-packages pull --ff-only
cargo update acme-pressure
```

`auris publish` changes only the checkout and makes a commit there. The push stays with the person,
because it cannot be taken back.

`--ff-only` matters: if somebody rewrote the history of the repository, the pull stops. Without it, a
computer with `pull.rebase` set takes the new history and says that all is well.

## What Auris has to do

### `auris add`

1. Makes a throwaway project with a copy of `Cargo.toml` and `Cargo.lock`, and runs
   `cargo add` there. The copy leaves out the code of the project and its settings for the compiler,
   and has all paths in full. Cargo itself runs in the folder of the project, so the project's own
   settings for Cargo count for the copy too. If they give the registry another address than the
   person's own settings do, or if only they give it one, `auris add` stops before anything is asked
   for there. `--registry` is
   always written out, `auris-private` unless something else is asked for. `--registry crates-io`,
   `--git` and `--path` go on to Cargo, a path as a full one.
2. Reads `cargo metadata` there. This downloads the new packages, but runs nothing of them. Cargo asks
   a compiler about the computer even for that. It is always the ESP32 compiler of the project, without a wrapper and
   without flags, because the settings of the project could name any program.
3. Shows every new package with the place that it comes from, and the ones that run code on this
   computer. That is a build script, which Cargo calls `custom-build`, and also a macro package,
   `proc-macro`. Packages that come along with the named one count too, and packages for build
   scripts only. What is new in `Cargo.lock`, but only for other systems, has a line of its own. The
   text of packages is shown without characters that move the cursor or hide something.
4. Runs the [checks of the metadata](../docs/packages.md#checks) that `auris build` has already. If the
   project [refuses build scripts](#auris-build), it stops here for a package that has one, also with
   `--allow-build-scripts`.
5. Asks. If a package runs code, the first answer is no. Without a terminal, such a package needs
   `--allow-build-scripts`, and any other is added. With this option it never asks.
6. Only after "yes" it runs `cargo add` in the project. If `Cargo.lock` then has a package, a version
   or a checksum that the throwaway project does not have, it puts `Cargo.toml` and `Cargo.lock` back
   and stops. It also stops if one of the two files changed while the question was open.

The throwaway project is in `~/.auris/work`, and not among the temporary files. Cargo also takes settings
from every folder above, and on some systems everybody can write to the one for temporary files.
`auris publish` works there too.

It does not pull the checkout, and changes nothing there. Cargo's own settings say where a package of
the registry comes from. If the checkout does not have it, the names were compared with the wrong
list, and `auris add` stops. In the folder of another package inside the project it stops too, because
`cargo add` there would mean that package. A project that is only one part of a larger
Cargo workspace is refused, because its `Cargo.toml` is not complete.

The throwaway project is needed because an editor with Rust support usually builds as soon as
`Cargo.toml` changes. The build script would then run while the question is still open.

In the project, Cargo has to be the one of the ESP32 compiler, which `rust-toolchain.toml` picks. Rust
1.100.1 itself refuses the `Cargo.toml` of an Auris project, because `trim-paths` is not stable there.

**What this cannot do:** `cargo build`, `cargo check` and editors run build scripts without asking
Auris. The question in `auris add` protects a person who adds a package. It does not protect one who
opens somebody else's project. If a registry changes while the question is open, an editor can also
see the new package in the short moment before the files are put back. And Ctrl-C while Cargo changes
the project can leave the two files half done. A project whose own settings keep the address, but
replace the source behind it, is not noticed either.

`auris add` in somebody else's project uses its settings for Cargo. They cannot name the compiler any
more, but others can still start a program or load a library: one for passwords, a program for Git, or
a variable in `[env]`. So `.cargo/config.toml` of such a project has to be read first.

### `auris build`

It has two checks more than for a project without a registry. Both come after Cargo has read the project
and before it compiles anything or runs a build script. `auris flash` and all other commands that build
have them too, but not `auris flash --no-build`.

**Names.** It refuses a package from crates.io, or from another registry, whose name belongs to the
owner by the [rules below](#names). It looks at the whole `Cargo.lock`, so also at packages for tests,
for build scripts and for other systems. A name of Auris itself from a registry is refused too, on a
computer without a checkout only among the packages for the chip and for tests.

- The checkout is `~/auris-packages`. If it is somewhere else, the variable `AURIS_CHECKOUT` names its
  folder, also for `auris add` and `auris publish`. If the variable names a folder without a checkout,
  the build stops.
- Without a checkout, no name can be compared. If the project uses another registry than crates.io,
  `auris build` says so. Otherwise it says nothing.
- If a package with a name of the owner comes from another registry than crates.io, its address has to be
  the one in the person's own settings. Only then Cargo is asked once more, which takes a moment.
- If the settings for Cargo name another `Cargo.lock` than the one of the project, the names would come
  from the wrong file. So on a computer with a checkout, the build gets the path of the file that was
  compared, and `--locked`. If a package is missing there, Cargo stops before it compiles anything.
- A package from Git with a name of the owner or of Auris is refused too, unless the project names its
  address itself: in its own `Cargo.toml`, also under `[patch]`, or in that of a package in a folder.
  Another package from Git can bring any address. A `[patch]` in `.cargo/config.toml` does not count.

**Code for this computer.** The setting that PRD 9.2 wants is one line in `auris.toml`, above `[app]`:

```toml
schema = 1
build_scripts = "refuse"
```

Then every package with a build script or macros is refused if this build would compile it. Cargo itself
lists what that is, with the same settings and compiler flags as the build. So a package only for tests,
for programs on this computer or for another tool in the workspace does not stop the build. `auris add` is
stricter: it adds no package with a build script or macros at all, also if only such a use needs it. Two
are allowed: the project itself, and what Auris brings. That is what the packages of
Auris need, from crates.io or from the repository of Auris. If a `[patch]` puts something else in the
place of one of these, it is refused. The example packages of Auris, such as `auris-sht3x`, count as any
other package. `"refuse"` is the only word that the setting knows.

A project without this line, and without packages with a name of the owner from another registry, starts
Cargo as often as before.

**What this cannot do:** protect from `cargo build`, `cargo check`, `cargo test` and editors, which do not
ask Auris. They also build packages that `auris build` does not compile and so does not refuse, such as
those for tests. The settings for Cargo in somebody else's project can still start a program when `auris build`
only reads the project, before any check. And if they keep the address, but replace the source behind it,
only the checksums in `Cargo.lock` tell. The setting is also no help against bad code in the program
for the chip.

### `auris publish`

It pulls the checkout first. Then it refuses, before it writes anything:

- Metadata that `auris build` would refuse, or none at all.
- A version that is already there. Nothing is ever replaced.
- `publish` in `Cargo.toml` that is anything but `["auris-private"]`. With that line, Cargo itself
  refuses to send the package to crates.io.
- A Git dependency, and one by path without a version and `registry = "auris-private"`. Cargo refuses
  them only if the version is missing. With a version, it drops the address or the path without a word
  and takes the package of that name from crates.io. One for tests only may stay: without a version,
  Cargo leaves it out.
- A dependency from crates.io whose name belongs to the owner, by the rules below.
- A `.cargo` folder in the package. Cargo packs it, and a token can be in it.
- A link in the package, a file in a linked folder, and a `readme` or `license-file` outside the
  package. Cargo packs the content that they lead to, which can be a token too. A licence that several
  packages of a workspace share has to be copied into each.
- A file name with characters that a screen does not show. The list of packed files is the last look
  before the push.
- A name that breaks the rules below, or that belongs to Auris itself.
- Changes that are not committed, as `cargo package` does. Also a package that is in no Git repository.
  The `Cargo.toml` and `Cargo.lock` of the workspace count too, which Cargo itself does not look at.
- A `Cargo.lock` that is not in Git or does not fit `Cargo.toml`. So a new version needs both files.
- A dependency from the registry that is not there yet.
- A link in the index of the checkout. Somebody who can push could lead the new line to another file.
- A checkout with changes that are not committed. They could end up in the commit.
- C code or a finished library without `c_code = true`. This shows only after Cargo has built the
  package, but still before anything is written.

Then it runs `cargo package`, which also builds the package from its packed form, copies the package,
adds the line to the index, makes the commit and shows the list of packed files. One trap is in that line: `cargo
metadata` writes `null` for crates.io, but in an index `null` means "this registry". It has to be
translated.

If something fails, or at Ctrl-C, the package and its line are taken back. What the pull brought stays.
Only a killed program or a power cut in the moment of writing can leave half a package. The next run
refuses to go on, and names a command that puts it aside with `git stash`. A checkout
without a remote works too: nothing is pulled then, and `auris publish` says so.

It looks only at the dependencies that the package names itself. Those that a package from crates.io
brings along are left to the [check in `auris build`](#auris-build).

If somebody else published in the meantime, Git refuses the push. Two new versions of one package
collide in its index file. In that case the commit is thrown away and `auris publish` runs again. The
next run says so, lists the commits that were never pushed, and gives the command. If somebody rewrote
the history instead, it says that, and gives no command.

### Names

A package called `acme-pressure` here can also exist on crates.io, made by somebody else. If a
`Cargo.toml` forgets `registry = "auris-private"`, Cargo takes that one without a word. This was seen
in the trial. So:

- Every package has a prefix of the owner. It is `auris-`, and it is read from a file, so that somebody
  else can have another one. Only small letters, digits and `-`, and `-` and `_` count as the same.
- `auris publish` refuses the name of every package in the repository of Auris itself, also with
  `auris-` added or left out. So `auris-kernel` and `auris-example-esp32-hello` are both refused. The
  names are one list in `tools/cli/src/publish.rs`. A test compares it with the repository, so a new
  package there cannot be forgotten.
- `auris add` always writes the registry down, and shows where each package comes from. It also refuses
  a package from any registry that has the name of one of Auris itself, whatever the prefix is.
- A package from Git can bring one of these names from an address that nobody here has chosen.
  `auris add` refuses that too, for names of Auris and of the owner, and `auris build` has a
  [rule of its own](#auris-build). For `auris add`, it is right if the package that was
  asked for is from the same address, or if the project has such a package from there already.
- `auris add`, `auris publish` and `auris build` refuse a package from crates.io if its name is also in
  the checkout, or starts with the prefix. So a name with a typing mistake is refused too. The prefix
  stands in the file `prefix` in the checkout. `auris add` also works for crates.io, Git and folders
  on a computer without a checkout. It then says that it could not compare the names.
- The packages of Auris itself come from Git or a folder today, not from crates.io. So a project from
  `auris new` breaks no rule, although its packages start with `auris-` too. The third rule looks only
  at packages from crates.io.

A prefix cannot be reserved on crates.io. It only makes an accident unlikely, so the third rule is the
one that protects. It does not cover `cargo build` or an editor: those take the wrong package and run
its build script. A `Cargo.lock` that is in Git, and `--locked`, stop them if the project was right
before.

**What the prefix `auris-` costs.** The name alone no longer says whether a package is part of Auris
or belongs to the owner. A person has to look at where it comes from. If Auris later wants a name that
is in the registry already, it has to take another one: the list only knows today's packages. And
anybody can put a package that starts with `auris-` on crates.io, where it looks like one of Auris.

**On the day Auris itself is on crates.io**, the third rule would refuse it. These have to change first:

- `auris add`, `auris publish` and `auris build` have to accept a name from crates.io that starts with
  the prefix, if it is in the list of Auris's own names. Each of these names has to belong to Auris on
  crates.io by then, also those that are not published there. Otherwise the list lets in a stranger.
- `auris publish` refuses every dependency on Auris itself today, and `auris add` refuses such a package
  from every registry. That can then go for crates.io.
- A new package of Auris must not have a name that is in the registry already.

### Packages that need Auris itself

A project gets Auris from Git with a tag, and Cargo does not pack a package that has such a
dependency. With a version beside it, Cargo drops the Git address and looks for a package `auris` on
crates.io. So the registry takes drivers and libraries that use only `embedded-hal` and the like,
which is what the [driver rules](../docs/packages.md) ask for anyway. A service or a board that needs
the `auris` package stays a Git package until Auris itself is in a registry.

A package that uses another one of the registry has to name its version and registry, and the other one
has to be published first.

A project that uses a private package can hardly be public. Nobody else can build it, and its
`Cargo.lock` shows the names and the address. The names can also be read in the finished image.

## When something goes wrong

| What | Then |
|---|---|
| The registry is away | With a checkout, nothing: it is on the computer. With a web server, a build with `--locked` still works if the packages were used before on this computer. `add`, `update` and a new computer fail after about 11 seconds and four tries |
| The registry is gone for good | Every checkout is a full copy with the history |
| A package file was changed | Cargo refuses it: `failed to verify the checksum`. A computer that has unpacked the right one before keeps using that |
| The file and the index were both changed | A project with a `Cargo.lock` refuses it: `checksum changed between lock files`. A new project **accepts** it. The bad copy then stays unpacked on that computer. When the registry is right again, **every** project there still builds with it, also one with the right `Cargo.lock`, until somebody deletes `~/.cargo/registry` |
| A version is bad | Set `"yanked":true` in its line. Projects that have it in `Cargo.lock` still build, and `cargo update` takes them to an older one that still fits. Nobody else gets it, unless they ask with `cargo update --precise`. The file stays |
| Somebody loses access | They get nothing new. What they have cloned stays with them |

So the push is the place to protect. Force pushes are off, and somebody has to look at every publish. A
`.crate` cannot be read in a pull request, but it can be compared: it holds the Git commit that it was
made from, and `cargo package` in another clone at that commit gave the same file, byte for byte. For
that, the package needs its `Cargo.lock` in Git, so `auris publish` refuses one without it.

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
- **Cargo finds a token in the file or in the environment by the name of the registry, not by its
  address.** A project from somebody else can have a `.cargo/config.toml` that gives `auris-private`
  another address, and Cargo sends the token there. It is enough to open the project in an editor. So
  a token may only read, and has to be easy to replace. Whether the password stores are safe from this
  was not tried. Step 6 has to show it.
- Cargo also takes a token from a `.cargo/config.toml` in a project. It must never be there, because it
  would end up in Git.
- `cargo login` needs `"api"` with any address in `index/config.json`. Without it, it works only until
  Cargo has read the index once.
- The third rule for names needs the prefix without a checkout. It then has to stand in `auris.toml`.
- A token with a name for each person, so that one can be taken away.
- Publishing stays a push to Git. The web server only gets a copy, and never accepts a package.

## Steps

| Step | Work | Done when |
|---|---|---|
| 1 | The private repository, with `index/config.json`, a `.gitattributes` with `* -text`, no force pushes, and the page for the setup. *All there. The repository is public since 29 December 2026* | A second computer clones it, and Cargo finds a package in it |
| 2, built | `auris publish` | One driver is published. Each refusal above has a test, and a second publish of the same version changes no file. The tests do this with small packages of their own. The code of `drivers/vl53l0x` under another name was published once by hand to a local registry, and `auris build` made an image for the ESP32 with it. No driver is in the real registry yet |
| 3, built | `auris add` | It adds that driver to a new project from `auris new`, and `auris build` makes an image. A package with a build script is shown before the script runs, and nothing in the project changes before "yes". `tools/cli/tests/add.rs` has the questions and refusals. `scripts/registry_test.sh` does the way to the image with the code of `drivers/vl53l0x` under another name. Step 5 also runs the image |
| 4, built | The checks in `auris build`: names, and `build_scripts = "refuse"` | A test has a package with the same name from crates.io, one with only the prefix, and one with a build script. All are refused before anything is compiled. `tools/cli/tests/sources.rs` has them, with a stand-in for crates.io. `scripts/registry_test.sh` has a real project that refuses build scripts and still builds with those of Auris |
| 5, built | A test of the whole way in `scripts/registry_test.sh`, with a registry that it makes itself and no network | It publishes, adds, builds, yanks, and sees a changed package refused. It also runs the image in the emulator, where the driver measures with a simulated sensor. Without the emulator, it says that it skipped this |
| 6 | Only if it is needed: the web server | A computer without the checkout builds the same project with the same `Cargo.lock`, and gets nothing without a token. A project that changes the address of the registry does not get the token |

Step 1 is not finished: the repository exists, but no second computer has used it, and no package is in
it. After that, the item in the roadmap is done. `remove`, `tree` and `update` can stay with Cargo. `search`
and a command for yanking can wait.

## Decisions

The owner decided these on 29 December 2026:

| Decision | Answer |
|---|---|
| Where is it hosted? | In a Git repository of its own, read from checkouts. It was private at first, and the owner made it public on 29 December 2026. A package that must stay private needs another one. No web server until somebody needs one |
| Which address goes into `Cargo.lock`? | `pkg.auris.knoxpo.com`, changed from `packages.auris.knoxpo.com` on 31 December 2026, before anything was published. Changing it later changes every `Cargo.lock` |
| Which prefix do packages have? | `auris-`. [What this costs](#names) |

These are still open. The code uses the recommendations as working names. The name of the registry and
the folder of the checkout are each in one place, in `tools/cli/src/publish.rs`, and the names of the
commands are in `commands.rs`. What happens with packages that run code is in `tools/cli/src/add.rs`:

| Decision | Recommendation |
|---|---|
| Who may read? | Only people who work on these packages, and one key that can only read for automatic builds |
| Who may publish? | The owner alone at first. With a second person, every publish is a pull request, and somebody else makes the package again and compares it |
| What is the registry called? | `auris-private`. It stands in every `Cargo.toml`. `auris` stays free for the public index |
| What is the command called? | `auris publish`. The plan says `auris package publish` |
| What about packages that run code on the computer? | Show and ask, and let a project refuse them with a setting, which is built. Refusing them always would also stop C drivers, which need a build script |

## What was tried

On a Mac on 28 December 2026, twice, the second time by an independent check with its own packages and
scripts. With Cargo 1.100.1, a web server of a few lines of Python on localhost, and a script of about
30 lines in place of `auris publish`. One package had the code of `drivers/vl53l0x`, 5 KB packed.
Packages from crates.io came from copies that were already on the computer.

Worked:

- `cargo package`, with the same result in a second clone, `cargo add`, and a new program for this
  computer that prints a value from the driver.
- A new project from `auris new`, with a local copy of Auris: a package was added from a checkout with
  no server running, and `auris build` made an image for the ESP32 that calls it. The image was the
  same, byte for byte, with the checkout in another folder and with the package from the web server. It
  has no path of the computer and no address of the registry in it. It ran in the emulator.
- `auris build` read the metadata of a package from the registry, and refused one for another profile
  with HW-008.
- A changed package was refused by its checksum. With the index changed too, `Cargo.lock` refused it,
  and a project without one accepted it. The bad copy then stayed on the computer, as said above.
- An update. After the new version was yanked, a locked project still built with it, and a new one got
  the older one.
- The registry away: all that the table above says about the web server.
- The token: none, a wrong one, the right one, 404 in place of 401, in a project's own settings, and
  sent to another address by a project that changes it.
- A build script and a macro package behind the added one: `cargo add` and `cargo metadata` listed them
  and did not run them. `cargo check` did. In the throwaway project, the versions of the copied
  `Cargo.lock` stayed.
- The same name in a stand-in for crates.io: taken without a warning, and its build script ran.
- Only the first time: `cargo publish` to a stand-in that accepts it. It sends the same facts about dependencies as the
  script writes.
- A Git index, a Git package whose tag was moved, two people who publish at the same time, and a
  checkout after a forced push.

Not tried: any real host, HTTPS, the password stores, Windows and Linux, an editor, and the image on an
ESP32. No name was looked up on crates.io.
