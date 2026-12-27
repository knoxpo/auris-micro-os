# Where this code comes from

This package started as a copy of two packages of the esp-hal project,
<https://github.com/esp-rs/esp-hal>, as published on crates.io. It is now changed heavily.

| Package | Version | Commit | SHA-256 of the published file |
| --- | --- | --- | --- |
| esp-radio | 1.0.0-rc.0 | `2826e124368fdfddb73ad1cdc63be926b8f964e3` | `03d2d430202f8dfb1492bc37aed60c361e76279a74d62a843a2fb681c01a4d4f` |
| esp-phy | 0.4.0 | `2826e124368fdfddb73ad1cdc63be926b8f964e3` | `854bb192986f652af8f5d29dce87d2ee1c05fa403dac1ca492af7301a1321d1e` |

Copyright 2021 esp-rs. Both state the licence `MIT OR Apache-2.0`. The published files hold no
licence text, so the two texts next to this file were added. This package keeps that licence.

## What changed

The Git history has one commit for each step: the untouched copy, then without the files that
Bluetooth LE on the ESP32 does not need, then without the branches for other chips and for Wi-Fi,
then everything that stays in one package, then our own hardware layer and kernel below it.

| Here | From | What was changed |
| --- | --- | --- |
| `controller.rs` | esp-radio `ble/btdm/mod.rs` | Same steps and settings. The sleep clock is fixed, and nothing switches off again |
| `callbacks.rs` | esp-radio `ble/btdm/os_adapter_esp32.rs` | Same table. It counts calls, and answers for Wi-Fi are fixed |
| `services.rs`, `queue.rs` | esp-radio `common_adapter.rs`, `compat/` | Written again on the Auris kernel |
| `packet.rs` | esp-radio `ble/mod.rs` | Written again. Drops advertising reports when too many wait |
| `phy.rs` | esp-phy `lib.rs`, `common_adapter.rs` | One start, no stop |
| `phy/init_data.rs` | esp-phy | Only the names of the package |
| `auris-radio.x` | `esp-rom-sys` 0.1.6, linker files for the ESP32 | Only the names and addresses in the ROM that the closed libraries need, 279 of them |
| `calibration.rs`, `heap.rs`, `link.rs`, `report.rs` | none | New. `link.rs` is for the host |
| `radio.rs` in `ports/esp32/chip` | esp-radio `radio_clocks`, `common_adapter.rs` | Power and clocks |

## What is left from Espressif

`scripts/own_code.sh` and `auris build` refuse everything that is not in this table, and refuse
these too in a program without this package.

| What | Why it has to stay |
| --- | --- |
| `esp-wifi-sys-esp32` 0.4.0 | Brings the closed libraries, and the types of their functions. Has no dependencies |
| `libbtdm_app.a` in it | The Bluetooth controller. There is no source code for it |
| `libphy.a` | Starts and calibrates the analog part of the radio. No source code either |
| `librtc.a` | A few functions that the other two call, for the baseband and a temperature |
| `libprintf.a` | `sprintf` for the controller, and the log functions of the calibration, which print nothing here |
| `libcoexist.a` | The package names it for the linker. Nothing in it is used |

## Not clear about the licences

These need a decision by a person before a product or a release goes out.

- **The closed libraries have no licence text.** `esp-wifi-sys-esp32` states `MIT OR Apache-2.0`
  for itself, but its published file holds neither text, nor a copyright line for the libraries.
  Its README says only that they come from ESP-IDF. Espressif publishes such libraries in its own
  repositories, and `esp32-bt-lib` (Bluetooth) and `esp-phy-lib` (`libphy.a`, `librtc.a`) state
  Apache-2.0 there, as seen on 27 December 2026. Nobody has confirmed yet that this covers exactly
  these versions, nor what applies to `libprintf.a`.
- **`libbtdm_app.a` may hold code of another company.** Names such as `rwip_` and `r_llm_` suggest
  a controller that Espressif has licensed. No text in the file says so.
- **`libprintf.a`** looks like a public `printf` with its own MIT licence. It comes without the
  notice that such a licence asks for.
- **Auris itself has no licence file yet**, so nothing says how it goes together with these.
