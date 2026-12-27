# Installing the `auris` command

**Nothing is published yet, so none of the install commands on this page work today.** Until the
first release, use a copy of the repository, as the [README](../README.md) shows. This page
describes how it will work, and what is already built and tested.

## Systems

| System | Install script | npm |
|---|---|---|
| macOS on Apple silicon | `install.sh` | yes |
| Linux on x64 and arm64 | `install.sh` | yes |
| Windows on x64 | `install.ps1` | yes |
| macOS on Intel | no | no |
| Windows on ARM | not yet | not yet |

Espressif offers no ESP32 compiler for Intel Macs in the version that Auris uses, so Auris cannot
build programs there.

The Linux command needs no particular Linux, because it brings everything with it. Espressif's
compiler, which `auris setup` gets, still needs a system with glibc.

## With the install script

macOS and Linux:

```bash
curl -fsSL https://github.com/knoxpo/auris-micro-os/releases/latest/download/install.sh | sh
```

Windows, in PowerShell 5.1 or newer:

```powershell
irm https://github.com/knoxpo/auris-micro-os/releases/latest/download/install.ps1 | iex
```

It needs no administrator rights. It gets the command for your system, compares its checksum, runs
it once, and only then puts it in its place. If anything goes wrong, an installed command stays as
it is. It does not run `auris setup`.

| `install.sh` | `install.ps1` | |
|---|---|---|
| `--version 0.1.0` or `AURIS_VERSION` | `$env:AURIS_VERSION` | This release instead of the latest one |
| `--modify-path` | `$env:AURIS_MODIFY_PATH = '1'` | Set up PATH without asking |
| `--no-modify-path` | `$env:AURIS_MODIFY_PATH = '0'` | Leave PATH alone |
| `--uninstall` | `$env:AURIS_UNINSTALL = '1'` | Remove Auris |
| `AURIS_HOME` | `$env:AURIS_HOME` | Another folder than `.auris` in your home folder |

Options follow `sh -s --`:

```bash
curl -fsSL https://github.com/knoxpo/auris-micro-os/releases/latest/download/install.sh | sh -s -- --modify-path
```

## With npm

```bash
npm install -g @knoxpo/auris
```

The name is a working name and is not reserved. The package is a small launcher for Node 18 or
newer. npm installs the program from a second package for your system, and runs no script. With
`--omit=optional` npm leaves that second package out, and `auris` then says so.

## What goes where

Everything is in `~/.auris`, or in `AURIS_HOME`. If you choose another folder, keep the variable
set, because `auris setup`, updates and uninstalling need it.

| Path | From | |
|---|---|---|
| `bin/auris`, `bin\auris.exe` | Install script | The command. npm keeps its own copy elsewhere |
| `shell.zsh`, `shell.bash` | Install script | PATH and completion for your shell |
| `tools/espup-<version>`, `tools/espflash-<version>`, `export-esp.sh`, `export-esp.ps1` | `auris setup` | Programs that write to the board, and settings of the compiler |

rustup, Rust and the ESP32 compiler are in rustup's own folders, `~/.rustup` and `~/.cargo`.

## PATH and completion

The script shows the file and the line, and asks before it changes anything. Without a terminal, with
its output in a file, or with `CI=1` or `AURIS_NO_INPUT=1`, it asks nothing, changes no file of your
shell and prints the line.

| Shell | File |
|---|---|
| zsh | `.zshrc`, in `ZDOTDIR` if that is set |
| bash on Linux | `~/.bashrc` |
| bash on macOS | `~/.bash_profile`. If there is only a `~/.bash_login` or `~/.profile`, that one, because bash would no longer read it beside a new `.bash_profile` |
| fish | `conf.d/auris.fish`, a file of its own |
| PowerShell | None. The folder goes into your user's PATH in the registry |

For zsh and bash it is one line, which ends in `# added by the Auris installer`.

With npm and in PowerShell, completion is up to you. `auris completion zsh`, `bash`, `fish` or
`powershell` prints a script for it.

## Next: the ESP32 compiler

```bash
auris setup     # shows what it will load and from where, then asks
auris new       # creates a project
```

## Update and uninstall

To update, run the install script again, or `npm install -g @knoxpo/auris@latest`.

To uninstall, run the script with `--uninstall`, or on Windows with `$env:AURIS_UNINSTALL = '1'`. It
removes the paths in the table above and its own line. Everything else stays, also in `tools`. With
npm, it is `npm uninstall -g @knoxpo/auris`, which leaves what `auris setup` put into `~/.auris`.

Rust and the ESP32 compiler stay, because other projects may use them. To remove the compiler:
`rustup toolchain uninstall esp`.

## What to know

- The checksums come from the same release as the files. They find a damaged download. They do not
  help if somebody takes over the release itself.
- The programs are not signed by Apple or Microsoft. macOS and Windows may warn about a file that you
  downloaded with a browser.
- `install.sh` is tested on a Mac, with a stand-in for the command, once with the real one, and always
  with a server on the same computer.
- `install.sh` on Linux, for x64 and arm64, and `install.ps1` on Windows x64 pass their tests on
  [GitHub's computers](https://github.com/knoxpo/auris-micro-os/actions/runs/52092342563), also with a server on
  the same computer. The release workflow itself has not run.
- The npm launcher is tested with Bun on a Mac, and with Node on Linux and Windows. An installation
  with npm itself has not been tried.
- The command has never been used on Windows or Linux with a board. On Windows, `flash`, `monitor` and
  the questions have not been tried at all, because their tests need a terminal of macOS or Linux.

## How a release is made

There has been none yet.

1. `. scripts/env.sh`, then `python3 -I scripts/release.py version 0.1.0`. It changes `Cargo.toml` and
   `Cargo.lock`. For the first release, also change the texts that say there is none: this page, both
   READMEs and the first lines of both install scripts. Publishing refuses to run before that. Commit,
   and merge into `main`.
2. Start the workflow [Release](../.github/workflows/release.yml) on `main` by hand, without `publish`.
   It builds the command on each system, installs it there, and shows what is still in the way.
3. Put the tag `v0.1.0` on that commit, and start the workflow on the tag, with `publish`.
4. Allow it in the environment `release`. It makes a draft release on GitHub and publishes on npm.
5. Read the draft and publish it. From then on, the install scripts find it.

Before the first time, the owner creates the environment `release` with a reviewer, and gives it the
secret `NPM_TOKEN`. `python3 -I scripts/release.py check` names everything that is in the way, and
without a command the script explains itself.

`scripts/install_test.sh` and `scripts/release_test.py` test all this without a network.

## Later, perhaps

A Homebrew tap.
