---
description: Every name that a program can use, in one list, with what it is.
branch: phase/4-ota-core
code: [crates/auris/src/lib.rs, crates/auris/src/wiring.rs]
---

# All names

A program starts with a line such as `use auris::{Duration, ThreadCx, println};`. This is what each of these names is, and all others. Choose one for its calls and an example.

New to them? [Hello, line by line](../hello.md) explains these with pictures, and so the decorator `#[auris::main]`.

## Decorators, macros and constants

::api-index sdk/reference

## Threads, time and working together

::api-index kernel/reference/threads kernel/reference/context kernel/reference/time kernel/reference/locks kernel/reference/messages

A few more names are [only in the kernel package](../../kernel/reference/system.md). Programs rarely need them.

## Devices

These are in `auris::wiring`.

::api-index drivers/reference
