---
description: Give a device its identity and the code for its label, and know what to do with the label file.
branch: main
code: [tools/cli/src/provision.rs, tools/cli/src/provision/label_record.rs, crates/pairing/src/factory.rs, tools/cli/tests/provision.rs]
---

# auris provision

```bash
auris provision
```

A device with [pairing](../connect/pairing.md) needs an ID of its own, and a label with a code of its own. `auris provision` makes both once, in the folder of a project, and writes them over the cable.

**Use it for tests only.** No outside expert has reviewed the pairing. It was tested on a computer with a stand-in for the board, and has not run on an ESP32 yet.

## What goes where

| | In the device | In the label file |
|---|---|---|
| ID, 16 random bytes | Yes | Yes |
| Code, such as `K7RM-4XPC` | No, only a record that can check it | Yes |
| Text for the QR code | No | Yes |

The label file is `~/.auris/labels/<project>-<identity>.txt`, or the one that you name with `--label`. Only you can read it. The command shows the name of the file and the first 8 digits of the ID, and never the code.

- Whoever has the code can pair a phone, or pretend to be this device. So never put the file into Git. The command refuses a folder where the next `git add` would take it.
- The device cannot show its code again. Without the label and the file, it needs a new code.

## A device that has an identity

It keeps it. The command ends with an error and writes nothing. `auris flash` keeps it too.

`auris provision --replace` gives a new ID and a new code:

- The printed label is worthless then.
- Phones that were paired do not recognise the device any more. The program has to remove them, as after a [factory reset](../connect/pairing.md).

## In the program

The factory data is in two copies. `read_factory_data` takes the first good one:

```rust
let mut record = [0; CODE_RECORD];
let device = read_factory_data(&mut flash, MICRO.factory_data, MICRO.boot.sector_size, &mut record)?;
```

It gives `Some` ID, or `None` if nobody has used `auris provision` on this device or both copies are damaged. An error is one of the flash. `CodeRecord::new(&record)` gives `None` for a record that cannot be used. `Door::open` takes the ID and the record. The example `connect` does not do that yet. It has a public code for tests.

## If it stops in the middle

The label file is written first, and then the device. So no device has a code that nobody knows. If the write fails, run `auris provision --replace`, and delete the label file of the try that failed.

It does not work on Windows yet.
