# auris-device

What every light sensor, light and other kind of device has in common, for programs and for drivers of
[Auris Micro OS](https://github.com/knoxpo/auris-micro-os).

- **A program** does not add this package. It comes with `auris`, as `auris::device`.
- **A driver** depends on it, and on `embedded-hal`. It names no chip and no pin.

```toml
auris-device = { version = "0.1", registry-index = "sparse+https://pkg.auris.knoxpo.com/index/" }
```

There must be one copy of it in a program. `auris new` and `auris add` write the entry in `Cargo.toml` that
sees to that, and `auris build` checks it.

Versions 0.x can still change: the classes were only tried with simulated devices.

## Licence

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), as you like.
