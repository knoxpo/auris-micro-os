---
description: How work gets into main, and the rules that go with it.
branch: main
code: [docs/branches.md, docs/roadmap.md]
---

# Branches

`main` holds only finished, tested work. Work gets there in two steps:

| Branch | Starts from | Merges into | When |
|---|---|---|---|
| `phase/<number>-<title>` | `main` | `main`, by pull request | The whole phase is done |
| `feature/<name>` | Its phase branch | Its phase branch | The feature is done |
| `release/<version>` | `main` | `main`, by pull request | A [release](../../../../../docs/releasing.md) is prepared |

- One feature, one branch, one agent or developer. Features of a phase can run side by side, each in its own Git worktree.
- A finished feature merges right away. Before that, it takes in the latest phase branch, and [`scripts/check.sh`](scripts.md) passes.
- If a feature changes what runs on the board, its board tests pass too.
- A pull request to `main` needs two approvals and the checks `description`, `code` and `docs`, which GitHub runs. A new push removes the approvals. Nobody pushes to `main` directly. Only the project owner can override this.
- Every change worth telling users about adds a line under `## Unreleased` in [CHANGELOG.md](https://github.com/knoxpo/auris-micro-os/blob/main/CHANGELOG.md), in the same pull request.
- Merged branches stay. Only the project owner removes old ones.

The full rules are in [branches.md](../../../../../docs/branches.md).

## When an item is done

The [roadmap](../../../../../docs/roadmap.md) has a "done when" for each item. An item is ticked only when a test has shown that, and in the same commit as the work. The roadmap also names what a test did not cover.
