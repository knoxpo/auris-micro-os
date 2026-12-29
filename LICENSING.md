# Licences

Auris Micro OS is under the Mozilla Public License 2.0, the MPL. The full text is in
[LICENSE](LICENSE). This notice is for every file in this repository, except those listed under
[Other licences](#other-licences):

> This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of
> the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.

## What this means for you

This is a summary, not legal advice. The text of the licence decides.

| You | Then |
|---|---|
| Use Auris at home, at school or inside your company, changed or not | Nothing to do |
| Give or sell a device with Auris in it | Tell the people who get it where the source code of Auris is |
| Change files of Auris, and give or sell the result | Share those files with the people who get it, also under the MPL |
| Write a program, a driver or a package of your own in new files | It is yours. Keep it closed, or choose any licence |

The licence does not make you send changes to this project. We ask you to: a change that is [merged
here](README.md#contributing) is tested with every new version, and you do not have to carry it
along.

## Other licences

| Files | Licence |
|---|---|
| `examples/`, `boards/`, `tools/cli/template/`, what `auris new` writes, and the code shown in the documentation | [MIT](examples/LICENSE-MIT) or [Apache-2.0](examples/LICENSE-APACHE), as you like. They are there to start your own work from |
| `crates/device/`, the interfaces for each kind of device | [MIT](examples/LICENSE-MIT) or [Apache-2.0](examples/LICENSE-APACHE), as you like, so that every driver can use them, also a closed one |
| `ports/esp32/radio/` | MIT or Apache-2.0, as in [the packages it comes from](ports/esp32/radio/ORIGIN.md). The closed libraries of Espressif have their own terms |
| `spikes/radio-size/` | MIT, as in [the examples it comes from](spikes/radio-size/LICENSES.md) |
| The parts of `apps/docs/` that come from [Joinbud](https://github.com/knoxpo/joinbud) | MIT or Apache-2.0 |

The packages that Auris builds on keep their own licences. The MPL gives no right to use the name or
the logo of Auris.

## Before this licence

Until this file was added, everything here was under MIT or Apache-2.0. Whoever got a copy then may
go on using that copy under those terms. What comes later is under the terms above.
