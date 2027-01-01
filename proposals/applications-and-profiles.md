# Proposal: installable applications, and which chip gets which profile

Status: the direction and the decisions below were agreed on 1 January 2027. Nothing of it is built. File formats,
sizes and commands are plans until [AR-01](#the-order) has measured them on the ESP32.

## In short

- **One system, many applications.** Auris is not a system for one trade. A lamp, a robot and a power meter run the
  same system, with other applications and drivers.
- **An application can be installed on its own.** Today it is a part of the firmware. Later it can be added, replaced
  and removed without building or writing the firmware again. An application inside the firmware stays possible, and
  stays the right choice for small chips and for control that must be on time.
- **A profile says how much a device can do, and not what it is for.** Which profiles a chip may use depends on its
  cores, its speed and its memory, and never on the name of its processor.

## Which chip gets which profile

| Profile | Cores that run programs |
|---|---|
| Nano, Lite, Micro | One or more |
| Micro Plus, Edge | Two or more, or one that passes a minimum for measured speed and RAM |

1. Each profile also has to fit the flash and the RAM of the chip.
2. The kind of processor never decides. A fast ARM chip with one core may be stronger than a slow chip with two.
3. Work on both cores at the same moment, a fixed core for a thread, and threads that move between cores need two
   real cores. With one strong core, applications take turns.
4. Nano, Lite and Micro use the kernel for one core on every chip, also on the ESP32, which has two. So they carry no
   code for a second core.
5. A low-power core beside the main one, as in the ESP32-C6, does not count.
6. The limits for speed and RAM are not known yet. The plan for Micro Plus sets them with a benchmark. Until then, a
   chip with one core is offered up to Micro.

All profiles come from the same kernel code. An application for one profile runs on a larger one on the same kind of
processor, if it finds the devices that it needs.

### What a profile can do with applications

| | Nano | Lite | Micro | Micro Plus | Edge |
|---|---|---|---|---|---|
| Applications in the firmware | Yes | Yes | Yes | Yes | Yes |
| Installed applications | No | Optional, after v0.1 | Yes, with 4 MB of flash | Yes | Yes |
| Several at once | No | Limited | Yes | Yes | Yes |
| On two cores at the same moment | No | No | No | With two cores | With two cores |
| Sandbox | No | No | Optional | Optional | Optional |

## Words

| Word | Means |
|---|---|
| Static application | A part of the firmware. The [device shell](device-shell.md#several-apps-in-one-project) has these today |
| Installed application | A file of its own on the device, which the system starts and stops |
| Service | An installed application that works for others |
| Driver, library | Packages that are built into a firmware or an application, as today |
| Preset | A list of applications, drivers and settings for a purpose. Not another system |
| `.aex` | One program that the system can load |
| `.aap` | A package to install: the program, its description, settings, files and signature |

Shared libraries that are loaded on their own are not planned yet.

## Applications

**Interface.** An application calls the system through a table with a version. Data has fixed sizes and places, and calls
follow the rules of C, because Rust promises no such thing between two builds. So the firmware can be updated, and
older applications go on working.

**Trust.** A native application runs only if it has a signature that the device accepts, or if the **owner** confirms it
after a clear warning.

- Having a cable is not enough to confirm. In a release, it takes a signed command of the shell, or later the paired
  phone of the owner. So no release gets an open door.
- An unsigned application stays marked as such in every list.
- **The ESP32 cannot lock a native application in.** A bad one can read and change everything. Permissions stop
  mistakes there, and no attack. The warning says so. Chips with memory protection, and a sandbox, come later.

**What must not be an installed application.** Control that protects people or machines, or that has to be on time to
the microsecond, stays in the firmware.

**Place.** Micro uses 2 MiB, and its two slots fill them. So Micro gets a second size with 4 MB and a place for
applications. The layout for 2 MB does not change.

**Size.** The firmware with Bluetooth was planned with 634 to 688 KiB, and the limit is 704 KiB. The part that runs
applications comes on top, so AR-01 measures it first. Gate B-01 decides about the limit.

## Commands that exist stay

| Idea | What it becomes |
|---|---|
| `auris init` | `auris new` |
| `auris driver install` | `auris add`, as today |
| A registry of its own for applications | [Marketplaces](marketplace.md), with more kinds of entries |
| `app`, `run`, `ps`, `top` and `mem` on the device | Commands of the device shell, with its rules for a release |

## The order

| Phase | What | When |
|---|---|---|
| AR | Application runtime: interface, SDK, packages, loader, manager, permissions, several at once, commands | After M7, before v0.1 |
| M8 | Release v0.1: Micro on the ESP32, with installed applications | |
| MP | Micro Plus and Edge, with both cores | After v0.1 |
| AE | Messages between applications, updates over Bluetooth, presets, registry, memory protection, sandbox | After MP |
| M9, M10 | More networks, and updates for many devices | After AE |

The items are in the [roadmap](../docs/roadmap.md). Each has a ticket on the
[board](https://github.com/orgs/knoxpo/projects/2). The release that needs a ticket is its milestone.

## Still open

- Whether a program runs straight from flash, or how much RAM it takes otherwise. Measured in AR-01.
- Whether `.aex` is a small ELF file or a form of our own. Decided in AR-01.
- The limits for speed and RAM of Micro Plus and Edge, and a first chip for Edge.
