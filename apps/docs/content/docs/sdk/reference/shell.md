---
description: The shell on a running device with every call, and the macros for commands and apps.
branch: main
code: [crates/auris/src/shell.rs, crates/shell/src/program.rs, crates/shell/src/out.rs, crates/shell/src/access.rs, ports/esp32/start/src/shell.rs, crates/auris/src/tree.rs]
---

# Shell reference

## `shell`

These are in the module `auris::shell`, with the feature `shell`. [The shell](../shell.md) shows how to use it. In a development build, it is open to whoever has the cable. [In a release](../shell.md#in-a-release), it is left out or wants a signature. No outside expert has reviewed the code for signing in.

A command is a function with [`#[auris::command]`](decorators.md#auriscommand).

::api crates/auris/src/shell.rs commands

::api crates/auris/src/shell.rs app

::api crates/auris/src/shell.rs apps

::api crates/auris/src/shell.rs println

::api crates/shell/src/out.rs Out

::api crates/shell/src/access.rs Access as shell::Access

::api crates/shell/src/program.rs Result as shell::Result

::api crates/shell/src/program.rs Error as shell::Error

::api crates/shell/src/program.rs App as shell::App

::api crates/shell/src/program.rs Commands as shell::Commands

The rest exists only in a program for the ESP32.

::api ports/esp32/start/src/shell.rs over_cable

::api ports/esp32/start/src/shell.rs STACK

## `auris::tree`

`auris::tree!()` makes the module `tree` of the program, with three commands for the [tree of names](../shell.md#the-tree-of-names). With files, it is `auris::tree!(storage)`, with the devices of the board file `auris::tree!(board)`, and with both `auris::tree!(board, storage)`. Use it once, at the top of the program, with the feature `shell`.

| Command | What it does |
|---|---|
| `tree::ls` | Lists a folder |
| `tree::cat` | Shows a value or a file |
| `tree::stat` | Says whether it is a folder, a value or a file |
