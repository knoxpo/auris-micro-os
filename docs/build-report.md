# Build report

`auris build` measures the finished program and reports what it takes, what is in it and why.
With `--json` the report is in the field `report`. The same JSON is in `target/auris/report.json`.
`auris flash` builds in the same way, but shows only the first lines.

Two commands build too, and then show a part of the report. They also work if `auris build` refuses the
program because of what is in the report, such as its size, and then say so. In JSON, the reason is in
`build_refused`.

- `auris inspect memory` shows the memory, the stacks, and what each package takes there. Its JSON has the
  fields `memory`, `main_stack_bytes`, `stacks`, `largest_in_memory` and `packages`, as below.
- `auris explain <name>` says whether a package, a driver, a device of the board file or optional code is
  in the program, and why. The JSON has a list `found`, because a name can mean several things. The
  `kind` of each is `package`, `driver`, `device`, `optional_code` or `check`. A package has the fields
  below, and `path`, which is the shortest way to it from the project.

## Budgets

If one of these is exceeded, the build ends with exit code 4 and leaves no `flash.bin`.

| Budget | Limit |
|---|---|
| Program, as it is in flash | 704 KiB for `micro`, 444 KiB for `lite` with 1 MB, 188 KiB with 512 KB, 188 KiB for `nano` |
| Bootloader | 48 KiB |
| Main data RAM: data, thread stacks | 120 KiB. The region has 128 KiB, and the main stack needs at least 8 KiB |
| Upper data RAM: large buffers | 98,768 bytes |
| Instruction RAM | 127 KiB, after the 1 KiB for the vectors |
| RTC memory | 8 KiB |
| Data kept in sleep, if there is any | 4 KiB, which is a part of the RTC memory |

Each region counts for itself, because one can overflow while another has room. The sizes of the
regions come from the [linker script](../ports/esp32/runtime/auris-memory.x).

If a program or the bootloader is too big for flash, the report still comes, and shows the largest
parts. If a region overflows, the linker makes no program, so there is nothing to measure. The
message then names the region and, if the linker says it, the bytes. In JSON they are in
`over_budget`, where `bytes_over` can be `null`.

The parts of a program follow each other in flash without gaps, so every new byte counts. Only headers,
checksums and a few bytes for alignment are extra, about 100 bytes in `hello`.

## Optional code

A program holds code for the radio, the ADC, updates and the battery only if the project asks for
it. Otherwise the build fails with exit code 1.

- A package asks by being in the project's own `Cargo.toml`. If only another package brings it, that
  does not count.
- In the project's own `Cargo.toml`, the feature `update` of `auris` asks for updates, and `bluetooth` for
  the radio.
- An analog device in the board file asks for the ADC. So does a release with a signed shell, because it takes
  its random numbers from the ADC while the radio is off.
- The [power service](power.md) in `auris.toml` asks for battery code if its source is a battery. On mains it
  needs none.
- The [planned services](../tools/board/src/lib.rs) will ask for the others.

The check looks for words such as `radio`, `ble`, `adc`, `update` or `power` in the names of all
packages, and inside Auris also in the names of source files and modules. Digits do not matter, so
`adc1` counts too. All words are in [extras.rs](../tools/cli/src/extras.rs). So **new code in Auris for
one of these needs such a name**. A package counts as soon as it is compiled, even if the linker drops
it. Only [Auris's own drivers](board-files.md#drivers) and `auris-power` are compiled for every program, so
they count when their code is in it. The project's own code is not checked, and neither is code with a name that says nothing.

`scripts/project_test.sh` is stricter with the [buttons example](../examples/esp32/buttons/src/main.rs):
every package and every Auris file in it has to be on the list in
[buttons_only.py](../scripts/buttons_only.py).

Every program can confirm itself to the bootloader after a trial, and store a crash record in flash.
That is not update code: it cannot receive or install anything.

## JSON

`schema` is 1. It changes if a field goes away or gets another meaning. New fields can come at any
time. Names for people, such as those of regions, stay the same too. All sizes are in bytes.

| Field | Holds |
|---|---|
| `schema` | Version of this format |
| `budgets` | `name`, `bytes`, `limit_bytes` and `ok` of each budget |
| `padding_bytes` | Headers and padding in the program |
| `memory` | For each region `name`, `size_bytes`, `used_bytes`, and of those `stack_bytes` and `heap_bytes` |
| `main_stack_bytes` | What is left of the main data RAM, all for the main stack. Not in `used_bytes` |
| `stacks` | `name`, `bytes` and `place` of every other stack |
| `largest_in_flash`, `largest_in_memory` | The ten largest functions, constants and variables, as in `stacks`. One that is copied from flash to RAM is in both |
| `packages` | Everything compiled for the chip, largest first: `name`, `version`, `flash_bytes`, `data_ram_bytes`, `instruction_ram_bytes`, `in_image`, `c_code`, `files`, `features`, and `used_by` with the `features` that each user asks for |
| `unnamed_flash_bytes` | Flash that belongs to no package: text, numbers beside code, assembly and closed libraries |
| `drivers` | `name` of each driver in the board file, and the `devices` that ask for it. |
| `shell` | `null` without a [shell](../apps/docs/content/docs/sdk/shell.md). Otherwise its `kind`: `open`, `signed`, or `without-key` if nobody could sign in. And `built_in_commands`, the groups of commands that are in the program besides its own |
| `optional_code` | For radio, ADC, update and battery: `name`, `compiled` for this program, what was `found`, and `asked_by`. The linker may still have dropped it, see `in_image` in `packages` |
| `tools` | The compiler and espflash that made it: `name`, `version`, `gcc`, `chosen_by`, `given_as`, `without_override`, `override` and `tested`. See [below](#tools) |

`c_code` is `true` if the package contains [C code](c-drivers.md) or a finished library: its build script
has linked one, or its metadata says so. C code shares the memory of the firmware and can corrupt it.

Rust's own library has an empty `version` and no `used_by`.

## Tools

The image depends on the ESP32 compiler with its GCC, and on espflash. `tools` has one entry for each.

| Field | Holds |
|---|---|
| `name` | `esp32-compiler` or `espflash` |
| `version`, `gcc` | What the tool says about itself. `gcc` is `null` for espflash |
| `chosen_by` | `environment`, `computer-for-project`, `computer`, `project` or `release`. The [order](https://auris.knoxpo.com/docs/cli/tools) says which one wins |
| `given_as` | `version`, `path` or `name`. Never the path or the name itself |
| `without_override` | What the project or the Auris release names |
| `override` | `true` if this computer or the environment decided |
| `tested` | `true` if this version of Auris was tested with this version |

It holds no path, because that can have the name of a person in it. The same list is in
`target/auris/flash.json`, so `auris flash --no-build` and `auris ota sign --no-build` name the tools that made the
image, and not the choice of now.

## How it counts

- Code belongs to the package of its source file, also if the compiler has put it inside a function
  of another package. That comes from the debug information, so `auris build` always turns it on. It
  never reaches the board. Without a source file, the package in the name of the function counts.
- Constants and variables belong to the package in their name.
- A stack is a variable of the type `Stack<N>`, or an array of them, or a name that ends in `STACK`
  or `STACKS`. A constant in flash is never one. A stack inside another type is recognised only by
  such a name.
- A heap is a variable whose name ends in `HEAP`. Auris has no heap yet, so this is only a rule for
  later.
- The library and the program of the project count together.
- Two versions of one package count together, at the first. `auris explain` then says that it cannot
  tell them apart.
