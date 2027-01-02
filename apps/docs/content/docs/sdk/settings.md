---
description: Values with a name and a type that stay in flash, in the program and in the shell.
branch: main
code: [docs/storage.md, crates/storage/src/typed.rs, crates/auris/src/settings.rs, ports/esp32/start/src/settings.rs, examples/esp32/shell-test/src/main.rs]
---

# Settings

A setting is a small value that stays in flash, through restarts, updates and power cuts: a brightness, a name, a mode. It has a name, a type and a default.

## Add them to a program

Turn on the feature `settings` of the `auris` package in `Cargo.toml`. Then make the list, once in a program, in a module of its own:

```rust
mod settings {
    use auris::settings::Text;

    auris::settings! {
        /// In percent.
        brightness: u8 = 40,
        night: bool = false,
        name: Text<16> = Text::new("Lamp"),
    }
}
```

Any thread reads and changes them:

```rust
use settings::SETTINGS;

let percent = SETTINGS.brightness.get(&cx)?;
SETTINGS.brightness.set(&cx, 60)?;
SETTINGS.brightness.unset(&cx)?; // back to 40
```

| Type | What it holds |
|---|---|
| `u8`, `u16`, `u32`, `i8`, `i16`, `i32` | A whole number |
| `bool` | Yes or no |
| `Text<N>` | A text of at most `N` bytes, up to 255 |

- **An error** from `get` means that flash does not work, or that the value was damaged there. You never get a damaged value as if it were good. `set` and `unset` repair it. All settings share one mark in flash. If that is damaged, none can be read, and the first `set` or `unset` puts all the others back to their defaults.
- **`set` also fails if there is no room,** with `Full` or `TooManyKeys`. The compiler counts only the names, and not how long the texts get. In Nano there is room for about 3,000 bytes, where each setting takes at least 32, and one with a long text up to 272.
- **After a power cut**, a setting has its old or its new value.
- **Flash wears out.** The same value again writes nothing, but do not store something that changes every second.
- **`set` waits** until the value is in flash. Sometimes an erase is due, and then it takes longer. Other threads that use a setting wait meanwhile.
- **The thread needs stack.** In the emulator, one that printed and read a setting used up to 5,456 bytes, where the first call also prepared a new device. So 4,096 is too little, and 8,192 was enough.

A program has at most 63 settings. The compiler refuses a name twice, and a default that is too long.

## In the shell

With the feature `shell` too, the module has four commands. They are there only if the program names them where [the shell](shell.md) starts:

```rust
shell::commands![settings::settings, settings::get, settings::set, settings::unset]
```

```
lamp> settings
brightness           40 (default)
night                false (default)
name                 "Lamp" (default)
lamp> set brightness 60
60
lamp> set brightness 300
brightness can be 0 to 255
that is not possible, so nothing changed
lamp> set name "two words"
"two words"
lamp> unset brightness
40 (default)
```

The program sees a new value when it reads the setting the next time. Nothing tells it.

The commands reach this list and nothing else: no key of a paired phone, and nothing that the system keeps there, such as the security epoch of [updates](../ota/index.md).

**In a release** with `release = "signed"`, they are there as all commands of the program are, for the owner of the key. Leave them out of the list if a product should not have them. They are not a group for `commands` in `auris.toml`.

**Nothing is encrypted.** Whoever can use the shell or read the flash can read every setting, so no password belongs here.

## A new version of the program

The name decides where a value is. So the order in the list does not matter, and you can add and remove settings.

| In the new version | What happens |
|---|---|
| Another name | The setting starts from its default. The old value stays in flash. It takes room there, and counts for the 63 |
| Another type, or a shorter `Text` with a longer value stored | The setting starts from its default |
| Another default | It counts for every device that has stored nothing |

**One case is not noticed:** flash has a number made from the name, and not the name. If an old setting of the same type had a name with the same number, the new one starts with its value. For two names, the chance is 1 in 65,535. The compiler compares only the names of one version.

If the old version comes back, it still finds its values, unless the new one has stored another type under the same name.

## Not possible yet

- Removing values that an earlier version of the program left behind.
- Limits such as 0 to 100. The type is the only limit, so check the value where you use it.
- Two lists in one program, for example one for each app.
- The settings in a program that opens the same place in flash with `auris-storage` itself. Each would miss what the other writes.
