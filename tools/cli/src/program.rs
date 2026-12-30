//! Reads a finished program: its sections, the names in it, and the source file that each piece of
//! code came from. The tools beside the linker do the reading, and this takes their text apart.

use std::collections::{BTreeMap, HashMap};

use crate::{output::Failure, toolchain::Toolchain};

#[derive(Default)]
pub struct Program {
    pub sections: Vec<Section>,
    /// Functions, constants and variables, each address once.
    pub symbols: Vec<Symbol>,
    /// Memory that the linker script describes.
    pub regions: Vec<Region>,
    /// The main stack gets what is left of the main data RAM, but at least this.
    pub stack_least: usize,
    /// Bytes that are marked with `#[auris::kept]`.
    pub kept: usize,
    /// Every piece of code.
    pub code: Vec<Code>,
}

#[derive(Debug, PartialEq)]
pub struct Section {
    pub name: String,
    pub start: usize,
    pub size: usize,
    /// Takes space in flash.
    pub in_flash: bool,
    pub is_code: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Code,
    Constant,
    Stack,
    Heap,
    Variable,
}

#[derive(Debug, PartialEq)]
pub struct Symbol {
    pub name: String,
    pub start: usize,
    pub size: usize,
    pub kind: Kind,
    /// Also takes space in flash.
    pub in_flash: bool,
}

#[derive(Debug, PartialEq)]
pub struct Region {
    /// As in the linker script.
    pub name: String,
    pub start: usize,
    pub size: usize,
}

impl Region {
    pub fn holds(&self, address: usize) -> bool {
        (self.start..self.start + self.size).contains(&address)
    }
}

/// So much code in one section from one source file.
#[derive(Debug, PartialEq)]
pub struct Code {
    pub section: usize,
    /// The crate and the file in it. `None` for assembly, closed libraries, the numbers that code
    /// keeps beside it, and gaps.
    pub from: Option<(String, String)>,
    pub size: usize,
}

/// The linker script makes a pair of names for each region: this and its size.
const REGION: &str = "_region_";
const REGION_SIZE: &str = "_size";
const STACK_LEAST: &str = "_stack_least";
const KEPT: &str = "_kept_size";

impl Program {
    pub fn read(toolchain: &Toolchain, file: &std::path::Path) -> Result<Self, Failure> {
        let mut text = String::new();
        toolchain.inspect("objdump", &["-hw"], file, "", |line| {
            text += line;
            text.push('\n');
        })?;
        let sections = sections(&text);

        let mut debug = Debug::default();
        toolchain.inspect("objdump", &["--dwarf=info"], file, "", |line| {
            debug.line(line);
        })?;
        debug.end_entry();

        text.clear();
        toolchain.inspect("nm", &["-SC"], file, "", |line| {
            text += line;
            text.push('\n');
        })?;
        let regions = regions(&text);
        let value = |wanted| {
            let mut names = text.lines().filter_map(name_line);
            names.find(|(.., name)| *name == wanted)
        };
        let (stack_least, kept) = (value(STACK_LEAST), value(KEPT));
        let symbols = symbols(&text, &sections, &debug.stacks());

        let mut code = Vec::new();
        for (section, s) in sections.iter().enumerate().filter(|(_, s)| s.is_code) {
            let mut files: HashMap<String, usize> = HashMap::new();
            let addresses: String = (s.start..s.start + s.size)
                .map(|address| format!("{address:x}\n"))
                .collect();
            let mut address = s.start;
            let mut others: HashMap<&str, usize> = HashMap::new();
            // One line for each address, so for each byte.
            toolchain.inspect("addr2line", &[], file, &addresses, |line| {
                let file = line.rsplit_once(':').map_or(line, |(file, _)| file);
                address += 1;
                // Such as data that a program puts into the instruction RAM.
                if file == "??"
                    && let Some(name) = symbol_at(&symbols, address - 1).and_then(crate_of)
                {
                    *others.entry(name).or_default() += 1;
                    return;
                }
                match files.get_mut(file) {
                    Some(size) => *size += 1,
                    None => drop(files.insert(file.into(), 1)),
                }
            })?;
            let mut sizes = BTreeMap::new();
            for (name, size) in others {
                sizes.insert(Some((name.to_owned(), String::new())), size);
            }
            for (file, size) in files {
                *sizes.entry(debug.source(&file)).or_insert(0) += size;
            }
            code.extend(sizes.into_iter().map(|(from, size)| Code {
                section,
                from,
                size,
            }));
        }
        let program = Self {
            sections,
            symbols,
            regions,
            stack_least: stack_least.map_or(0, |(value, ..)| value),
            kept: kept.map_or(0, |(value, ..)| value),
            code,
        };
        if program.regions.is_empty() || program.code.iter().all(|c| c.from.is_none()) {
            return Err(Failure::failed(format!(
                "cannot measure {}: it does not name its memory or its source files. Compare Cargo.toml and build.rs with a new project from `auris new`",
                file.display()
            )));
        }
        Ok(program)
    }
}

/// From `objdump -hw`: number, name, size, address, load address, place in the file, alignment
/// and flags.
fn sections(text: &str) -> Vec<Section> {
    let section = |line: &str| {
        let parts: Vec<_> = line.split_whitespace().collect();
        parts.first()?.parse::<u32>().ok()?;
        let has = |flag: &str| parts[7..].iter().any(|p| p.trim_end_matches(',') == flag);
        let hex = |at: usize| usize::from_str_radix(parts.get(at)?, 16).ok();
        let (size, start) = (hex(2)?, hex(3)?);
        // The ones without an address are only for tools.
        (start != 0 && size != 0).then(|| Section {
            name: parts[1].into(),
            start,
            size,
            in_flash: has("LOAD"),
            is_code: has("CODE"),
        })
    };
    text.lines().filter_map(section).collect()
}

/// A line of `nm -SC`: address, size if there is one, type and name.
fn name_line(line: &str) -> Option<(usize, usize, &str)> {
    let (address, rest) = line.split_once(' ')?;
    let address = usize::from_str_radix(address, 16).ok()?;
    let (first, name) = rest.split_once(' ')?;
    if first.len() == 1 {
        return Some((address, 0, name));
    }
    let (_, name) = name.split_once(' ')?;
    Some((address, usize::from_str_radix(first, 16).ok()?, name))
}

fn regions(names: &str) -> Vec<Region> {
    let values: HashMap<_, _> = names
        .lines()
        .filter_map(name_line)
        .filter_map(|(value, _, name)| Some((name.strip_prefix(REGION)?, value)))
        .collect();
    let mut regions: Vec<_> = values
        .iter()
        .filter_map(|(name, start)| {
            let size = *values.get(format!("{name}{REGION_SIZE}").as_str())?;
            Some(Region {
                name: (*name).into(),
                start: *start,
                size,
            })
        })
        .collect();
    regions.sort_by_key(|r| r.start);
    regions
}

fn symbols(names: &str, sections: &[Section], stacks: &[usize]) -> Vec<Symbol> {
    let mut found: BTreeMap<usize, Symbol> = BTreeMap::new();
    for (start, size, name) in names.lines().filter_map(name_line) {
        let inside = |s: &&Section| start >= s.start && start + size <= s.start + s.size;
        let Some(section) = sections.iter().find(inside).filter(|_| size > 0) else {
            continue;
        };
        // A name of the linker script takes over the size of what is at the same address.
        if found.contains_key(&start) && !name.contains("::") {
            continue;
        }
        let last = name.rsplit("::").next().unwrap_or(name);
        let kind = if section.is_code {
            Kind::Code
        } else if section.name.starts_with(".rodata") {
            // Whatever its name says, it cannot change, so it is no stack and no heap.
            Kind::Constant
        } else if stacks.contains(&start) || last.ends_with("STACK") || last.ends_with("STACKS") {
            Kind::Stack
        } else if last.ends_with("HEAP") {
            Kind::Heap
        } else {
            Kind::Variable
        };
        found.insert(
            start,
            Symbol {
                name: name.into(),
                start,
                size,
                kind,
                in_flash: section.in_flash,
            },
        );
    }
    found.into_values().collect()
}

/// The name of what is at this address. The list is in the order of addresses.
fn symbol_at(symbols: &[Symbol], address: usize) -> Option<&str> {
    let next = symbols.partition_point(|s| s.start <= address);
    let symbol = &symbols[next.checked_sub(1)?];
    (address < symbol.start + symbol.size).then_some(symbol.name.as_str())
}

/// The crate that a name belongs to, such as `auris_kernel` for
/// `<auris_kernel::sched::Core>::pick`. Names from assembly and C have none.
pub fn crate_of(name: &str) -> Option<&str> {
    paths(name).next()?.split("::").next()
}

/// Every path in a name, such as `auris_kernel::sched::Core`.
pub fn paths(name: &str) -> impl Iterator<Item = &str> {
    name.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == ':'))
        .filter(|path| path.contains("::") && !path.starts_with(':'))
}

/// What `objdump --dwarf=info` says about crates and stacks. That text is long, so only the few
/// facts of interest are kept.
#[derive(Default)]
struct Debug {
    /// Folder of the sources and name of each crate.
    crates: Vec<(String, String)>,
    /// Address and type of each variable with a fixed address.
    variables: Vec<(usize, usize)>,
    /// Types that are a `Stack` with a size.
    stacks: Vec<usize>,
    /// Array types, with the type of what they hold.
    arrays: HashMap<usize, usize>,
    entry: Entry,
}

#[derive(Default)]
struct Entry {
    tag: String,
    offset: usize,
    name: String,
    folder: String,
    of_type: Option<usize>,
    address: Option<usize>,
}

impl Debug {
    fn line(&mut self, line: &str) {
        let line = line.trim_start();
        // <1><26>: Abbrev Number: 2 (DW_TAG_namespace)
        if let Some((place, tag)) = line.split_once(">: Abbrev Number: ") {
            self.end_entry();
            let offset = place.rsplit('<').next().unwrap_or_default();
            let tag = tag.split_once("(DW_TAG_").map_or("", |(_, tag)| tag);
            self.entry.offset = usize::from_str_radix(offset, 16).unwrap_or_default();
            self.entry.tag.push_str(tag.trim_end_matches(')'));
            return;
        }
        // <c>   DW_AT_name        : (indirect string, offset: 0x4e): src/main.rs
        let Some((key, value)) = line.split_once(": ") else {
            return;
        };
        let text = || match value.split_once("): ") {
            Some((_, text)) if value.starts_with("(indirect") => slashes(text.trim()),
            _ => slashes(value.trim()),
        };
        match key.split_whitespace().nth(1) {
            Some("DW_AT_name") => self.entry.name = text(),
            Some("DW_AT_comp_dir") => self.entry.folder = text(),
            Some("DW_AT_type") => {
                let offset = value.trim().trim_start_matches("<0x").trim_end_matches('>');
                self.entry.of_type = usize::from_str_radix(offset, 16).ok();
            }
            Some("DW_AT_location") => {
                let address = value.split_once("(DW_OP_addr: ").map(|(_, rest)| rest);
                let address = address.and_then(|a| a.split(')').next());
                self.entry.address = address.and_then(|a| usize::from_str_radix(a, 16).ok());
            }
            _ => {}
        }
    }

    fn end_entry(&mut self) {
        let entry = std::mem::take(&mut self.entry);
        match (entry.tag.as_str(), entry.of_type) {
            ("compile_unit", _) => {
                // src/lib.rs/@/auris_boot.892136f5ce514fb3-cgu.0
                let Some((root, unit)) = entry.name.split_once("/@/") else {
                    return;
                };
                let is_absolute = root.starts_with('/') || root.as_bytes().get(1) == Some(&b':');
                let root = if is_absolute {
                    root.to_owned()
                } else {
                    format!("{}/{root}", entry.folder)
                };
                let folder = root.rsplit_once('/').map_or("", |(folder, _)| folder);
                let name = unit.split('.').next().unwrap_or_default();
                self.crates.push((format!("{folder}/"), name.into()));
            }
            ("variable", Some(of_type)) => {
                self.variables
                    .extend(entry.address.map(|address| (address, of_type)));
            }
            ("array_type", Some(of_type)) => drop(self.arrays.insert(entry.offset, of_type)),
            ("structure_type", _) => {
                let size = entry.name.strip_prefix("Stack<");
                let size = size.and_then(|s| s.strip_suffix('>'));
                if size.is_some_and(|s| s.parse::<usize>().is_ok()) {
                    self.stacks.push(entry.offset);
                }
            }
            _ => {}
        }
    }

    /// The addresses of all variables that are a stack or an array of them.
    fn stacks(&self) -> Vec<usize> {
        let is_stack = |mut of_type: usize| {
            while let Some(inner) = self.arrays.get(&of_type) {
                of_type = *inner;
            }
            self.stacks.contains(&of_type)
        };
        let variables = self.variables.iter();
        variables
            .filter(|(_, of_type)| is_stack(*of_type))
            .map(|(address, _)| *address)
            .collect()
    }

    /// The crate of a source file, and the file inside it.
    fn source(&self, file: &str) -> Option<(String, String)> {
        let file = slashes(file);
        // Code that belongs to no line has the name of its unit: auris_boot.892136f5ce514fb3-cgu.0
        if let Some((name, _)) = file.split_once('.').filter(|(_, r)| r.contains("-cgu.")) {
            return Some((name.into(), String::new()));
        }
        let inside = self.crates.iter().filter_map(|(folder, name)| {
            let rest = file.strip_prefix(folder.as_str())?;
            Some((folder.len(), name, rest))
        });
        match inside.max_by_key(|(length, ..)| *length) {
            Some((_, name, rest)) => Some((name.clone(), rest.into())),
            None => cargo_source(&file),
        }
    }
}

/// A package with nothing but generic code, such as a driver, has no unit of its own. Then only the
/// path is left that Cargo writes: `/cargo/deps/auris-vl53l0x-0.0.0/src/lib.rs`.
fn cargo_source(file: &str) -> Option<(String, String)> {
    let (folder, rest) = file.strip_prefix("/cargo/")?.split_once("/src/")?;
    let folder = folder.rsplit('/').next()?;
    // Such as 1.0.0-rc.1, but not 2d-1.0.0.
    let is_version = |text: &str| {
        let mut parts = text.split('.');
        parts.next().is_some_and(|p| p.parse::<u32>().is_ok()) && parts.count() >= 2
    };
    let mut dashes = folder.match_indices('-');
    let (at, _) = dashes.find(|(at, _)| is_version(&folder[at + 1..]))?;
    Some((folder[..at].replace('-', "_"), rest.into()))
}

/// A path as it looks on macOS and Linux. Windows has paths such as `C:\cargo\src/lib.rs`.
fn slashes(path: &str) -> String {
    path.replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECTIONS: &str = "
Sections:
Idx Name           Size      VMA       LMA       File off  Algn  Flags
  0 .iram.kernel   00002630  40080400  40080400  00004400  2**2  CONTENTS, ALLOC, LOAD, READONLY, CODE
  4 .bss           00003090  3ffc0a80  3ffc0a80  00003a78  2**6  ALLOC
  5 .upper         00000000  3ffe7e30  3ffe7e30  0000c07c  2**2  CONTENTS
  7 .rodata        00001cb8  3f400020  3f400020  00001020  2**2  CONTENTS, ALLOC, LOAD, READONLY, DATA
  9 .debug_loc     00074f89  00000000  00000000  0000c07c  2**0  CONTENTS, READONLY, DEBUGGING, OCTETS
";
    const NAMES: &str = "\
3ffc0000 A _region_main_data
00020000 A _region_main_data_size
3ffc0a80 00001000 B _bss_start
3ffc0a80 00001000 b device::LIFO
3ffc1a80 00000800 b auris_kernel::thread::IDLE_STACK
3ffc2280 00000100 b device::RADIO_HEAP
3ffc2380 00000004 b device::STACK_COUNT
3ffe0000 000f407c T _stack_top
40080400 000001a2 t <auris_kernel::sched::Core>::inherit
3f400020 00000010 r core::unicode::OFFSETS
3f400030 00000010 r device::NEEDS_NO_STACK
         w missing
";

    #[test]
    fn sections_and_names_are_read() {
        let sections = sections(SECTIONS);
        let seen: Vec<_> = sections
            .iter()
            .map(|s| (s.name.as_str(), s.start, s.size, s.in_flash, s.is_code))
            .collect();
        assert_eq!(
            seen,
            [
                (".iram.kernel", 0x4008_0400, 0x2630, true, true),
                (".bss", 0x3FFC_0A80, 0x3090, false, false),
                (".rodata", 0x3F40_0020, 0x1CB8, true, false),
            ]
        );
        // Its name says nothing, but its type does.
        let symbols = symbols(NAMES, &sections, &[0x3FFC_0A80]);
        let seen: Vec<_> = symbols
            .iter()
            .map(|s| (s.name.as_str(), s.size, s.kind, s.in_flash))
            .collect();
        assert_eq!(
            seen,
            [
                ("core::unicode::OFFSETS", 0x10, Kind::Constant, true),
                ("device::NEEDS_NO_STACK", 0x10, Kind::Constant, true),
                ("device::LIFO", 0x1000, Kind::Stack, false),
                (
                    "auris_kernel::thread::IDLE_STACK",
                    0x800,
                    Kind::Stack,
                    false
                ),
                ("device::RADIO_HEAP", 0x100, Kind::Heap, false),
                ("device::STACK_COUNT", 4, Kind::Variable, false),
                (
                    "<auris_kernel::sched::Core>::inherit",
                    0x1A2,
                    Kind::Code,
                    true
                ),
            ]
        );
        assert_eq!(symbol_at(&symbols, 0x3FFC_1A7F), Some("device::LIFO"));
        assert_eq!(symbol_at(&symbols, 0x3FFC_2384), None);
        let [region] = &regions(NAMES)[..] else {
            panic!("not one region")
        };
        assert_eq!(
            (region.name.as_str(), region.size),
            ("main_data", 128 * 1024)
        );
        assert!(region.holds(0x3FFD_FFFF) && !region.holds(0x3FFE_0000));
    }

    #[test]
    fn crates_and_stacks_come_from_the_debug_information() {
        let text = "
 <0><b>: Abbrev Number: 1 (DW_TAG_compile_unit)
    <12>   DW_AT_name        : (indirect string, offset: 0x4e): src/main.rs/@/device.f1a120e2c2af3c98-cgu.0
    <1a>   DW_AT_comp_dir    : (indirect string, offset: 0x7a): .
 <1><26>: Abbrev Number: 9 (DW_TAG_variable)
    <27>   DW_AT_name        : LIFO
    <2b>   DW_AT_type        : <0x40>
    <2f>   DW_AT_location    : 5 byte block: 3 80 a c0 3f \t(DW_OP_addr: 3ffc0a80)
 <1><30>: Abbrev Number: 9 (DW_TAG_variable)
    <31>   DW_AT_type        : <0x50>
    <32>   DW_AT_location    : 5 byte block: 3 80 1a c0 3f \t(DW_OP_addr: 3ffc1a80)
 <1><40>: Abbrev Number: 6 (DW_TAG_array_type)
    <41>   DW_AT_type        : <0x48>
 <1><48>: Abbrev Number: 6 (DW_TAG_structure_type)
    <49>   DW_AT_name        : (indirect string, offset: 0x1e74b): Stack<4096>
 <1><50>: Abbrev Number: 6 (DW_TAG_structure_type)
    <51>   DW_AT_name        : (indirect string, offset: 0x1e74b): Stack<u32>
 <0><60>: Abbrev Number: 1 (DW_TAG_compile_unit)
    <61>   DW_AT_name        : (indirect string, offset: 0x365): /cargo/deps/chip-0.0.0/src/lib.rs/@/chip.9d9cbd250a2046ee-cgu.0
    <62>   DW_AT_comp_dir    : (indirect string, offset: 0x3c3): /cargo/deps/chip-0.0.0
 <0><70>: Abbrev Number: 1 (DW_TAG_compile_unit)
    <71>   DW_AT_name        : (indirect string, offset: 0x365): C:\\cargo\\boot\\src\\lib.rs/@/boot.9d9cbd250a2046ee-cgu.0
    <72>   DW_AT_comp_dir    : (indirect string, offset: 0x3c3): C:\\cargo\\boot
";
        let mut debug = Debug::default();
        text.lines().for_each(|line| debug.line(line));
        debug.end_entry();
        assert_eq!(debug.stacks(), [0x3FFC_0A80]);
        for (file, expected) in [
            ("./src/main.rs", Some(("device", "main.rs"))),
            (
                "/cargo/deps/chip-0.0.0/src/adc/registers.rs",
                Some(("chip", "adc/registers.rs")),
            ),
            ("chip.9d9cbd250a2046ee-cgu.0", Some(("chip", ""))),
            // These have no unit.
            (
                "/cargo/registry/25cdd57f/two-2d-1.0.0-rc.1/src/i2c.rs",
                Some(("two_2d", "i2c.rs")),
            ),
            ("/cargo/deps/chip/src/lib.rs", None),
            ("/elsewhere/chip-0.0.0/src/lib.rs", None),
            (r"C:\cargo\boot\src/a.rs", Some(("boot", "a.rs"))),
            ("??", None),
        ] {
            let expected = expected.map(|(a, b)| (a.to_owned(), b.to_owned()));
            assert_eq!(debug.source(file), expected, "{file}");
        }
    }

    #[test]
    fn a_name_tells_its_crate() {
        for (name, expected) in [
            ("device::STACK", Some("device")),
            (
                "<&auris_a::Fault as core::fmt::Display>::fmt",
                Some("auris_a"),
            ),
            ("<u64 as core::fmt::Display>::fmt", Some("core")),
            ("auris_interrupt_1", None),
        ] {
            assert_eq!(crate_of(name), expected, "{name}");
        }
    }
}
