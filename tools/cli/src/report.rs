//! The build report: how much flash and memory a program takes, what is in it and why, and
//! whether it stays within its budgets. docs/build-report.md describes the JSON.

use std::{collections::HashMap, fmt::Write};

use auris_board::Board;

use crate::{
    extras::{EXTRAS, Found},
    output::{array, object, string},
    packages::Package,
    program::{Kind, Program, Symbol, crate_of},
    release_shell,
    toolchain::REGIONS,
};

/// Changes when a field goes away or gets another meaning. New fields do not change it.
const SCHEMA: u32 = 1;
/// The page of a package with C code has the same sentence.
const C_WARNING: &str = "C code shares the memory of the firmware and can corrupt it";
/// How many of the largest parts are listed.
const LARGEST: usize = 10;

pub struct Report {
    pub budgets: Vec<Budget>,
    /// Part of the program: headers, the checksums at its end, and gaps between its parts.
    padding: usize,
    memory: Vec<Memory>,
    main_stack: usize,
    stacks: Vec<(String, usize, &'static str)>,
    in_flash: Vec<(String, usize, &'static str)>,
    in_memory: Vec<(String, usize, &'static str)>,
    pub packages: Vec<Usage>,
    /// Code and constants that no package can be found for.
    unnamed: usize,
    /// With the devices in the board file that use them.
    pub drivers: Vec<(String, Vec<String>)>,
    pub extras: Vec<Found>,
    /// What made it, as JSON.
    tools: String,
    /// None for a program without one.
    pub shell: Option<Shell>,
}

/// The shell of the program.
pub struct Shell {
    pub kind: auris_shell::Kind,
    /// Whether the built-in commands that change something are there.
    pub control: bool,
    /// Whether the owner of a key can set the time with a command.
    pub time: bool,
}

#[derive(Debug, PartialEq)]
pub struct Budget {
    pub name: String,
    pub bytes: usize,
    pub limit: usize,
}

struct Memory {
    name: &'static str,
    size: usize,
    used: usize,
    stacks: usize,
    heap: usize,
}

/// What a package takes.
#[derive(Default)]
pub struct Usage {
    pub package: Package,
    flash: usize,
    /// In both data regions, without the instruction RAM.
    data: usize,
    instruction: usize,
    /// Its source files with code in the program.
    files: Vec<String>,
}

/// JSON of names and numbers.
type Fields = Vec<(&'static str, String)>;

fn strings(list: &[String]) -> String {
    array(list.iter().map(|s| string(s)))
}

impl Shell {
    /// The names of the groups. Those that somebody chooses are as in `auris.toml`.
    fn groups(&self) -> impl Iterator<Item = &'static str> {
        [
            ("look", true),
            ("control", self.control),
            ("time", self.time),
        ]
        .into_iter()
        .filter_map(|(name, is_there)| is_there.then_some(name))
    }
}

impl Budget {
    pub fn over(&self) -> Option<usize> {
        self.bytes.checked_sub(self.limit).filter(|over| *over > 0)
    }
}

/// The name of a region if the address is in one.
fn region(program: &Program, address: usize) -> Option<&'static str> {
    let region = program.regions.iter().find(|r| r.holds(address))?;
    let known = REGIONS.iter().find(|(name, _)| *name == region.name)?;
    Some(known.1)
}

fn largest<'a>(
    program: &Program,
    symbols: impl Iterator<Item = &'a Symbol>,
) -> Vec<(String, usize, &'static str)> {
    let mut list: Vec<_> = symbols
        .map(|s| (s.name.clone(), s.size, place(program, s)))
        .collect();
    sort(&mut list);
    list
}

fn place(program: &Program, symbol: &Symbol) -> &'static str {
    region(program, symbol.start).unwrap_or("flash")
}

/// Largest first, and in a fixed order if two have the same size.
fn sort<T: Ord>(list: &mut [(String, usize, T)]) {
    list.sort_by(|a, b| (b.1, &a.0, &a.2).cmp(&(a.1, &b.0, &b.2)));
}

impl Report {
    /// `root` is the name of the project. `sizes` are the budgets of the images in flash, with the
    /// program first.
    pub fn new(
        program: &Program,
        packages: Vec<Package>,
        root: &str,
        board: &Board,
        sizes: Vec<Budget>,
        tools: String,
    ) -> Self {
        let mut budgets = sizes;
        let in_flash = program.sections.iter().filter(|s| s.in_flash);
        let padding = budgets[0].bytes - in_flash.map(|s| s.size).sum::<usize>();

        let mut memory = Vec::new();
        let mut main_stack = 0;
        for (id, name) in REGIONS {
            let Some(region) = program.regions.iter().find(|r| r.name == id) else {
                continue;
            };
            let ends = program.sections.iter().filter(|s| region.holds(s.start));
            let end = ends.map(|s| s.start + s.size).max();
            let used = end.unwrap_or(region.start) - region.start;
            let sum = |kind| {
                let inside = program.symbols.iter().filter(|s| region.holds(s.start));
                inside.filter(|s| s.kind == kind).map(|s| s.size).sum()
            };
            let mut limit = region.size;
            if id == "main_data" {
                main_stack = region.size - used;
                limit -= program.stack_least;
            }
            memory.push(Memory {
                name,
                size: region.size,
                used,
                stacks: sum(Kind::Stack),
                heap: sum(Kind::Heap),
            });
            budgets.push(Budget {
                name: name.into(),
                bytes: used,
                limit,
            });
        }

        let symbols = || program.symbols.iter();
        let in_memory = symbols().filter(|s| s.kind != Kind::Code && place(program, s) != "flash");
        let mut in_flash = largest(program, symbols().filter(|s| s.in_flash));
        let mut in_memory = largest(program, in_memory);
        in_flash.truncate(LARGEST);
        in_memory.truncate(LARGEST);

        let sources = program.code.iter().filter_map(|code| code.from.as_ref());
        // Code is known by its source file already.
        let names = symbols().filter(|s| s.kind != Kind::Code);
        let extras = EXTRAS.iter().map(|extra| {
            extra.find(
                root,
                &packages,
                sources.clone().map(|(name, file)| (&**name, &**file)),
                names.clone().map(|s| s.name.as_str()),
                board,
            )
        });
        let extras = extras.collect();

        let mut drivers: Vec<(String, Vec<String>)> = Vec::new();
        for device in &board.devices {
            match drivers.iter_mut().find(|(name, _)| *name == device.driver) {
                Some((_, devices)) => devices.push(device.name.clone()),
                None => drivers.push((device.driver.clone(), vec![device.name.clone()])),
            }
        }

        let (packages, unnamed) = usage(program, packages);
        Self {
            budgets,
            padding,
            memory,
            main_stack,
            stacks: largest(program, symbols().filter(|s| s.kind == Kind::Stack)),
            in_flash,
            in_memory,
            packages,
            unnamed,
            drivers,
            extras,
            tools,
            shell: None,
        }
    }

    pub fn json(&self) -> String {
        object(&self.fields())
    }

    /// Only what `memory_text` shows.
    pub fn memory_fields(&self) -> Fields {
        let mut fields = self.fields();
        fields.retain(|(name, _)| {
            let shown = "memory main_stack_bytes stacks largest_in_memory packages";
            shown.split(' ').any(|shown| shown == *name)
        });
        fields
    }

    fn fields(&self) -> Fields {
        let parts = |list: &[(String, usize, &str)]| {
            array(list.iter().map(|(name, bytes, place)| {
                object(&[
                    ("name", string(name)),
                    ("bytes", bytes.to_string()),
                    ("place", string(place)),
                ])
            }))
        };
        let budgets = self.budgets.iter().map(|b| {
            object(&[
                ("name", string(&b.name)),
                ("bytes", b.bytes.to_string()),
                ("limit_bytes", b.limit.to_string()),
                ("ok", b.over().is_none().to_string()),
            ])
        });
        let memory = self.memory.iter().map(|m| {
            object(&[
                ("name", string(m.name)),
                ("size_bytes", m.size.to_string()),
                ("used_bytes", m.used.to_string()),
                ("stack_bytes", m.stacks.to_string()),
                ("heap_bytes", m.heap.to_string()),
            ])
        });
        let packages = self.packages.iter().map(|p| object(&p.fields()));
        let drivers = self.drivers.iter().map(|(name, devices)| {
            object(&[("name", string(name)), ("devices", strings(devices))])
        });
        let extras = self.extras.iter().map(|e| object(&extra_fields(e)));
        vec![
            ("schema", SCHEMA.to_string()),
            ("budgets", array(budgets)),
            ("padding_bytes", self.padding.to_string()),
            ("memory", array(memory)),
            ("main_stack_bytes", self.main_stack.to_string()),
            ("stacks", parts(&self.stacks)),
            ("largest_in_flash", parts(&self.in_flash)),
            ("largest_in_memory", parts(&self.in_memory)),
            ("packages", array(packages)),
            ("unnamed_flash_bytes", self.unnamed.to_string()),
            ("drivers", array(drivers)),
            ("optional_code", array(extras)),
            ("tools", self.tools.clone()),
            (
                "shell",
                self.shell.as_ref().map_or("null".into(), |shell| {
                    let groups = shell.groups().map(string);
                    object(&[
                        ("kind", string(release_shell::word(Some(shell.kind)))),
                        ("built_in_commands", array(groups)),
                    ])
                }),
            ),
        ]
    }

    /// Of each region, and every stack.
    fn add_memory(&self, out: &mut String) {
        *out += "Memory                  size    stacks      heap     other    unused\n";
        for m in &self.memory {
            // The main stack gets the rest of its region.
            let main_stack = if m.name == REGIONS[0].1 {
                self.main_stack
            } else {
                0
            };
            let _ = writeln!(
                out,
                "  {:<17}{:>9} {:>9} {:>9} {:>9} {:>9}",
                m.name,
                m.size,
                m.stacks + main_stack,
                m.heap,
                m.used.saturating_sub(m.stacks + m.heap),
                m.size - m.used - main_stack
            );
        }
        let main_stack = (
            "main stack, which gets the rest".to_owned(),
            self.main_stack,
        );
        let mut stacks = vec![(main_stack.0, main_stack.1, REGIONS[0].1)];
        stacks.extend(self.stacks.iter().cloned());
        self.add_parts(out, "Stacks", &stacks);
    }

    fn add_parts(&self, out: &mut String, title: &str, list: &[(String, usize, &str)]) {
        let _ = writeln!(out, "\n{title}");
        for (name, bytes, place) in list {
            let _ = writeln!(out, "{bytes:>9}  {place:<15}  {}", short(name));
        }
    }

    /// Only the memory, for people.
    pub fn memory_text(&self) -> String {
        let mut out = String::new();
        self.add_memory(&mut out);
        self.add_parts(&mut out, "Largest in memory", &self.in_memory);
        out += "\nPackages in memory   data RAM  instruction RAM\n";
        let mut packages: Vec<_> = self.packages.iter().collect();
        packages.retain(|p| p.data + p.instruction > 0);
        packages.sort_by_key(|p| std::cmp::Reverse(p.data + p.instruction));
        for p in packages {
            let (name, data) = (&p.package.name, p.data);
            let _ = writeln!(out, "  {name:<19}{data:>8} {:>16}", p.instruction);
        }
        out.trim_end().into()
    }

    /// For people.
    pub fn text(&self) -> String {
        let mut out = String::from("Budgets                bytes     limit      left\n");
        for b in &self.budgets {
            let _ = match b.over() {
                None => writeln!(
                    out,
                    "  {:<17}{:>9} {:>9} {:>9}",
                    b.name,
                    b.bytes,
                    b.limit,
                    b.limit - b.bytes
                ),
                Some(over) => writeln!(
                    out,
                    "  {:<17}{:>9} {:>9}   {over} OVER",
                    b.name, b.bytes, b.limit
                ),
            };
        }
        let _ = writeln!(
            out,
            "  {} bytes of the program are headers and padding",
            self.padding
        );
        out += "\n";
        self.add_memory(&mut out);
        self.add_parts(&mut out, "Largest in flash", &self.in_flash);
        self.add_parts(&mut out, "Largest in memory", &self.in_memory);
        out += "\nPackages        flash  data RAM  instruction RAM\n";
        let (inside, dropped): (Vec<_>, Vec<_>) = self.packages.iter().partition(|p| p.in_image());
        for p in inside {
            let _ = writeln!(
                out,
                "  {:<19}{:>7} {:>9} {:>16}  {}",
                p.package.name,
                p.flash,
                p.data,
                p.instruction,
                p.why()
            );
        }
        let _ = writeln!(
            out,
            "  {:<19}{:>7}  text, numbers beside code, assembly, closed libraries",
            "without a package", self.unnamed
        );

        let with_c = self.packages.iter().filter(|p| p.package.c_code);
        let with_c: Vec<_> = with_c.map(|p| p.package.name.as_str()).collect();
        out += "\nC code and finished libraries\n";
        out += &match with_c[..] {
            [] => "  none\n".into(),
            _ => format!("  {}\n  {C_WARNING}\n", with_c.join(", ")),
        };

        out += "\nDrivers in the board file\n";
        for (name, devices) in &self.drivers {
            let _ = writeln!(out, "  {name}: for {}", devices.join(", "));
        }
        if self.drivers.is_empty() {
            out += "  none, because the board file has no devices\n";
        }
        out += "\nOptional code\n";
        for e in &self.extras {
            let _ = match (&e.found[..], &e.asked_by[..]) {
                ([], []) => writeln!(out, "  {:<8} left out, nothing asks for it", e.name),
                ([], by) => writeln!(
                    out,
                    "  {:<8} left out, although {} asks for it",
                    e.name,
                    by.join(", ")
                ),
                (found, []) => writeln!(
                    out,
                    "  {:<8} COMPILED FOR THE PROGRAM, but nothing asks for it: {}",
                    e.name,
                    found.join(", ")
                ),
                (found, by) => writeln!(
                    out,
                    "  {:<8} {}, asked for by {}",
                    e.name,
                    found.join(", "),
                    by.join(", ")
                ),
            };
        }
        if !dropped.is_empty() {
            let names: Vec<_> = dropped.iter().map(|p| p.package.name.as_str()).collect();
            let _ = writeln!(
                out,
                "  Compiled, but the linker kept nothing of them: {}",
                names.join(", ")
            );
        }
        if let Some(shell) = &self.shell {
            let _ = writeln!(
                out,
                "\nShell\n  {}\n  built-in commands: {}, beside those of the program",
                release_shell::text(Some(shell.kind)).unwrap_or_default(),
                shell.groups().collect::<Vec<_>>().join(" and ")
            );
        }
        out.trim_end().into()
    }
}

/// Of the radio, ADC, update or battery code.
pub fn extra_fields(extra: &Found) -> Fields {
    vec![
        ("name", string(extra.name)),
        ("compiled", (!extra.found.is_empty()).to_string()),
        ("found", strings(&extra.found)),
        ("asked_by", strings(&extra.asked_by)),
    ]
}

impl Usage {
    pub fn in_image(&self) -> bool {
        self.flash + self.data + self.instruction > 0
    }

    pub fn fields(&self) -> Fields {
        let used_by = self.package.used_by.iter().map(|(name, features)| {
            object(&[("name", string(name)), ("features", strings(features))])
        });
        vec![
            ("name", string(&self.package.name)),
            ("version", string(&self.package.version)),
            ("flash_bytes", self.flash.to_string()),
            ("data_ram_bytes", self.data.to_string()),
            ("instruction_ram_bytes", self.instruction.to_string()),
            ("in_image", self.in_image().to_string()),
            ("c_code", self.package.c_code.to_string()),
            ("files", strings(&self.files)),
            ("features", strings(&self.package.features)),
            ("used_by", array(used_by)),
        ]
    }

    /// For people.
    pub fn takes(&self) -> String {
        format!(
            "{} bytes of flash, {} of data RAM, {} of instruction RAM",
            self.flash, self.data, self.instruction
        )
    }

    fn why(&self) -> String {
        let users = &self.package.used_by;
        let users: Vec<_> = users.iter().map(|(name, _)| name.as_str()).collect();
        match (users.is_empty(), self.package.version.is_empty()) {
            (false, _) if self.package.features.is_empty() => format!("for {}", users.join(", ")),
            (false, _) => format!(
                "for {}, with {}",
                users.join(", "),
                self.package.features.join(", ")
            ),
            (true, true) => "Rust's own library".into(),
            (true, false) => "the project".into(),
        }
    }
}

/// Names of generic functions can fill many lines. JSON has all of it.
fn short(name: &str) -> String {
    const MOST: usize = 90;
    if name.chars().count() <= MOST {
        return name.into();
    }
    name.chars().take(MOST - 3).chain("...".chars()).collect()
}

/// Adds up each package, and what belongs to none.
fn usage(program: &Program, packages: Vec<Package>) -> (Vec<Usage>, usize) {
    let mut found: Vec<Usage> = packages
        .into_iter()
        .map(|package| Usage {
            package,
            ..Usage::default()
        })
        .collect();
    let mut places: HashMap<String, usize> = HashMap::new();
    for (i, usage) in found.iter().enumerate() {
        // Two versions of a package look the same in a program, so both count for the first.
        for name in &usage.package.crate_names {
            places.entry(name.clone()).or_insert(i);
        }
    }
    let mut add = |name: &str, file: &str, flash: usize, data: usize, instruction: usize| {
        let i = *places.entry(name.to_owned()).or_insert_with(|| {
            let package = Package {
                name: name.replace('_', "-"),
                ..Package::default()
            };
            found.push(Usage {
                package,
                ..Usage::default()
            });
            found.len() - 1
        });
        found[i].flash += flash;
        found[i].data += data;
        found[i].instruction += instruction;
        if !file.is_empty() && !found[i].files.iter().any(|f| f == file) {
            found[i].files.push(file.into());
        }
    };
    let in_flash = program.sections.iter().filter(|s| s.in_flash);
    let mut unnamed: usize = in_flash.map(|s| s.size).sum();
    for code in &program.code {
        let Some((name, file)) = &code.from else {
            continue;
        };
        let in_memory = region(program, program.sections[code.section].start).is_some();
        let instruction = if in_memory { code.size } else { 0 };
        add(name, file, code.size, 0, instruction);
        unnamed -= code.size;
    }
    for symbol in program.symbols.iter().filter(|s| s.kind != Kind::Code) {
        let Some(name) = crate_of(&symbol.name) else {
            continue;
        };
        let flash = if symbol.in_flash { symbol.size } else { 0 };
        let place = place(program, symbol);
        let is_data = place == REGIONS[0].1 || place == REGIONS[1].1;
        let data = if is_data { symbol.size } else { 0 };
        add(name, "", flash, data, 0);
        unnamed -= flash;
    }
    for usage in &mut found {
        usage.files.sort();
    }
    found.sort_by(|a, b| {
        let key = |u: &Usage| std::cmp::Reverse((u.flash, u.data));
        (key(a), &a.package.name).cmp(&(key(b), &b.package.name))
    });
    (found, unnamed)
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::program::{Code, Region, Section};

    fn section(name: &str, start: usize, size: usize, in_flash: bool, is_code: bool) -> Section {
        Section {
            name: name.into(),
            start,
            size,
            in_flash,
            is_code,
        }
    }

    /// `free` is what the main stack gets on top of its least size, or misses.
    fn report(image: usize, upper: usize, free: isize) -> Report {
        let region = |name: &str, start, size| Region {
            name: name.into(),
            start,
            size,
        };
        let symbol = |name: &str, start, size, kind, in_flash| Symbol {
            name: name.into(),
            start,
            size,
            kind,
            in_flash,
        };
        let code = |section, name: &str, size| Code {
            section,
            from: Some((name.into(), "lib.rs".into())),
            size,
        };
        let bss = (128 * 1024 - 8192_isize - free) as usize;
        let program = Program {
            sections: vec![
                section(".iram", 0x4008_0400, 300, true, true),
                section(".bss", 0x3FFC_0000, bss, false, false),
                section(".upper", 0x3FFE_8000, upper, false, false),
                section(".rodata", 0x3F40_0020, 200, true, false),
                section(".text", 0x400D_0020, 1000, true, true),
            ],
            symbols: vec![
                symbol("device::STACK", 0x3FFC_0000, 4096, Kind::Stack, false),
                symbol("device::X_HEAP", 0x3FFE_8000, 1000, Kind::Heap, false),
                symbol("device::TABLE", 0x3F40_0020, 150, Kind::Constant, true),
            ],
            regions: vec![
                region("main_data", 0x3FFC_0000, 128 * 1024),
                region("upper", 0x3FFE_8000, 96 * 1024),
                region("iram", 0x4008_0400, 127 * 1024),
            ],
            stack_least: 8192,
            kept: 0,
            code: vec![
                code(0, "auris_kernel", 250),
                code(4, "auris_kernel", 500),
                code(4, "core", 400),
                // The library of the project, beside its program.
                code(4, "logic", 30),
            ],
        };
        let package = |name: &str, used_by: &[&str]| Package {
            name: name.into(),
            version: "1.0.0".into(),
            crate_names: vec![name.replace('-', "_")],
            used_by: used_by.iter().map(|u| ((*u).into(), Vec::new())).collect(),
            ..Package::default()
        };
        let mut device = package("device", &[]);
        device.crate_names.insert(0, "logic".into());
        let mut idle = package("idle", &["device"]);
        idle.c_code = true;
        let packages = vec![device, package("auris-kernel", &["device"]), idle];
        let board = Board {
            buses: Vec::new(),
            devices: Vec::new(),
            clock: None,
            power: None,
            sleep: None,
        };
        let sizes = vec![Budget {
            name: "program".into(),
            bytes: image,
            limit: 704 * 1024,
        }];
        Report::new(&program, packages, "device", &board, sizes, "[]".into())
    }

    fn over(report: &Report) -> Vec<(&str, usize)> {
        let budgets = report.budgets.iter();
        budgets
            .filter_map(|b| Some((b.name.as_str(), b.over()?)))
            .collect()
    }

    #[test]
    fn every_budget_can_be_full_but_not_more() {
        assert_eq!(over(&report(704 * 1024, 96 * 1024, 0)), []);
        assert_eq!(over(&report(704 * 1024 + 1, 0, 100)), [("program", 1)]);
        assert_eq!(
            over(&report(2000, 96 * 1024 + 4, 0)),
            [("upper data RAM", 4)]
        );
        // Both together have room, but the main region does not.
        assert_eq!(over(&report(2000, 1000, -4)), [("main data RAM", 4)]);
    }

    #[test]
    fn every_byte_is_counted_once() {
        let json: Value = serde_json::from_str(&report(2000, 1000, 100).json()).unwrap();
        assert_eq!(json["padding_bytes"], 500);
        assert_eq!(json["main_stack_bytes"], 8292);
        let main = &json["memory"][0];
        assert_eq!(main["stack_bytes"], 4096);
        assert_eq!(main["heap_bytes"], 0);
        assert_eq!(json["memory"][1]["heap_bytes"], 1000);
        let packages = json["packages"].as_array().unwrap();
        let seen: Vec<_> = packages
            .iter()
            .map(|p| {
                let number = |key: &str| p[key].as_u64().unwrap();
                let name = p["name"].as_str().unwrap();
                let instruction = number("instruction_ram_bytes");
                (
                    name,
                    number("flash_bytes"),
                    number("data_ram_bytes"),
                    instruction,
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                ("auris-kernel", 750, 0, 250),
                ("core", 400, 0, 0),
                ("device", 180, 5096, 0),
                ("idle", 0, 0, 0),
            ]
        );
        let in_packages: u64 = seen.iter().map(|p| p.1).sum();
        assert_eq!(json["unnamed_flash_bytes"], 1500 - in_packages);
    }

    /// Programs read these names. A change needs a new `SCHEMA` and a line in
    /// docs/build-report.md.
    #[test]
    fn the_json_keeps_its_fields() {
        let json: Value = serde_json::from_str(&report(2000, 0, 0).json()).unwrap();
        let keys = |value: &Value| {
            let keys: Vec<_> = value.as_object().unwrap().keys().cloned().collect();
            keys.join(" ")
        };
        assert_eq!(json["schema"], 1);
        for (value, expected) in [
            (
                &json,
                "budgets drivers largest_in_flash largest_in_memory main_stack_bytes memory optional_code packages padding_bytes schema shell stacks tools unnamed_flash_bytes",
            ),
            (&json["budgets"][0], "bytes limit_bytes name ok"),
            (
                &json["memory"][0],
                "heap_bytes name size_bytes stack_bytes used_bytes",
            ),
            (&json["stacks"][0], "bytes name place"),
            (
                &json["packages"][0],
                "c_code data_ram_bytes features files flash_bytes in_image instruction_ram_bytes name used_by version",
            ),
            (&json["packages"][0]["used_by"][0], "features name"),
            (&json["optional_code"][0], "asked_by compiled found name"),
        ] {
            assert_eq!(keys(value), expected);
        }
        let documented = include_str!("../../../docs/build-report.md");
        for key in keys(&json).split(' ') {
            assert!(documented.contains(&format!("`{key}`")), "{key}");
        }
    }

    #[test]
    fn the_memory_alone_has_every_package_that_takes_some() {
        let text = report(2000, 1000, 100).memory_text();
        let (_, packages) = text.split_once("Packages in memory").unwrap();
        let rows = packages.lines().skip(1);
        let names: Vec<_> = rows.filter_map(|l| l.split_whitespace().next()).collect();
        assert_eq!(names, ["device", "auris-kernel"], "{text}");
    }

    #[test]
    fn the_text_says_what_is_over_and_what_is_left_out() {
        let text = report(704 * 1024 + 1, 0, 0).text();
        assert!(text.contains("1 OVER"), "{text}");
        assert!(
            text.contains("radio    left out, nothing asks for it"),
            "{text}"
        );
        assert!(text.contains("kept nothing of them: idle"), "{text}");
        assert!(text.contains("for device"), "{text}");
        assert!(
            text.contains("C code and finished libraries\n  idle\n  C code shares the memory"),
            "{text}"
        );
    }
}
