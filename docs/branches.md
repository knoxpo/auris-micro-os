# Branches

`main` holds only finished, tested work. Work gets there in two steps.

| Branch | Starts from | Merges into | When |
|---|---|---|---|
| `phase/<number>-<title>`, such as `phase/0-facts` | `main` | `main`, by pull request | The whole phase is done |
| `feature/<name>`, such as `feature/radio-size-test` | Its phase branch | Its phase branch | The feature is done |

- One feature, one branch, one agent or developer. Features of a phase can run side by side,
  each in its own Git worktree.
- A finished feature merges right away. It does not wait for the others.
- Before a feature merges, it takes in the latest phase branch and `scripts/check.sh` passes.
  If it changes what runs on the board, its board tests pass too.
- There is one test board, so board tests take turns.
- After each merge to `main`, open phase branches take in `main`.
- A merged branch is deleted. No branch stays open without a plan to merge it.
- The commit that finishes an item also ticks it in the [roadmap](roadmap.md).

The work up to 26 December 2026 came before these rules. It covers parts of phases 0 and 1,
and goes to `main` as one starting pull request.
