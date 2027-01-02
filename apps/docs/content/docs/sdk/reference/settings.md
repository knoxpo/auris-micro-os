---
description: The list of settings, their types and every call.
branch: main
code: [crates/auris/src/settings.rs, crates/storage/src/typed.rs, ports/esp32/start/src/settings.rs]
---

# Settings reference

These are in the module `auris::settings`, with the feature `settings` of `auris`. [Settings](../settings.md) shows how to use them.

## The list

::api crates/auris/src/settings.rs settings

::api crates/auris/src/settings.rs Setting as settings::Setting

`get`, `set` and `unset` exist only in a program for the ESP32. Their `Error` is that of the store, and its `Flash` means that flash itself does not work.

## Types

::api crates/storage/src/typed.rs Text as settings::Text

The trait `settings::Value` stands for everything that a setting can be: `u8`, `u16`, `u32`, `i8`, `i16`, `i32`, `bool` and `settings::Text`. A program cannot add a type of its own.
