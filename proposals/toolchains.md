# Proposal: several versions of the tools side by side

Status: proposed on 29 December 2026. The owner agreed to all eight decisions below on 30 December 2026. Steps 1 and 2 are built.
Step 2 was tried with the real files on one Mac, and not on Linux or Windows. Step 3 is not built.
[What was tried](#what-was-tried) was done by hand, on one Mac.

Today there is one ESP32 compiler on a computer, the toolchain `esp` of rustup. If its version is not the one
that Auris needs, `auris setup` replaces it. That can break other ESP32 work on the same computer.

The owner asked for this:

- Several versions of the tools and SDKs are there at once.
- Nothing central decides. Each computer can override what is used.
- One computer may have many versions, another one fixed version for everything.

The owner named ESP32, RISC-V, Arduino, Rust, Python and C as examples. **This plan does not do all of them.** It covers the
ESP32 compiler and espflash now, and RISC-V later. **C means only the GCC that comes with the ESP32 compiler. Arduino and
Python are only an idea**, and nothing is planned for them. The [table of kinds](#which-kinds-and-when) says why.

## In short

1. Auris installs each version into its own folder, in `~/.auris`. It never writes into a folder that it did not make.
2. The project names its compiler in Git, in `rust-toolchain.toml`. The Auris release names everything else.
3. A computer can override both, for one project or for all. That is stored on the computer, never in Git.
4. `build`, `doctor` and the build report always show an override. A release says which tools made it.
5. There are three new commands: `auris tools list`, `use` and `remove`. `auris setup` still installs.

## What others do

| Tool | What it does | What we take |
|---|---|---|
| rustup | One folder for each toolchain. `rustup toolchain link` gives a folder elsewhere a name. A project pins one in `rust-toolchain.toml`. `rustup override` changes it for one folder on this computer | All of it. Cargo and editors know it already |
| espup | Puts Espressif's compiler into rustup's folder. The name is `esp`, or another one with `--name`. If the name has another version, it deletes that first | The installer, for now. Never the name `esp` |
| ESP-IDF | `~/.espressif/tools/<tool>/<version>`, and a file that lists the versions of a release | A version in each path, and a list in the release |
| PlatformIO | `platform_packages` in the project file changes the version of a toolchain | The pin is in the project |
| Arduino CLI | A build profile in `sketch.yaml` names the exact version of the platform and the libraries | The same |
| asdf | A `.tool-versions` file names the versions | Nothing more |
| mise | The same idea, and `mise.local.toml` for overrides that stay out of Git. A global override file beats everything | Both kinds of override |

Auris should not need mise or asdf. Who uses one can give Auris [the path to a tool](#commands).

### What the sources say

Read in rustup 1.29.0 and espup 0.19.0. These points shape the plan:

- `rustup toolchain link <name>` replaces an existing toolchain of that name **without asking**. It even deletes
  a real folder with files in it. So Auris has to look first, and never links over a name that is not its own.
- espup always installs into `$RUSTUP_HOME/toolchains/<name>`.
- The version of the ESP32 compiler does not say which GCC comes with it. espup has its own default, 16.1.0_20260609.
  GCC links every program, so it is part of what makes an image. Today, Auris does not pin it.
- One toolchain can hold several GCC folders, as `xtensa-esp-elf/esp-16.1.0_20260609` and `esp-17.0.0_1`. Today Auris takes
  the last one by name, which is not always the pinned one.
- espup calls rustup, and rustup may install a missing toolchain when it is called.
- espup writes a file with settings for the shell, `~/export-esp.sh`. It names the folders of one compiler only.
- On Windows, espup changes `PATH`, `LIBCLANG_PATH` and `CLANG_PATH` of the user, in the registry. That can
  affect other ESP32 projects too.

## Where each version lives

```
~/.auris/toolchains/esp32-1.100.0.0-gcc-16.1.0_20260609/     the compiler, with its GCC
~/.auris/tools/espflash-4.7.0/                               as today
~/.auris/tools/espup-0.19.0/                                 as today
~/.auris/tools.toml                                          the overrides of this computer
```

In rustup, the compiler is a link with the name `auris-esp32-1.100.0.0-gcc-16.1.0_20260609`. The name holds
both versions, because both make the image. It is long, but nobody has to type it: the commands take `1.100.0.0`.

These rules protect everything else:

- Each folder holds a small file `auris-tool.toml` with name, versions, address and date. Auris changes or
  deletes only a folder in `~/.auris` that has this file. One exception: a folder of espflash or espup with
  nothing but the program in it, which is how an older `auris` left it.
- A folder gets another name before it is deleted. So a deletion that was stopped leaves nothing in the place of
  the tool.
- A folder gets its name only when it is complete. `espflash` does that today. For the compiler, espup gets a
  temporary `RUSTUP_HOME` inside `~/.auris`, and the finished folder is then moved.
- A link in rustup is made only if the name is free, or if it already leads into `~/.auris`. Otherwise `setup` stops.
  `~/.auris/rustup-names` lists the names that this `AURIS_HOME` made, so that uninstalling it takes no others.
- espup runs in its temporary folder, with `RUSTUP_AUTO_INSTALL=0`. So no `rust-toolchain.toml` nearby counts, and rustup
  installs nothing by itself. It also gets a home folder of its own there, because it keeps one link to its
  libclang for each person, `~/.espup/esp-clang`, and replaces it on each install.
- Auris keeps no file with settings for the shell. The one of espup goes into the temporary folder and is deleted with it.
  `scripts/env.sh` sets `PATH` from the chosen compiler, and loads no such file from the home folder.
- One `setup` at a time. A second one waits for a lock file. Today it would delete the download of the first.
- rustup itself is there once. Auris installs it only if there is none, and never updates it.

**A compiler that is there already.** If the toolchain `esp` has exactly the right versions of Rust and GCC, `setup`
downloads nothing. It only makes the link lead to `esp`. If somebody updates `esp` later, the version is wrong at the
next build. Then `auris` says so, and `setup` installs its own copy. `esp` stays as it is in every case.

## What a project pins

Each fact is in one place, and all of them are in Git:

| Tool | Where the project says it |
|---|---|
| ESP32 compiler and its GCC | `channel` in `rust-toolchain.toml`. `auris new` writes it |
| espflash | Nothing to write. The Auris release in `Cargo.toml` decides. `scripts/versions.env` in that release has the version |
| Another espflash for this project | `[tools]` with `espflash = "4.8.0"` in `auris.toml`. Only if it differs from the release |

So the same commit names the same tools on every computer, as gate R-01 needs. A pinned version that Auris was
not tested with is allowed, but every build warns. Today such a build is refused.

After an update of the Auris release, the project still names the old compiler. The build warns then too, and names
`auris tools use --pin`, which writes the new one into the project.

`auris build` checks the version that a tool reports, and that of GCC, before every build. A right name with a wrong
content does not pass.

**Which GCC.** With a pin, `auris` looks for the folder with the name of the pinned GCC, and then asks that GCC for its version.
Another GCC beside it does not count. Only an override that names no GCC takes the newest one.

**When a tool changes.** Cargo rebuilds when the Rust compiler changes, but it does not know the GCC. After a change of only
the GCC, it would keep the old C code and the old link. So `auris build` stores in the target folder which tools made it. If
they are others now, it says so, and builds everything for the ESP32 again.

## What wins

The first line that says something wins, for each tool by itself:

| | Who decides | Where | Counts for |
|---|---|---|---|
| 1 | Environment: `AURIS_ESP32_COMPILER`, `AURIS_ESPFLASH` | The shell | This command |
| 2 | This computer, for this project | `~/.auris/tools.toml` | One folder |
| 3 | This computer, for all projects | `~/.auris/tools.toml` | Everything here |
| 4 | The project | `rust-toolchain.toml`, `auris.toml` | Everybody, in Git |
| 5 | The Auris release | `scripts/versions.env` | Everybody |

Lines 1 to 3 are overrides. Line 3 is above the project on purpose: it is for a computer with one fixed version.

An override is a version, a path, or the name of a toolchain in rustup:

```toml
schema = 1

[all]
esp32-compiler = "esp"                     # one fixed compiler, which Auris did not install

[projects."/work/lamp"]
esp32-compiler = "1.99.0.0"
espflash = "/opt/tools/espflash"
```

If the folder of a project moves, its override no longer counts, and the pin does again.

`RUSTUP_TOOLCHAIN` does not count for `auris`, as today. rustup sets it for every program that Cargo starts, so it
is often there by accident.

### An override is always visible

- **`auris build` and `flash`** print one line for each override, also with `--json`, in a field `tools`:
  `ESP32 compiler 1.99.0.0, set on this computer. The project names 1.100.0.0`.
- **`auris doctor`** shows each tool with its version and who decided. An override is no problem by itself.
- **The build report** gets a field `tools`: name, version, GCC, who decided, and what the project names.
  It holds no path, because a path can contain the name of a person.
- **A path counts as an override** even if the version is right. Nobody has compared that file.
- **`auris ota sign`** prints the tools and writes them to `<product>-<version>.tools.json` beside the release. The
  signed file keeps its format. With `--file` nobody knows the tools, and it says that.
- **`flash --no-build` and `ota sign --no-build`** use an image that is there. The tools are stored with it, so these two
  show and sign the ones that made it. If the choice is another one now, they say so.
- **`scripts/same_image_test.sh`** takes the pinned version, and no override can reach it. `check` also builds the `auris` of an
  older commit, which knows only the name `esp`. That one gets its own `RUSTUP_HOME`, where `esp` leads to the pinned copy.

## Commands

| Command | What it does |
|---|---|
| `auris setup` | As today: shows, asks, installs. In a project, it installs what this project uses here. Outside, what the release uses |
| `auris setup esp32-compiler@1.99.0.0` | Installs this version beside the others, and changes no choice |
| `auris tools list` | Every version here, its size, where it is, whether Auris installed it, and which one this project uses and why |
| `auris tools use esp32-compiler@1.99.0.0` | Overrides it on this computer for this project. Offers to install it if it is missing |
| `auris tools remove esp32-compiler@1.99.0.0` | Deletes this version, after a yes, and says how much room that gives |

`use` has three options:

| Option | Meaning |
|---|---|
| `--all` | For all projects on this computer |
| `--pin` | Writes it into the project instead, for Git. Takes only versions, no paths and no names. Alone, it takes those of the Auris release |
| `--reset` | Takes the override away. Then only the name of the tool follows |

After `@` comes a version if it starts with a digit, and a path if it has a slash or a backslash. Anything else is a
toolchain in rustup, such as `esp32-compiler@esp`. All commands also have `--json`, `--no-input` and the usual exit codes.

`remove` refuses what Auris did not install, and a version that an override names. A project whose folder is gone
does not count. It cannot know all projects, so it
says that a project may still pin this version. `setup` brings it back. If the version is only a link to `esp`, only the link goes,
after the same look at the overrides and the same yes.

## Plain `cargo build` and editors

rustup reads `rust-toolchain.toml`, so Cargo and rust-analyzer find the pinned compiler by themselves.

**The override too.** `auris tools use` in a project also sets rustup's own override for that folder, and `--reset` takes
it away. It never replaces one that somebody else has set there, but says so. It
notes in `tools.toml` which override it set, and replaces or removes only that one. For a path, it first makes a link in rustup.

**The linker.** Cargo finds the GCC only in `PATH`. With two versions, that can be the wrong one. rustc also looks in a
folder inside its own toolchain, `lib/rustlib/<computer>/bin`. A short script there starts the GCC of the same version. It names
the exact folder of that GCC, and finds it from its own place, so a copy of the folder elsewhere uses its own GCC.
Auris writes it into its own copies on macOS and Linux. For a link to `esp`, and on Windows, `PATH` still decides.
A build script that compiles C by plain Cargo needs `PATH` everywhere. `auris build` needs none of this.

**One gap stays.** rustup has no override for all projects that wins over a project's file. With `--all`, plain Cargo still
uses the pinned version. `doctor` compares the two, and names the command that sets it for this project.

If the pinned compiler is missing, rustup says `custom toolchain 'auris-esp32-...' ... is not installed`. The comment in
`rust-toolchain.toml` says to run `auris setup`.

## Older projects and an existing `esp`

- `channel = "esp"` in an older project means "the version of the Auris release". `auris` takes its own copy, or `esp` if that is right.
- Plain Cargo still uses `esp` there. If that is another version, `doctor` says so. `auris tools use --pin` changes the file.
- No command changes a project without being asked.
- A computer with the right `esp` needs no download. One with another `esp` gets a second folder of 1.4 GB.
- The scripts of this repository use `cargo +esp` and paths into `toolchains/esp`. They have to take the name from `scripts/env.sh`.

## Different computers

**Without internet.** Copy the folder of the version from another computer with the same system to the same place in
`~/.auris`. `auris setup` finds it, checks the versions, makes the link and downloads nothing. rustup and the packages of the
project have to be there too. Those are a matter of rustup and Cargo.

**Several people on one computer.** Each has their own `~/.auris`. To save room, one person installs into a shared folder that
others can only read, and they run `auris tools use esp32-compiler@/opt/auris/toolchains/... --all`. Do not share
`AURIS_HOME` itself, because it also holds private keys.

| System | What is special |
|---|---|
| macOS on Apple silicon | Nothing |
| Linux on x64 and arm64 | Nothing |
| Windows on x64 | rustup links with a junction if links are not allowed. Until step 2, `setup` takes back what espup writes into three values of the registry. It changes only what leads into its temporary folder. Not tried on Windows |
| macOS on Intel, Windows on ARM | As today: no ESP32 compiler, or not chosen yet |

**Uninstalling Auris** today leaves the compiler. Then it also removes the folders that have the file `auris-tool.toml`, and the
links and overrides in rustup that lead to them. Of the other links, it takes only those that `rustup-names` lists. Deleting `~/.auris` by hand is worse. It also deletes private keys, and
leaves the links and overrides in rustup. A dead link alone harms nothing. **But an override that names one stops plain Cargo
in that folder.** `rustup override list` shows them. `rustup override unset --path <folder>` removes one, also if the project is
still there. `rustup override unset --nonexistent` is only for projects that are gone.

## Which kinds, and when

| Kind | State |
|---|---|
| ESP32 compiler with its GCC | Step 1 |
| espflash | Step 1. The folders exist, the choice does not |
| espup | Several versions are possible today. It only installs, so nobody chooses it. Gone after step 2 |
| Rust for this computer | rustup already keeps versions side by side. Auris only names the one it needs, and never changes the default |
| RISC-V | With step RV7 of the RISC-V plan. It uses ordinary Rust, so the pin is `channel = "1.100.1"` with a target. Nothing new to install |
| C compiler | For the ESP32 it is the GCC above. One for RISC-V comes when a C driver has to build for RISC-V |
| Arduino, Python | Only an idea. Nothing is built for them, and the format has no place reserved |

**Python** is used only by scripts of this repository. No project needs it.

**Arduino** would be more than another tool version. Its core for the ESP32 stands on ESP-IDF and FreeRTOS, and
Auris replaces both. So there are two ways. A project could use single Arduino libraries as C++ code, behind a thin
layer that offers `Wire` or `digitalWrite` with Auris drivers. That needs C++ in the build, which Auris does not have. Or Auris becomes
a core for the Arduino tools, which is a product of its own. Both need their own proposal.

## Steps

**Step 1: Auris never replaces a compiler, and versions work side by side.** Folders, links, pin, the five levels, the
three commands, the lines in `build`, `doctor` and the report, the scripts, the uninstaller and the pages. Done when:

- A test puts another version into `esp`, then runs `setup`, `use` and `remove`. Every file of `esp` is the same afterwards.
- A test has a foreign toolchain with the name that Auris wants. `setup` stops and leaves it alone.
- Two projects with two versions build one after the other, without a change in between.
- One test for each line of the table shows that it wins over the next one, and that `build`, `doctor` and the report say so.
- An older project with `channel = "esp"` builds as before, with a right and with a wrong `esp`.
- Plain `cargo build` uses the pinned compiler and its GCC, with an empty `PATH` beside rustup and the system.
- `scripts/same_image_test.sh` gives the same hashes as before, also with `check` against an older commit.
- Only the GCC changes inside a linked `esp`. The next build without cleaning gives the same image as a clean one, with C code in it.
- With two GCC folders in one `esp`, the pinned one is used, and not the last by name.
- A finished copy in another folder, with a space in its path, links with its own GCC.
- With a file `~/export-esp.sh` that names another compiler, the scripts still use the pinned one.
- espup is started with `RUSTUP_AUTO_INSTALL=0` and in the temporary folder.
- Uninstalling removes the overrides in rustup that lead to a removed compiler, and no others.
- `flash --no-build` and `ota sign --no-build` show the tools that made the image, after the choice was changed.
- The setup test on GitHub's computers passes on Linux and Windows. On Windows the three values are as before.

Stand-ins do for most tests. Two really different compilers need a computer where a second one may be downloaded.

**Step 2: Auris downloads the compiler itself, without espup.** It is three archives: Rust, its source and GCC. Done when:

- Each archive is compared with a checksum in `scripts/versions.env`. Today none is.
- `setup` changes nothing in the registry, and asks GitHub's interface nothing, so its limit of requests does not matter.
- The image is the same as with the compiler from espup.
- For a version without a checksum in the release, it says that before the question.

As built: the checksums are those that GitHub shows for the files of both releases, and for GCC also those in
Espressif's own list. Windows has no archive of its own for the source, because it is in the first one. libclang was looked at once more:
nothing in this repository uses it. What this page says about espup above is how step 1 worked.

**Step 3: RISC-V.** Part of RV7. Done when a computer without the ESP32 compiler builds a project for a RISC-V chip, and `tools list` shows its Rust.

## Decisions

All agreed on 30 December 2026.

| Question | Decision |
|---|---|
| May a version for all projects on a computer win over the project's pin? | Yes. You asked for one fixed version, and it is always shown |
| May a build use a version that Auris was not tested with? | Yes, with a warning each time. Today it is refused |
| May a release be signed with an override? | Yes, with the tools printed and written beside it. Refusing is safer, but then a fixed computer can never release |
| Is the GCC part of the name? | Yes. Otherwise the same name can give two different images |
| Use a right `esp` with a link, instead of a second copy? | Yes. It saves 1.4 GB, and the version is checked at every build |
| Is step 2 worth it? | Yes, right after step 1. It adds the missing checksums and ends the changes on Windows |
| Install libclang too, in step 2? | No. It takes 238 MB, and nothing in this repository uses it. Look once more before |
| Should uninstalling Auris remove its compilers? | Yes, now that they belong only to Auris |

## What was tried

On an Apple silicon Mac, with rustup 1.29.3 from Homebrew, its own home folders, and a copy of the compiler 1.100.0.0:

- A linked compiler outside rustup's folder works by its pin in `rust-toolchain.toml`.
- A rustup override for a folder wins over the pin, and `rustup show active-toolchain` says why.
- `rustup toolchain link` over another link, and over a real folder with a file in it, replaced both without a question.
- Removing a link leaves the folder that it led to. A link to a folder that is gone can still be listed and removed.
- `rustup run <path>` works without any link, so `auris` does not depend on the links.
- Without the GCC in `PATH`, plain `cargo build` of a tiny program failed. With the script in `lib/rustlib/<computer>/bin` it
  linked. A second copy with its own script used its own GCC. A symbolic link instead of the script did not work.

Not tried: two really different versions, espup with a temporary `RUSTUP_HOME`, moving what it installed, an editor,
Linux, Windows, and a second computer. The rest of this page comes from reading.

Read: the sources of [rustup 1.29.0](https://github.com/rust-lang/rustup/tree/1.29.0) and [espup 0.19.0](https://github.com/esp-rs/espup/tree/v0.19.0), and the
documentation of [ESP-IDF](https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-guides/tools/idf-tools.html),
[PlatformIO](https://docs.platformio.org/en/latest/projectconf/sections/env/options/platform/platform_packages.html), [Arduino CLI](https://arduino.github.io/arduino-cli/latest/sketch-project-file/), [mise](https://mise.jdx.dev/configuration.html) and [asdf](https://asdf-vm.com/manage/versions.html).
