# The same image on every computer

The same source and the same `Cargo.lock` have to give the same unsigned image, byte for byte. Then
anybody can check that a published image comes from the published source. This is gate R-01.

```bash
scripts/same_image_test.sh          # builds the last commit in two unlike folders, and compares
scripts/same_image_test.sh record   # the same, and stores the hashes in benchmarks/same-image.txt
scripts/same_image_test.sh check    # on a second computer: builds that commit, compares the hashes
```

It uses `auris build`, for the bootloader and for the examples `hello`, `bench`, `c-driver-test`
and `bluetooth`. The second folder also has another home for packages, user name, language, time zone and number of jobs. The
first and the second command take about three minutes. None of them touches a board.

`check` first needs `scripts/setup.sh`, and a copy of the repository with its history. The builds use a rustup folder of
their own, in which the pinned compiler also has its old name `esp`, because an older commit asks for that. Another
version with the name `esp` on the computer does not matter, and neither does a choice of `auris tools use`.

## What made images differ

| Cause | What is done |
|---|---|
| The text of a panic names its source file, with the full path for Rust's own library and for downloaded packages | Cargo's `trim-paths` replaces the paths. `auris new` sets it in a project, and [esp32.toml](../scripts/esp32.toml) for the examples |
| Cargo numbers each package, and the order of constants in flash depends on it. For a package outside the project, such as a local copy of Auris, the number contains the full path. It also contains the kind of computer | `auris build` gives each package a number from its name, version and features instead, in [compiler.rs](../tools/cli/src/compiler.rs) |
| C code can contain the date and the time of its build | [auris-c](../tools/c/src/lib.rs) refuses both |

The C compiler also writes the full path of its source, but only into the information for debugging, which
is not in an image. `auris-c` replaces it there too.

Nothing else was found: no date, no build ID that depends on the computer, and no difference from the
number of jobs. The examples `benchmark` and `stress-test` hold the commit, so there the commit is part
of the source.

## Limits

- It holds for `auris build`. `cargo build --release` in a project still depends on the folder of a local
  copy of Auris.
- Compiler flags from the environment, such as `RUSTFLAGS`, or from Cargo's settings in the home folder
  change the program on purpose.
- The versions of the compiler, of its GCC and of espflash have to be the same. `auris build` allows others, but
  shows them in each build and in its report. The scripts of this repository always take the pinned ones.
- If Cargo should start `sccache` or a similar program for the compiler, `auris build` leaves it out.
- `scripts/run.sh` and the other scripts for examples use plain Cargo. Their images are the same in every
  folder, but another kind of computer may give another order.
- Not tried yet: a second computer, Linux and Windows. On Windows, paths in panics may have other slashes.
