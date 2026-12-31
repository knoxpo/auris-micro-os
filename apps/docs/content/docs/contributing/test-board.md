---
description: There is one test board. A lock lets people and agents take turns.
branch: main
code: [docs/branches.md, scripts/board.sh, scripts/board.py]
---

# Sharing the test board

There is one test board, and several people and agents use it. A lock makes them take turns. All worktrees of the repository share it.

`run.sh`, `flash.sh`, `listen.sh`, `benchmark.sh` and `stress.sh` take the lock by themselves, and give it back when they end, also after a failure. If the board is taken, they wait. First come, first served.

## See who has it

```bash
scripts/board.sh
```

This shows who has the board and who waits, with branch, folder, command and since when.

## Keep it for several steps

```bash
scripts/board.sh bash -c 'first step && second step'
```

## With the auris command

`auris test`, `bench` and `flash` lock the port in `~/.auris/locks/`, and the script takes the same lock, so the two see each other: whoever comes second waits. That lock has no order, and `auris monitor` does not take it. So put the script in front for your turn in the line:

```bash
scripts/board.sh auris flash --monitor
```

## Rules

- Never use the board without these scripts.
- Agents set `AURIS_AGENT` to their name. Without it, the lock shows the Claude session or the user.
- If an agent dies, its lock goes away once the last program that it started on the board has ended. Nobody has to clear it.
