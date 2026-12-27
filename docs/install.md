# Installing the `auris` command

The [releases page](https://github.com/knoxpo/auris-micro-os/releases) shows what is out. If it is empty,
nothing on this page can be installed yet: use a copy of the repository, as the
[README](../README.md) shows.

## Preview or normal release

A version such as `0.1.0-preview.1` is a preview. It is for trying out: names, commands and formats
may change in the next one. A preview comes only to those who ask for it, and the commands for a
normal release never bring one.

| | Preview | Normal release |
|---|---|---|
| macOS, Linux | `curl -fsSL https://github.com/knoxpo/auris-micro-os/releases/download/v0.1.0-preview.1/install.sh \| sh` | [Below](#with-the-install-script) |
| Windows, in PowerShell | `irm https://github.com/knoxpo/auris-micro-os/releases/download/v0.1.0-preview.1/install.ps1 \| iex` | [Below](#with-the-install-script) |
| npm | `npm install -g @auris-os/auris@preview` | `npm install -g @auris-os/auris` |

The script on the page of a preview installs exactly that preview. For another one, put its version
into the address. As long as there is no normal release, its address does not exist, and npm without
`@preview` should get an empty package.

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

The newest normal release, for macOS and Linux:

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
| `--version 0.1.0` or `AURIS_VERSION` | `$env:AURIS_VERSION` | This release instead of the latest one. Also a preview, such as `0.1.0-preview.1` |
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
npm install -g @auris-os/auris
```

For a preview, add `@preview`. The package is a small launcher for Node 18 or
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

To update, run the install script again, or `npm install -g @auris-os/auris@latest`. To go from one
preview to the next, use the address of the new one, or `npm install -g @auris-os/auris@preview`.

To uninstall, run the script with `--uninstall`, or on Windows with `$env:AURIS_UNINSTALL = '1'`. It
removes the paths in the table above and its own line. Everything else stays, also in `tools`. With
npm, it is `npm uninstall -g @auris-os/auris`, which leaves what `auris setup` put into `~/.auris`.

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
  the same computer.
- The release workflow [ran on `main`](https://github.com/knoxpo/auris-micro-os/actions/runs/52103146967) on
  27 December 2026 without publishing, and all its jobs passed. That was before it could make a preview.
  Its last job, which publishes, has never run.
- The npm launcher is tested with Bun on a Mac, and with Node on Linux and Windows. An installation
  with npm itself has not been tried.
- The command has never been used on Windows or Linux with a board. On Windows, `flash`, `monitor` and
  the questions have not been tried at all, because their tests need a terminal of macOS or Linux.

## How a release is made

The workflow [Release](../.github/workflows/release.yml) builds and tests everything. It only starts
by hand, and publishes nothing by itself: it makes a draft on GitHub, and *stages* the packages on npm.
A person then publishes the draft, and approves the packages on npm with a second factor.

npm needs this way. From January 2027, a token [can no longer publish directly](https://docs.npmjs.com/about-access-tokens),
and a package that does not exist yet [can be staged](https://docs.npmjs.com/staged-publishing).

### Once, before the first release

1. **npm account and organisation.** On npmjs.com, turn on two-factor authentication in your account.
   The packages belong to the organisation `auris-os`, which exists. Open it there, and check that your
   account is an owner of it.
2. **GitHub environment.** `release` exists, with a reviewer. In the repository's *Settings*,
   *Environments*, `release`: check that the reviewer is you, and that *Prevent self-review* is off,
   or you cannot approve a run that you started. Under *Deployment branches and tags*, choose *Selected
   branches and tags*, and add a rule with the type *Tag* and the pattern `v*`.

### Each release

For a normal release, leave out `-preview.1` everywhere, and write `--prerelease=false` in step 7.

1. **Prepare**, on a branch: `. scripts/env.sh`, then
   `python3 -I scripts/release.py version 0.1.0-preview.1`. It changes `Cargo.toml` and `Cargo.lock`.
   Write `docs/releases/0.1.0-preview.1.md`, the text of the release page, and change the version in
   the commands above. Commit, and merge into `main`.
2. **Rehearse** on `main`. This publishes nothing, and its job `assemble` lists what is in the way.
   Only the missing tag may be left:

   ```bash
   gh workflow run release.yml --repo knoxpo/auris-micro-os --ref main
   gh run list --repo knoxpo/auris-micro-os --workflow release.yml --limit 1
   gh run watch --repo knoxpo/auris-micro-os <number of the run>
   ```

3. **Tag** the same commit. `check` has to say `ready to publish` before the tag goes to GitHub:

   ```bash
   git fetch origin && git switch --detach origin/main
   git tag v0.1.0-preview.1
   python3 -I scripts/release.py check
   git push origin v0.1.0-preview.1
   ```

4. **npm token.** Each release gets a new one, because step 9 deletes it.
   [On npmjs.com](https://docs.npmjs.com/creating-and-viewing-access-tokens), your picture,
   *Access Tokens*, *Generate New Token*:

   | Field | Value |
   |---|---|
   | Bypass two-factor authentication | Not ticked. Staging does not need it |
   | Packages and scopes, permissions | *Read and write (stage only)* |
   | Select packages | *Only select packages and scopes*, then the scope `@auris-os` |
   | Organizations | *No access*. It is not needed for packages |
   | Expiration | 7 days |

   With this token, nobody can publish a package without your second factor. It can still move tags
   and deprecate versions. Store it on GitHub. This asks for it, does not show it, and replaces an
   older one:

   ```bash
   gh secret set NPM_TOKEN --env release --repo knoxpo/auris-micro-os
   gh secret list --env release --repo knoxpo/auris-micro-os    # only names and dates
   ```

5. **Start it on the tag.** On a branch, the last job would be skipped:

   ```bash
   gh workflow run release.yml --repo knoxpo/auris-micro-os --ref v0.1.0-preview.1 -f publish=true
   ```

6. **Allow the last job.** Open the run on GitHub, [*Review deployments*](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/review-deployments),
   `release`, *Approve and deploy*. From then on, the names of the packages are public on npm, with an
   empty version `0.0.0-stage`. The programs are not.
7. **Read the draft**, and publish it. `--prerelease` keeps a preview from becoming the latest release:

   ```bash
   gh release view v0.1.0-preview.1 --repo knoxpo/auris-micro-os --web
   gh release edit v0.1.0-preview.1 --repo knoxpo/auris-micro-os --prerelease --draft=false
   ```

8. **Approve on npm.** On npmjs.com, *Staged Packages* in your account: five packages, each with the
   tag `preview`, or `latest` for a normal release. For the first preview, approve only
   `@auris-os/auris-linux-x64`, and look at its tags:

   ```bash
   curl -s https://registry.npmjs.org/-/package/@auris-os%2fauris-linux-x64/dist-tags
   ```

   `preview` should name the preview, and `latest` the empty version `0.0.0-stage`. npm's documentation
   does not say so, but it was so for another package that began with a preview. Then approve the other
   three for the systems, and `@auris-os/auris` last, because it needs them. Look at its tags too:

   ```bash
   curl -s https://registry.npmjs.org/-/package/@auris-os%2fauris/dist-tags
   ```

   If `latest` names the preview there, an ordinary `npm install` would bring it. Move it back at once.
   This needs npm on your computer and asks for your second factor. It has not been tried:

   ```bash
   npm login
   npm dist-tag add @auris-os/auris@0.0.0-stage latest
   ```

9. **Clean up.** Delete the token on npmjs.com, and the secret on GitHub:

   ```bash
   gh secret delete NPM_TOKEN --env release --repo knoxpo/auris-micro-os
   ```

If the last job fails halfway, start only that one again, with the same files. This works for 30 days:

```bash
gh run rerun --repo knoxpo/auris-micro-os <number of the run> --failed
```

If the token has expired or is deleted by then, store a new one first, as in step 4.

The job fills a draft that is there already, leaves a public release as it is, and skips packages that
npm has or that wait there. If npm refuses one, the job goes on with the others and names it at the end.

A version that was ever on npm cannot be used again. If something is wrong with it, make the next
one, such as `0.1.0-preview.2`.

Once the packages exist, npm can trust the workflow itself, [without a token](https://docs.npmjs.com/trusted-publishers).
Set that up for each of the five packages, with the workflow `release.yml` and the environment
`release`, not more than 2 days before the next release, because it expires otherwise. This has not
been tried.

`python3 -I scripts/release.py check` names everything that is in the way, and without a command the
script explains itself. `scripts/install_test.sh` and `scripts/release_test.py` test all this without a
network.

## Later, perhaps

A Homebrew tap.
