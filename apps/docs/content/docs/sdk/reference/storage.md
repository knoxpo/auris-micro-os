---
description: Volumes, files and folders, with every call and every error.
branch: main
code: [crates/auris/src/storage.rs, crates/auris/src/lib.rs, crates/fs/src/lib.rs]
---

# Files reference

These are in the module `storage` that `auris::storage!` makes, and in `auris::storage`, with the feature `storage`. `auris build` turns it on for a project that has a volume. [Files](../storage.md) shows how to use them.

## The module

::api crates/auris/src/lib.rs storage

| Macro | What it gives |
|---|---|
| `storage::mount!(cx, "data")` | The [files](#files) of this volume of `auris.toml` |
| `storage::volume!("data")` | The volume itself, for `format` and for use without files |

## Volumes

::api crates/auris/src/storage.rs Volume as storage::Volume

## Files

::api crates/auris/src/storage.rs Files as storage::Files

::api crates/auris/src/storage.rs File as storage::File

::api crates/auris/src/storage.rs List as storage::List

::api crates/fs/src/lib.rs Entry as storage::Entry

::api crates/fs/src/lib.rs Open as storage::Open

## Errors

::api crates/fs/src/lib.rs Error as storage::Error
