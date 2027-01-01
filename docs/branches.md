# Branches

`main` holds only finished, tested work. Work gets there in two steps.

| Branch | Starts from | Merges into | When |
|---|---|---|---|
| `phase/<number>-<title>`, such as `phase/0-facts` | `main` | `main`, by pull request | The whole phase is done |
| `feature/<name>`, such as `feature/radio-size-test` | Its phase branch | Its phase branch | The feature is done |
| `release/<version>` | `main` | `main`, by pull request | `scripts/release.sh` makes it, for a [release](releasing.md) |

- One feature, one branch, one agent or developer. Features of a phase can run side by side,
  each in its own Git worktree.
- A finished feature merges right away. It does not wait for the others.
- Before a feature merges, it takes in the latest phase branch and `scripts/check.sh` passes.
  If it changes what runs on the board, its board tests pass too.
- A pull request to `main` needs two approvals and the checks `description`, `code` and `docs`, which
  GitHub runs. A new push removes the approvals. Then any of the three admins can merge it. Only Nayan
  can override this, and only on a pull request. Nobody pushes to `main` directly, not even Nayan.
- Nobody force pushes to a phase branch.
- Only Nayan makes, moves or deletes a tag that starts with `v`, because releases are built from them.
- GitHub enforces these rules, and that only Nayan deletes branches, with its
  [rulesets](https://github.com/knoxpo/auris-micro-os/rules).
- There is one test board, so board tests take turns, as described below.
- After each merge to `main`, open phase branches take in `main`.
- Merged branches stay, so that work can be reverted. Only Nayan removes old ones: no agent
  deletes a branch, on the computer or on GitHub.
- Every change worth telling users about adds a line under `## Unreleased` in the
  [change log](../CHANGELOG.md), in the same pull request.
- No branch stays open without a plan to merge it.
- The commit that finishes an item also ticks it in the [roadmap](roadmap.md).

## Sharing the test board

The board has a lock, shared by all worktrees of this repository. `run.sh`, `flash.sh`,
`listen.sh` and `benchmark.sh` take it by themselves and give it back when they end, also when
a test fails or is stopped.

- If the board is taken, the script waits. First come, first served.
- When the board becomes free, the next in line is woken at once. As a backup, it also checks
  every 60 seconds and says who has the board.
- `scripts/board.sh` alone shows who has the board and who waits: agent, branch, folder,
  process, command and since when. Use it to check on an agent that takes too long.
- If an agent dies, its lock goes away by itself, once the last program it started on the
  board has ended. Nobody has to clear it.
- Agents set `AURIS_AGENT` to their name, such as `AURIS_AGENT=radio-size-test`. Without it,
  the lock shows the Claude session or the user.
- To keep the board for several steps, run them as one command:
  `scripts/board.sh bash -c 'first step && second step'`.
- The `auris` command does not know this lock, because it also works outside this repository.
  Run it as `scripts/board.sh auris flash --monitor`, or by full path from another folder.
- Never use the board without these scripts. A program that skips the lock is noticed only if
  it is using the serial port at that moment.

## Before these rules

The work up to 26 December 2026 came before these rules. It covers parts of phases 0 and 1,
and goes to `main` as one starting pull request.
