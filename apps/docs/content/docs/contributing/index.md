---
description: How work on Auris is organised, from a branch to the test board to a finished item.
branch: main
code:
  - CONTRIBUTING.md
  - docs/branches.md
  - docs/roadmap.md
  - scripts/setup.sh
  - scripts/check.sh
---

# Contributing

These pages are for work on Auris itself. To build a device with it, start with the [quick start](../quick-start.md) instead.

| Page | Answers |
|---|---|
| [Work from the repository](setup.md) | How do I set up the tools and build the command? |
| [Branches](branches.md) | Where does my work start, and how does it get into `main`? |
| [Sharing the test board](test-board.md) | How do several people and agents use the one board? |
| [Scripts and tests](scripts.md) | What do I run before a merge, and what does it need? |

## Your first change

Changes are welcome, from a corrected word to a new driver. [CONTRIBUTING.md](../../../../../CONTRIBUTING.md) goes through it step by step: how to find and take a ticket, set up, check the change, and open a pull request. Many changes need no board.

Auris is under the [Mozilla Public License 2.0](../../../../../LICENSING.md). What you send in is under the licence of the files that it belongs to, and you keep the copyright of your work.

## The way of a change

This is how those who work on the phases of the roadmap do it.

1. Pick an item from the [roadmap](../../../../../docs/roadmap.md). Its "done when" says what has to be shown.
2. Start a `feature/` branch from the branch of its phase, in a Git worktree of its own.
3. [Install the pinned tools](setup.md) with `scripts/setup.sh`, if they are not there yet.
4. Write the change and its tests.
5. Take in the latest phase branch, and run `scripts/check.sh`. It needs no board.
6. If the change alters what runs on the board, run its [board tests](scripts.md#on-the-board) too.
7. Merge into the phase branch, and tick the item in the commit that finishes it.

## What counts as done

An item is done when a test has shown it, and not when the code is written. The roadmap names the proof, and also what the test did not cover. These pages follow the same rule: they describe only what is finished.
