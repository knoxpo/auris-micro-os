# auris

The command line of [Auris Micro OS](https://github.com/knoxpo/auris-micro-os), a small real-time
operating system in Rust for the ESP32.

```bash
npm install -g @auris-os/auris@preview   # the newest preview
```

Versions such as `0.1.0-preview.1` are previews: names and formats may still change. Without
`@preview`, npm gets the newest normal release. As long as there is none, do not leave it out.

This package only starts the program. npm installs the program itself from a second package, for
macOS on Apple silicon, Linux on x64 and arm64, or Windows on x64. Nothing runs while installing.

After installing, `auris setup` gets the compiler and tools for the ESP32, and `auris new` creates
a project. [More about installing](https://github.com/knoxpo/auris-micro-os/blob/main/docs/install.md).
