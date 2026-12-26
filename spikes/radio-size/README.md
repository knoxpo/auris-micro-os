# Radio size test

**Throwaway code.** It answers one question for the [roadmap](../../docs/roadmap.md), item 0.5:
how large is Espressif's Bluetooth example with pairing on? It is also the reference to compare
our own radio driver with in 2.4 and 2.5.

It links Espressif's `esp-hal`, `esp-radio` and `esp-rtos`. An Auris image never does. That is
why this folder is a workspace of its own, with its own lock file. `scripts/check.sh` does not
build it.

| File | What it is |
|---|---|
| `src/bin/ble.rs` | Espressif's `bas_peripheral` example, with pairing from TrouBLE's bonding example |
| `src/bin/hello.rs` | Espressif's async hello world: the same base without radio |
| `measure.sh` | Builds every variant at `s` and `z` and prints the sizes |
| `run.sh` | Writes one of those images to the board and shows its output |

The results are in [benchmarks/](../../benchmarks/). To repeat them:

```sh
spikes/radio-size/measure.sh
spikes/radio-size/run.sh spikes/radio-size/target/images/example-pairing-s.bin 25
```

To see heap use, build with `--features pairing,report`. That adds some code, so it is not part
of the measured images.

Both examples are published under MIT or Apache-2.0, by the
[esp-hal](https://github.com/esp-rs/esp-hal) and
[TrouBLE](https://github.com/embassy-rs/trouble) projects. Their licence texts are in
[LICENSES.md](LICENSES.md).
