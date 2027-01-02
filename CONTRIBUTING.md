# Contributing to Auris

Changes are welcome, from a corrected word to a new driver. You do not need a board for many of them.

**Found a security fault?** Do not write it in an issue or a pull request. [SECURITY.md](SECURITY.md) says how to report it privately.

## Find something to do

[Ready to pick up](https://github.com/orgs/knoxpo/projects/2/views/3) lists the tickets that anyone can start now. Each says what has to be done and how to test it.

| You have | You can |
|---|---|
| No board | Improve a page, work on the `auris` command, or write logic with tests that run on your computer |
| An ESP32 | Also change what runs on the chip, and try `auris` with a board on Linux or Windows |
| A sensor or another part | Test its driver with the real part. For a driver that we do not have, ask first |
| A phone with Bluetooth | Try the [first connection](apps/docs/content/docs/connect/first-connection.md). You need an ESP32 too |

The board to get is an ESP32 DevKit V1 or another one with the ESP32-WROOM-32: chip revision 3.0 or newer, 4 MB of flash, and a USB cable that carries data.

## Take a ticket

1. Write in a comment that you take it, and wait until it is assigned to you. So nobody builds the same thing twice.
2. If you stop, say so in the ticket. That is no problem, and somebody else can go on.

A small correction needs no ticket. For something large without one, open an [issue](https://github.com/knoxpo/auris-micro-os/issues/new/choose) first.

We move the tickets on the board. **Testing** means that the work is built, but a run on a board, a real part, a long run or a review is still missing. A ticket is closed when a test has shown what it asks for, and not when the code is written.

## Make the change

1. Fork the repository on GitHub. Then clone the original, and add your fork:

   ```bash
   git clone https://github.com/knoxpo/auris-micro-os.git
   cd auris-micro-os
   git remote add fork https://github.com/<your name>/auris-micro-os.git
   ```

2. Start a branch from `main`. If your ticket names another branch, such as `phase/5-packages-and-power`, put that in place of `main`:

   ```bash
   git switch -c feature/<name> origin/main
   ```

3. Make the change, and run the check for it:

   | You changed | Set up once | Check |
   |---|---|---|
   | Only pages in `apps/docs` | Install [Bun](https://bun.sh), then `cd apps/docs && bun install` | `bun run check`, in `apps/docs` |
   | Anything else | `scripts/setup.sh` | `scripts/check.sh` |

   Neither needs a board. `scripts/setup.sh` runs only on a Mac with Apple silicon. On Linux and Windows, [set up the tools](apps/docs/content/docs/contributing/setup.md#linux-and-windows) another way, and say in the pull request what you could not run.

4. If you changed what runs on the chip, also run its [board tests](apps/docs/content/docs/contributing/scripts.md#on-the-board). They overwrite what is on the board. Without a board, say so, and we run them.

5. If users will notice the change, add a line under `## Unreleased` in [CHANGELOG.md](CHANGELOG.md).

6. Commit, push to your fork, and open a pull request into the branch that you started from:

   ```bash
   git push -u fork feature/<name>
   ```

7. For a pull request into `main`, GitHub then runs three checks, and all have to pass:

   | Check | What it asks for |
   |---|---|
   | `description` | Text below each of the headings What, Why, and How it was tested |
   | `code` | `scripts/check.sh` passes, on Linux and without the emulator. Each part of it has a job of its own, such as `code / host`, and a change only to `apps/docs` or the change log runs only the parts that read it |
   | `docs` | `bun run check` passes in `apps/docs` |

   It also needs two approvals. A new push removes the approvals that it had.

What you send in is under the licence of the files that it belongs to, and you keep the copyright of your work. [Licences](LICENSING.md) has the details.

## Read more

- [How work on Auris is organised](apps/docs/content/docs/contributing/index.md), and [how branches work](docs/branches.md)
- [All scripts and tests](apps/docs/content/docs/contributing/scripts.md)
- [How to write a page](apps/docs/README.md)
- [The roadmap](docs/roadmap.md), with the proof for each finished item
