//! `auris marketplace`: the package repositories that a person has added. Each one is a Git repository
//! of plain files that is also a Cargo registry, and owns the package names with its prefix. `auris
//! add`, `publish` and `build` take what they know about them from here. The reasons are in
//! proposals/marketplace.md.

use std::{
    collections::HashSet,
    fs, io,
    path::{Component, Path, PathBuf},
};

use sha2::{Digest, Sha256};
use toml_edit::{DocumentMut, Item};

use crate::{
    commands::Options,
    device_crate,
    output::{Failure, array, object, print_error, string},
    prompt,
    publish::{self, Checkout, plain, visible},
    toolchain,
};

/// The official one. Auris knows it without `add`.
pub const OFFICIAL: &str = "knoxpo/auris-packages";
const OFFICIAL_PREFIX: &str = "auris-";
/// What a marketplace says about itself, in its repository.
const VALUES: &str = "marketplace.toml";
/// The list of the added ones, in the Auris home.
const LIST: &str = "marketplaces.toml";
/// The crates that Auris itself brings from crates.io. No prefix may start the name of one. A test
/// compares this list with the repository.
#[rustfmt::skip]
const BROUGHT: &[&str] = &[
    "aes", "base16ct", "block-buffer", "bt-hci", "btuuid", "byteorder", "cfg-if", "cipher", "cmac", "const-oid",
    "convert-case", "cordyceps", "cpufeatures", "critical-section", "crypto-bigint", "crypto-common", "darling",
    "darling-core", "darling-macro", "dbl", "der", "digest", "document-features", "ecdsa", "elliptic-curve",
    "embassy-executor", "embassy-executor-macros", "embassy-executor-timer-queue", "embassy-futures",
    "embassy-sync", "embassy-time", "embassy-time-driver", "embassy-time-queue-utils", "embedded-hal",
    "embedded-hal-async", "embedded-io", "embedded-io-async", "equivalent", "esp-wifi-sys-esp32", "ff", "fnv",
    "futures", "futures-channel", "futures-core", "futures-intrusive", "futures-io", "futures-sink", "futures-task",
    "futures-util", "generator", "generic-array", "group", "hash32", "hashbrown", "heapless", "hkdf", "hmac",
    "hybrid-array", "ident-case", "indexmap", "inout", "lazy-static", "libc", "litrs", "lock-api", "log", "loom",
    "matchers", "nb", "nu-ansi-term", "once-cell", "p256", "pin-project-lite", "portable-atomic", "ppv-lite86",
    "primeorder", "proc-macro2", "quote", "rand", "rand-chacha", "rand-core", "regex-automata", "regex-syntax",
    "rfc6979", "scoped-tls", "scopeguard", "sec1", "sha2", "sharded-slab", "signature", "smallvec",
    "stable-deref-trait", "static-cell", "strsim", "subtle", "syn", "thread-local", "toml-datetime", "toml-edit",
    "toml-parser", "tracing", "tracing-attributes", "tracing-core", "tracing-log", "tracing-subscriber",
    "trouble-host", "trouble-host-macros", "typenum", "unicode-ident", "unicode-segmentation", "uuid",
    "version-check", "void", "windows-link", "windows-sys", "winnow", "zerocopy", "zeroize",
];

/// What `marketplace.toml` says.
#[derive(Clone, PartialEq)]
struct Values {
    prefix: String,
    address: String,
    private: bool,
}

pub struct Market {
    /// `owner/repo` in small letters.
    pub id: String,
    /// With the `-` at its end.
    pub prefix: String,
    pub address: String,
    pub private: bool,
    /// The person has added it, so there is a clone. The official one is there without that.
    pub added: bool,
}

impl Market {
    /// What `publish` in Cargo.toml and `--registry` call it: the prefix without its `-`.
    pub fn name(&self) -> &str {
        self.prefix.trim_end_matches('-')
    }

    /// Whether `source`, as Cargo writes it, is this marketplace.
    pub fn is_source(&self, source: &str) -> bool {
        source == self.address || source.strip_prefix("registry+") == Some(&self.address)
    }

    /// The variable that tells Cargo the address of its name.
    pub fn variable(&self) -> String {
        let name = self.name().to_uppercase().replace('-', "_");
        format!("CARGO_REGISTRIES_{name}_INDEX")
    }

    pub fn folder(&self) -> Result<PathBuf, Failure> {
        clone_folder(&self.id)
    }

    /// Brings the clone up to date, and stops if the marketplace says something else than when it was
    /// added.
    pub fn pull(&self) -> Result<(), Failure> {
        let checkout = Checkout::find(self.folder()?)?;
        match checkout.pull() {
            Err(failure) if is_offline(failure.message()) => print_error(&format!(
                "{} could not be reached, so what this computer knows of it can be old.",
                self.id
            )),
            pulled => {
                pulled?;
            }
        }
        let now = read_values(checkout.folder())?;
        let before = Values {
            prefix: self.prefix.clone(),
            address: self.address.clone(),
            private: self.private,
        };
        if now == before {
            return Ok(());
        }
        Err(Failure::failed(format!(
            "{} has another prefix, address or `private` in {VALUES} than when you added it. If that is right, run `auris marketplace remove {}` and add it again, which shows the values",
            self.id, self.id
        )))
    }
}

/// What Git says if the network is not there. Anything else stops the command.
fn is_offline(said: &str) -> bool {
    [
        "Could not resolve host",
        "Could not resolve hostname",
        "Couldn't connect to server",
        "Failed to connect to",
        "Network is unreachable",
        "Connection timed out",
        "Operation timed out",
        "Connection refused",
    ]
    .iter()
    .any(|words| said.contains(words))
}

/// The official one first, and then the added ones.
pub struct Markets(pub Vec<Market>);

impl Markets {
    pub fn load() -> Result<Self, Failure> {
        let mut all = vec![Market {
            id: OFFICIAL.into(),
            prefix: OFFICIAL_PREFIX.into(),
            address: device_crate::INDEX.into(),
            private: false,
            added: false,
        }];
        let file = list_file()?;
        let list = read_toml(&file)?;
        let entries = list.get("marketplace").and_then(Item::as_array_of_tables);
        for entry in entries.into_iter().flatten() {
            let text = |key| entry.get(key).and_then(Item::as_str).unwrap_or_default();
            let id = text("name").to_owned();
            if id == OFFICIAL {
                all[0].added = true;
                all[0].private = entry.get("private").and_then(Item::as_bool) == Some(true);
                continue;
            }
            let wrong = || {
                Failure::failed(format!(
                    "{} has a wrong entry. Take it out, and add the marketplace again",
                    file.display()
                ))
            };
            let market = Market {
                prefix: text("prefix").to_owned(),
                address: text("address").to_owned(),
                private: entry.get("private").and_then(Item::as_bool) == Some(true),
                added: true,
                id,
            };
            if parse_id(&market.id).ok().as_ref() != Some(&market.id)
                || !is_prefix(&market.prefix)
                || !is_address(&market.address)
            {
                return Err(wrong());
            }
            all.push(market);
        }
        Ok(Self(all))
    }

    /// The one that owns this name.
    pub fn owner_of(&self, name: &str) -> Option<&Market> {
        let name = plain(name);
        self.0.iter().find(|m| name.starts_with(&m.prefix))
    }

    pub fn named(&self, name: &str) -> Option<&Market> {
        self.0.iter().find(|m| m.name() == name)
    }

    pub fn of_source(&self, source: &str) -> Option<&Market> {
        self.0.iter().find(|m| m.is_source(source))
    }

    /// The settings of a project can put another source behind an address, and keep the address in
    /// Cargo.lock. So a project of somebody else must not do that with a marketplace.
    /// `of_marketplace` says that the package to add comes from one: then `paths` must not be there
    /// either, which puts a folder in the place of a package and leaves the address in Cargo.lock.
    pub fn check_project_settings(
        &self,
        project: &Path,
        of_marketplace: bool,
    ) -> Result<(), Failure> {
        let own = toolchain::cargo_home()?.canonicalize().ok();
        let mut open = Vec::new();
        for folder in project.ancestors() {
            let settings = folder.join(".cargo");
            if settings.canonicalize().ok() != own {
                open.extend(["config", "config.toml"].map(|name| settings.join(name)));
            }
        }
        let mut seen = HashSet::new();
        while let Some(file) = open.pop() {
            if !file.canonicalize().is_ok_and(|real| seen.insert(real)) {
                continue;
            }
            let Ok(text) = fs::read_to_string(&file) else {
                continue;
            };
            // Cargo says what is wrong with a file that cannot be read.
            let Ok(text) = text.parse::<DocumentMut>() else {
                continue;
            };
            // Cargo reads these too, from the folder of the file that names them.
            let folder = file.parent().unwrap_or(project);
            for other in included(&text) {
                let other = folder.join(other);
                open.push(without_dots(&other));
                open.push(other);
            }
            if of_marketplace && text.contains_key("paths") {
                return Err(Failure::failed(format!(
                    "{} has a line paths, which puts a folder in the place of a package, so the package could be from anybody. Nothing was added",
                    visible(&file.display().to_string())
                )));
            }
            // Only Auris writes such a table, and only into the settings of the person.
            let sources = text.get("source").and_then(Item::as_table_like);
            let ours = sources.is_some_and(|s| s.iter().any(|(n, _)| n.starts_with(TABLE)));
            let market = self.0.iter().find(|m| has_source_for(&text, &m.address));
            let what = match market {
                Some(market) => format!("the address of {}", market.id),
                None if ours => "an added marketplace".into(),
                None => continue,
            };
            return Err(Failure::failed(format!(
                "{} puts another source in the place of {what}, so the packages could be from anybody. Nothing was added",
                visible(&file.display().to_string())
            )));
        }
        Ok(())
    }
}

/// The files that a settings file of Cargo takes in: one, or a list, each a path or a table with it.
fn included(settings: &DocumentMut) -> Vec<String> {
    fn path(value: &toml_edit::Value) -> Option<&str> {
        let table = value.as_inline_table();
        value.as_str().or_else(|| table?.get("path")?.as_str())
    }
    let Some(include) = settings.get("include") else {
        return Vec::new();
    };
    let found: Vec<_> = match include {
        Item::Value(toml_edit::Value::Array(list)) => list.iter().filter_map(path).collect(),
        Item::Value(value) => path(value).into_iter().collect(),
        Item::ArrayOfTables(tables) => tables
            .iter()
            .filter_map(|t| t.get("path")?.as_str())
            .collect(),
        other => other
            .get("path")
            .and_then(Item::as_str)
            .into_iter()
            .collect(),
    };
    found.into_iter().map(str::to_owned).collect()
}

/// The path with its `.` and `..` taken out by the words alone, which can differ behind a link.
fn without_dots(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                plain.pop();
            }
            part => plain.push(part),
        }
    }
    plain
}

fn list_file() -> Result<PathBuf, Failure> {
    Ok(toolchain::auris_home()?.join(LIST))
}

fn clone_folder(id: &str) -> Result<PathBuf, Failure> {
    Ok(toolchain::auris_home()?.join("marketplaces").join(id))
}

fn read_toml(file: &Path) -> Result<DocumentMut, Failure> {
    let text = match fs::read_to_string(file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        read => {
            read.map_err(|e| Failure::failed(format!("cannot read {}: {e}", file.display())))?
        }
    };
    // The message shows lines of the file, which can be from somebody else.
    text.parse().map_err(|e: toml_edit::TomlError| {
        let said: Vec<_> = e.to_string().lines().map(visible).collect();
        Failure::failed(format!(
            "cannot read {}: {}",
            file.display(),
            said.join("\n")
        ))
    })
}

/// Never leaves half a file behind.
fn write_list(markets: &[&Market]) -> Result<(), Failure> {
    let file = list_file()?;
    let text: String = markets
        .iter()
        .map(|m| {
            format!(
                "[[marketplace]]\nname = {}\nprefix = {}\naddress = {}\nprivate = {}\n",
                string(&m.id),
                string(&m.prefix),
                string(&m.address),
                m.private
            )
        })
        .collect();
    let new = file.with_extension("new");
    fs::write(&new, text)
        .and_then(|()| fs::rename(&new, &file))
        .map_err(|e| Failure::failed(format!("cannot write {}: {e}", file.display())))
}

/// `owner/repo` in small letters, or why it is none.
fn parse_id(word: &str) -> Result<String, Failure> {
    let is_part = |part: &str| {
        !["", ".", ".."].contains(&part)
            && !part.starts_with('-')
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    match word.split_once('/') {
        Some((owner, repo)) if is_part(owner) && is_part(repo) => Ok(word.to_lowercase()),
        _ => Err(Failure::usage(format!(
            "{} is no marketplace. Write owner/repo of a repository on GitHub, such as acme/auris-packages",
            visible(word)
        ))),
    }
}

/// Small letters, digits and -, from a letter to a -.
fn is_prefix(prefix: &str) -> bool {
    prefix.starts_with(|c: char| c.is_ascii_lowercase())
        && prefix.ends_with('-')
        && !prefix.ends_with("--")
        && prefix
            .chars()
            .all(|c| matches!(c, 'a'..='z' | '0'..='9' | '-'))
}

/// The host and the path of an address of a sparse registry over https. It is written in one plain way,
/// so that two addresses can be compared, and none can hide where it leads.
fn address_parts(address: &str) -> Option<(&str, &str)> {
    let (host, path) = address.strip_prefix("sparse+https://")?.split_once('/')?;
    let (name, port) = host.split_once(':').unwrap_or((host, "1"));
    let is_name = !name.is_empty()
        && !name.ends_with('.')
        && name
            .chars()
            .all(|c| matches!(c, 'a'..='z' | '0'..='9' | '-' | '.'));
    let is_port = !port.is_empty() && port != "443" && port.chars().all(|c| c.is_ascii_digit());
    let is_path = (path.is_empty() || path.ends_with('/'))
        && path
            .split_terminator('/')
            .all(|part| !["", ".", ".."].contains(&part))
        && path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._~-/".contains(c));
    (is_name && is_port && is_path).then_some((host, path))
}

fn is_address(address: &str) -> bool {
    address_parts(address).is_some()
}

fn is_crates_io(address: &str) -> bool {
    address_parts(address).is_some_and(|(host, path)| {
        let host = host.split(':').next().unwrap_or(host);
        host == "crates.io"
            || host.ends_with(".crates.io")
            || (host == "github.com"
                && path.to_lowercase().starts_with("rust-lang/crates.io-index"))
    })
}

fn read_values(folder: &Path) -> Result<Values, Failure> {
    let file = folder.join(VALUES);
    if file.is_symlink() || !file.is_file() {
        return Err(Failure::failed(format!(
            "there is no file {VALUES} in the repository, so it is no marketplace"
        )));
    }
    let text = read_toml(&file)?;
    let value = |key: &str| {
        let value = text.get(key).and_then(Item::as_str);
        value
            .map(str::to_owned)
            .ok_or_else(|| Failure::failed(format!("{VALUES} has no line {key} = \"...\"")))
    };
    let private = match text.get("private") {
        None => false,
        Some(item) => item.as_bool().ok_or_else(|| {
            Failure::failed(format!("private in {VALUES} has to be true or false"))
        })?,
    };
    Ok(Values {
        prefix: value("prefix")?,
        address: value("address")?,
        private,
    })
}

/// Why this marketplace must not be added.
fn check_values(id: &str, values: &Values, markets: &Markets) -> Result<(), Failure> {
    let Values {
        prefix, address, ..
    } = values;
    let refuse = |why: String| Err(Failure::failed(format!("{id} is not added: {why}")));
    if !is_address(address) {
        return refuse(format!(
            "its address {} has to be such as sparse+https://example.com/index/, with https, a host in small letters and a / at the end",
            visible(address)
        ));
    }
    if is_crates_io(address) {
        return refuse(format!("its address {address} is that of crates.io"));
    }
    if id == OFFICIAL {
        return match prefix == OFFICIAL_PREFIX && address == device_crate::INDEX {
            true => Ok(()),
            false => refuse(format!(
                "the official marketplace has the prefix {OFFICIAL_PREFIX} and the address {}, and this one says something else. Update Auris",
                device_crate::INDEX
            )),
        };
    }
    if address.eq_ignore_ascii_case(device_crate::INDEX) {
        return refuse(format!("its address {address} is that of {OFFICIAL}"));
    }
    if !is_prefix(prefix) {
        return refuse(format!(
            "its prefix {} has to be small letters, digits and -, ending in -, such as acme-",
            visible(prefix)
        ));
    }
    if prefix.starts_with(OFFICIAL_PREFIX) {
        return refuse(format!(
            "the prefix {OFFICIAL_PREFIX} belongs to {OFFICIAL}"
        ));
    }
    if prefix == "crates-io-" {
        return refuse("the prefix crates-io- would look like crates.io".into());
    }
    if let Some(name) = BROUGHT.iter().find(|name| name.starts_with(prefix)) {
        return refuse(format!(
            "its prefix {prefix} starts the name of {name}, which Auris itself brings from crates.io"
        ));
    }
    if is_of_another_owner(id, address) {
        return refuse(format!(
            "its address {address} is on GitHub, and not in a repository of the owner of {id}"
        ));
    }
    for other in markets.0.iter().filter(|m| m.added) {
        if prefix.starts_with(&other.prefix) || other.prefix.starts_with(prefix) {
            return refuse(format!(
                "its prefix {prefix} and {} of {} would own the same names",
                other.prefix, other.id
            ));
        }
        if address.eq_ignore_ascii_case(&other.address) {
            return refuse(format!("{} has the same address", other.id));
        }
    }
    Ok(())
}

/// Whether the address is the raw files of the repository itself.
fn is_inside(id: &str, address: &str) -> bool {
    let start = format!("sparse+https://raw.githubusercontent.com/{id}/");
    address.to_ascii_lowercase().starts_with(&start)
}

/// Whether GitHub itself says by the address that it is not from the owner of the repository.
fn is_of_another_owner(id: &str, address: &str) -> bool {
    let Some((host, path)) = address_parts(address) else {
        return false;
    };
    let host = host.split(':').next().unwrap_or(host);
    let path = path.to_ascii_lowercase();
    let owner = id.split('/').next().unwrap_or(id);
    match host {
        "raw.githubusercontent.com" => !is_inside(id, address),
        "github.com" => !path.starts_with(&format!("{owner}/")),
        _ => host
            .strip_suffix(".github.io")
            .is_some_and(|name| name != owner),
    }
}

/// How the names of the tables of Auris in the settings of Cargo start.
const TABLE: &str = "auris-mp-";

/// The two tables that make Cargo read a private marketplace from its clone.
struct Settings {
    file: PathBuf,
    name: String,
    block: String,
}

impl Settings {
    fn new(address: &str, clone: &Path) -> Result<Self, Failure> {
        let home = toolchain::cargo_home()?;
        // Cargo takes the old name if both are there.
        let old = home.join("config");
        let file = match old.is_file() {
            true => old,
            false => home.join("config.toml"),
        };
        let hash = Sha256::digest(address.as_bytes());
        let hash: String = hash.iter().take(3).map(|b| format!("{b:02x}")).collect();
        let name = format!("{TABLE}{hash}");
        let block = format!(
            "[source.{name}]\nregistry = {}\nreplace-with = \"{name}-clone\"\n\n[source.{name}-clone]\nlocal-registry = {}\n",
            string(address),
            string(&clone.to_string_lossy())
        );
        Ok(Self { file, name, block })
    }

    /// Never overwrites a table.
    fn check(&self, address: &str) -> Result<(), Failure> {
        let text = read_toml(&self.file)?;
        let sources = text.get("source").and_then(Item::as_table_like);
        let taken = [self.name.clone(), format!("{}-clone", self.name)]
            .iter()
            .any(|name| sources.is_some_and(|s| s.contains_key(name)));
        if taken || has_source_for(&text, address) {
            return Err(Failure::failed(format!(
                "{} has a [source] table for this address already, such as a mirror. Auris does not overwrite it. Take it out first",
                self.file.display()
            )));
        }
        Ok(())
    }

    /// Never leaves half a file behind: the new one takes the place of the old one in one step.
    fn write(&self, text: &str) -> Result<(), Failure> {
        let done = match text.is_empty() && !self.file.is_symlink() {
            true => fs::remove_file(&self.file),
            false => replace(&self.file, text),
        };
        done.map_err(|e| Failure::failed(format!("cannot write {}: {e}", self.file.display())))
    }

    fn read(&self) -> Result<String, Failure> {
        match fs::read_to_string(&self.file) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
            read => read
                .map_err(|e| Failure::failed(format!("cannot read {}: {e}", self.file.display()))),
        }
    }

    fn add(&self) -> Result<(), Failure> {
        let mut text = self.read()?;
        if !text.is_empty() {
            if !text.ends_with('\n') {
                text.push('\n');
            }
            text.push('\n');
        }
        text += &self.block;
        self.write(&text)
    }

    fn remove(&self) -> Result<(), Failure> {
        let text = self.read()?;
        let exact = text.find(&self.block).filter(|start| {
            // A line that somebody has added under the last table belongs to it.
            let mut after = text[start + self.block.len()..].lines().map(str::trim);
            let next = after.find(|line| !line.is_empty() && !line.starts_with('#'));
            next.is_none_or(|line| line.starts_with('['))
        });
        let rest = match exact {
            Some(start) => {
                let before = &text[..start];
                let before = before.strip_suffix('\n').unwrap_or(before);
                format!("{before}{}", &text[start + self.block.len()..])
            }
            None => without_tables(&text, &self.name).ok_or_else(|| {
                Failure::failed(format!(
                    "Auris cannot take the tables [source.{0}] and [source.{0}-clone] out of {1} without touching what else is there. Take them out yourself, and run the command again",
                    self.name,
                    self.file.display()
                ))
            })?,
        };
        if rest == text {
            return Ok(());
        }
        self.write(&rest)
    }
}

/// Writes a file beside this one, and gives it the name of this one. A link stays a link.
fn replace(file: &Path, text: &str) -> io::Result<()> {
    let mut target = file.to_owned();
    // As many links as a system follows.
    for _ in 0..40 {
        let Ok(to) = fs::read_link(&target) else {
            break;
        };
        target = target.parent().unwrap_or(Path::new("")).join(to);
    }
    let folder = target.parent().expect("it is in a folder");
    fs::create_dir_all(folder)?;
    let new = folder.join(format!(".auris-{}.new", std::process::id()));
    let done = fs::write(&new, text)
        .and_then(|()| match fs::metadata(&target) {
            Ok(old) => fs::set_permissions(&new, old.permissions()),
            Err(_) => Ok(()),
        })
        .and_then(|()| fs::rename(&new, &target));
    if done.is_err() {
        let _ = fs::remove_file(&new);
    }
    done
}

/// The settings without the tables `[source.<name>]` and `[source.<name>-clone]`, which somebody has
/// changed. Only their first lines and the lines of Auris go, so comments stay. `None` if more would
/// have to go.
fn without_tables(text: &str, name: &str) -> Option<String> {
    let clone = format!("{name}-clone");
    let is_there = |settings: &DocumentMut| {
        let sources = settings.get("source").and_then(Item::as_table_like);
        sources.is_some_and(|s| s.contains_key(name) || s.contains_key(&clone))
    };
    let mut ours = false;
    let mut kept = String::new();
    for line in text.split_inclusive('\n') {
        let words = line.trim();
        if words.starts_with('[') {
            // However its name is written.
            ours = words
                .parse::<DocumentMut>()
                .is_ok_and(|header| is_there(&header));
            if ours {
                continue;
            }
        } else if ours && !words.is_empty() && !words.starts_with('#') {
            let key = words.split('=').next().unwrap_or_default().trim();
            if ["registry", "replace-with", "local-registry"].contains(&key) {
                continue;
            }
            return None;
        }
        kept.push_str(line);
    }
    let rest = kept.parse::<DocumentMut>().ok()?;
    (!is_there(&rest)).then_some(kept)
}

/// Whether a `[source]` table replaces or names this address.
fn has_source_for(settings: &DocumentMut, address: &str) -> bool {
    let sources = settings.get("source").and_then(Item::as_table_like);
    sources
        .into_iter()
        .flat_map(|sources| sources.iter())
        .filter_map(|(_, table)| table.get("registry")?.as_str())
        .any(|found| same_place(found) == same_place(address))
}

/// An address in one way of writing it, as far as Cargo takes others for the same. It takes out more
/// than Cargo does, which only refuses more.
fn same_place(address: &str) -> String {
    let written: Vec<u8> = address
        .bytes()
        .filter(|b| !b.is_ascii_whitespace() && !b.is_ascii_control())
        .collect();
    let mut plain = Vec::new();
    let mut rest = written.as_slice();
    while let [first, after @ ..] = rest {
        let hex = |b: &u8| char::from(*b).to_digit(16);
        let escaped = match (first, after) {
            (b'%', [high, low, ..]) => hex(high).zip(hex(low)),
            _ => None,
        };
        match escaped {
            Some((high, low)) => {
                plain.push((high * 16 + low) as u8);
                rest = &after[2..];
            }
            None => {
                plain.push(*first);
                rest = after;
            }
        }
    }
    let plain = String::from_utf8_lossy(&plain)
        .to_ascii_lowercase()
        .replace('\\', "/");
    let plain = plain.split(['?', '#']).next().unwrap_or_default();
    let (scheme, rest) = plain.split_once("://").unwrap_or(("", plain));
    let mut parts = rest.split('/');
    let host = parts.next().unwrap_or_default();
    let host = match host.rsplit_once(':') {
        Some((name, port)) if port.parse() == Ok(443u16) => name,
        _ => host,
    };
    let mut path: Vec<&str> = Vec::new();
    for part in parts {
        match part {
            "" | "." => {}
            ".." => {
                path.pop();
            }
            part => path.push(part),
        }
    }
    let path = path.join("/");
    let path = path.strip_suffix(".git").unwrap_or(&path);
    format!("{scheme}://{host}/{path}")
}

fn id_of(options: &Options) -> Result<String, Failure> {
    let word = options
        .word
        .as_deref()
        .ok_or_else(|| Failure::usage("the marketplace is missing, such as acme/auris-packages"))?;
    parse_id(word)
}

/// Whether the person says yes: at the keyboard, or with the option.
fn confirm(options: &Options, option: &str, question: &str, what: &str) -> Result<(), Failure> {
    if options.has(option) {
        return Ok(());
    }
    if !prompt::allowed() {
        return Err(Failure::usage(format!(
            "nothing was added, because {what}. {option} says yes without a question"
        )));
    }
    let answers = [
        (true, "Yes".into(), String::new()),
        (false, "No".into(), "change nothing".into()),
    ];
    if prompt::select(question, &answers, Some(false))? {
        return Ok(());
    }
    Err(Failure::failed("nothing was added"))
}

/// Returns what to print.
pub fn add(options: &Options, json: bool) -> Result<String, Failure> {
    let id = id_of(options)?;
    let markets = Markets::load()?;
    if markets.0.iter().any(|m| m.added && m.id == id) {
        return Err(Failure::failed(format!(
            "{id} is added already. `auris marketplace remove {id}` takes it out"
        )));
    }
    let folder = clone_folder(&id)?;
    if folder.exists() {
        return Err(Failure::failed(format!(
            "{} is there already, although {id} is not in the list. Look at it, and delete it yourself",
            folder.display()
        )));
    }
    let work = publish::work_folder("marketplace")?;
    let done = add_from(&id, &markets, &folder, &work, options, json);
    let _ = fs::remove_dir_all(&work);
    done
}

fn add_from(
    id: &str,
    markets: &Markets,
    folder: &Path,
    work: &Path,
    options: &Options,
    json: bool,
) -> Result<String, Failure> {
    let url = format!("https://github.com/{id}");
    let output = publish::git(work, &["clone", "--quiet", "--", &url, "clone"])?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        return Err(Failure::failed(format!(
            "cannot clone {url}. Git says:\n{}",
            said.trim()
        )));
    }
    let clone = work.join("clone");
    let values = read_values(&clone)?;
    if !clone.join("index").is_dir() {
        return Err(Failure::failed(format!(
            "there is no folder index in {id}, so it is no marketplace"
        )));
    }
    check_values(id, &values, markets)?;
    let market = Market {
        id: id.into(),
        prefix: values.prefix,
        address: values.address,
        private: values.private,
        added: true,
    };
    let settings = match market.private {
        true => {
            let settings = Settings::new(&market.address, folder)?;
            settings.check(&market.address)?;
            toolchain::check_compiler()?;
            Some(settings)
        }
        false => None,
    };

    let outside = id != OFFICIAL && !is_inside(id, &market.address);
    print_error(&format!(
        "{id} has the names {}... at {}\nIts packages can run code on this computer when they are built.\nNobody at Auris checks them. Its owner can change what it offers at any time.",
        market.prefix, market.address
    ));
    if let Some(settings) = &settings {
        print_error(&format!(
            "It is private, so Cargo has to read it from the clone. These lines go into {}:\n\n{}",
            settings.file.display(),
            settings.block
        ));
    }
    confirm(options, "--yes", "Add it?", "nobody can be asked")?;
    if outside {
        let host = address_parts(&market.address).map_or("", |(host, _)| host);
        let owner = id.split('/').next().unwrap_or(id);
        let what = format!("its address is outside the repository, at {host}");
        print_error(&format!(
            "The address is outside the repository. Auris cannot check whose {host} is."
        ));
        let question = format!("Is {host} a domain of {owner}?");
        confirm(options, "--allow-other-address", &question, &what)?;
    }

    let kept: Vec<_> = markets.0.iter().filter(|m| m.added).collect();
    let cannot = |e: io::Error| Failure::failed(format!("cannot write {}: {e}", folder.display()));
    fs::create_dir_all(folder.parent().expect("it is in a folder")).map_err(cannot)?;
    // The list comes first: whatever stops this from here on, `remove` can clean up.
    write_list(&[&kept[..], &[&market]].concat())?;
    if let Err(e) = fs::rename(&clone, folder) {
        write_list(&kept)?;
        return Err(cannot(e));
    }
    if let Some(settings) = &settings
        && let Err(failure) = settings.add().and_then(|()| check_cargo(work))
    {
        if let Err(e) = settings.remove() {
            return Err(failure.with_hint(e.message()));
        }
        write_list(&kept)?;
        remove_clone(folder);
        return Err(failure.with_hint("The settings of Cargo are as before"));
    }
    if json {
        return Ok(object(&fields(&market)));
    }
    Ok(format!(
        "Added {id}\n  names    {}...\n  clone    {}",
        market.prefix,
        folder.display()
    ))
}

/// Whether Cargo still works with its settings: it lists a package without dependencies.
fn check_cargo(work: &Path) -> Result<(), Failure> {
    let folder = work.join("check");
    let write = || {
        fs::create_dir(&folder)?;
        fs::write(folder.join("lib.rs"), "")?;
        fs::write(
            folder.join("Cargo.toml"),
            "[package]\nname = \"check\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[workspace]\n[lib]\npath = \"lib.rs\"\n",
        )
    };
    write().map_err(|e| Failure::failed(format!("cannot write to {}: {e}", folder.display())))?;
    let output = toolchain::cargo_to_look()?
        .current_dir(&folder)
        .args(["metadata", "--format-version=1", "--offline"])
        .output()
        .map_err(|e| toolchain::no_start("rustup", &e))?;
    if output.status.success() {
        return Ok(());
    }
    Err(Failure::failed(format!(
        "Cargo does not work with these lines in its settings. It says:\n{}",
        String::from_utf8_lossy(&output.stderr).trim()
    )))
}

/// Takes a clone away again.
fn remove_clone(folder: &Path) {
    let _ = fs::remove_dir_all(folder);
    remove_owner(folder);
}

/// The folder of the owner and the one above it, if they are empty now.
fn remove_owner(folder: &Path) {
    for empty in folder.ancestors().skip(1).take(2) {
        let _ = fs::remove_dir(empty);
    }
}

fn fields(market: &Market) -> Vec<(&'static str, String)> {
    vec![
        ("ok", "true".into()),
        ("name", string(&market.id)),
        ("prefix", string(&market.prefix)),
        ("address", string(&market.address)),
        ("private", market.private.to_string()),
        ("added", market.added.to_string()),
    ]
}

/// Returns what to print.
pub fn list(_: &Options, json: bool) -> Result<String, Failure> {
    let markets = Markets::load()?;
    if json {
        let rows = markets.0.iter().map(|m| object(&fields(m)[1..]));
        return Ok(object(&[
            ("ok", "true".into()),
            ("marketplaces", array(rows)),
        ]));
    }
    let rows = markets.0.iter().map(|m| {
        let mut notes = Vec::new();
        if m.id == OFFICIAL {
            notes.push("built in");
        }
        if m.added {
            notes.push("cloned");
        }
        if m.private {
            notes.push("private");
        }
        format!(
            "{}\n  names    {}...\n  address  {}\n  {}",
            m.id,
            m.prefix,
            m.address,
            notes.join(", ")
        )
    });
    Ok(rows.collect::<Vec<_>>().join("\n"))
}

/// Returns what to print.
pub fn remove(options: &Options, json: bool) -> Result<String, Failure> {
    let id = id_of(options)?;
    let markets = Markets::load()?;
    let market = markets
        .0
        .iter()
        .find(|m| m.added && m.id == id)
        .ok_or_else(|| {
            Failure::failed(match id == OFFICIAL {
                true => format!("{OFFICIAL} is built into Auris and cannot be removed"),
                false => {
                    format!("{id} is not added. `auris marketplace list` shows those that are")
                }
            })
        })?;
    let folder = market.folder()?;
    if folder.exists() && !options.has("--discard") && has_own_work(&folder)? {
        return Err(Failure::failed(format!(
            "{} has commits or changes that are not pushed, and removing it would delete them. Push them, or run the command again with --discard",
            folder.display()
        )));
    }
    if market.private {
        Settings::new(&market.address, &folder)?.remove()?;
    }
    let kept: Vec<_> = markets.0.iter().filter(|m| m.added && m.id != id).collect();
    write_list(&kept)?;
    if folder.exists() {
        fs::remove_dir_all(&folder)
            .map_err(|e| Failure::failed(format!("cannot delete {}: {e}", folder.display())))?;
        remove_owner(&folder);
    }
    if json {
        return Ok(object(&[("ok", "true".into()), ("name", string(&id))]));
    }
    let stays = match id == OFFICIAL {
        true => ". It stays built in, without a clone",
        false => "",
    };
    Ok(format!(
        "Removed {id}{stays}. Projects and their Cargo.lock stay as they are"
    ))
}

/// Whether the clone has something that the repository does not.
fn has_own_work(folder: &Path) -> Result<bool, Failure> {
    // A clone that somebody has broken has nothing that Git could bring back.
    if !folder.join(".git").is_dir() {
        return Ok(false);
    }
    for args in [
        &["status", "--porcelain"][..],
        &["log", "--branches", "--not", "--remotes", "--oneline"],
        &["stash", "list"],
    ] {
        let output = publish::git(folder, args)?;
        if !output.status.success() || !output.stdout.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    fn markets() -> Markets {
        let market = |id: &str, prefix: &str, address: &str, added| Market {
            id: id.into(),
            prefix: prefix.into(),
            address: address.into(),
            private: false,
            added,
        };
        Markets(vec![
            market(OFFICIAL, OFFICIAL_PREFIX, device_crate::INDEX, false),
            market("acme/p", "acme-", "sparse+https://example.com/index/", true),
        ])
    }

    #[test]
    fn a_marketplace_is_owner_and_repository() {
        assert_eq!(
            parse_id("Acme/Auris.packages_2").unwrap(),
            "acme/auris.packages_2"
        );
        for word in [
            "acme",
            "a/b/c",
            "/b",
            "a/",
            "../b",
            "a/..",
            "./b",
            "-a/b",
            "a/-b",
            "a b/c",
            "https://x/y",
            "a/b?c",
            "a\\/b",
        ] {
            assert!(parse_id(word).is_err(), "{word}");
        }
    }

    #[test]
    fn what_a_marketplace_says_about_itself_is_checked() {
        let own = "sparse+https://raw.githubusercontent.com/me/p/main/index/";
        let check = |id: &str, prefix: &str, address: &str| {
            let values = Values {
                prefix: prefix.into(),
                address: address.into(),
                private: false,
            };
            check_values(id, &values, &markets()).map_err(|f| f.message().to_owned())
        };
        assert_eq!(check("me/p", "me-", own), Ok(()));
        assert_eq!(check("me/p", "serde-", own), Ok(()));
        assert_eq!(check(OFFICIAL, "auris-", device_crate::INDEX), Ok(()));
        assert!(check(OFFICIAL, "knox-", device_crate::INDEX).is_err());
        for address in [
            "sparse+http://example.org/index/",
            "https://example.org/index/",
            "registry+https://example.org/index/",
            "sparse+https://example.org/index",
            "sparse+https://Example.org/index/",
            "sparse+https://user@example.org/index/",
            "sparse+https://example.org:443/index/",
            "sparse+https://example.org/a/../index/",
            "sparse+https://example.org//index/",
            "sparse+https://example.org/%69ndex/",
            "sparse+https://example.org./index/",
            "sparse+https://index.crates.io/",
            "sparse+https://crates.io/index/",
            "sparse+https://github.com/rust-lang/Crates.io-index/",
            device_crate::INDEX,
            "sparse+https://example.com/index/",
            "sparse+https://example.com/INDEX/",
        ] {
            assert!(check("me/p", "me-", address).is_err(), "{address}");
        }
        for prefix in [
            "me",
            "-",
            "Me-",
            "me_-",
            "1-",
            "me--",
            "auris-",
            "auris-x-",
            "crates-io-",
            "acme-",
            "ac-",
            "acme-x-",
            "embedded-",
            "esp-",
            "critical-",
            "embassy-",
        ] {
            let found = check("me/p", prefix, own);
            // "ac-" starts no other prefix, so it passes.
            assert_eq!(found.is_ok(), prefix == "ac-", "{prefix} {found:?}");
        }
    }

    #[test]
    fn github_says_whose_an_address_is() {
        for (address, another) in [
            ("raw.githubusercontent.com/me/p/main/index/", false),
            ("raw.githubusercontent.com/me/other/main/index/", true),
            ("raw.githubusercontent.com/acme/p/main/index/", true),
            ("raw.githubusercontent.com:8443/me/p/main/index/", true),
            ("github.com/Me/p/raw/main/index/", false),
            ("github.com/acme/p/raw/main/index/", true),
            ("me.github.io/index/", false),
            ("acme.github.io/index/", true),
            ("acme.example.com/index/", false),
        ] {
            let address = format!("sparse+https://{address}");
            assert_eq!(is_of_another_owner("me/p", &address), another, "{address}");
        }
    }

    #[test]
    fn what_somebody_wrote_into_the_tables_or_beside_them_stays() {
        let name = "auris-mp-1";
        let found = |text: &str| without_tables(text, name);
        assert_eq!(
            found("a = 1\r\n[source.\"auris-mp-1\"] # mine\r\n# why\r\nregistry = \"x\"\r\n\r\n[source.auris-mp-1-clone]\r\nlocal-registry = \"y\"\r\n# then\r\n[http]\r\n")
                .as_deref(),
            Some("a = 1\r\n# why\r\n\r\n# then\r\n[http]\r\n")
        );
        // Another key of theirs would move to the table above.
        assert_eq!(found("[source.auris-mp-1]\nbranch = \"x\"\n"), None);
        // Written so that no line is the start of a table.
        assert_eq!(found("source.auris-mp-1.registry = \"x\"\n"), None);
        assert_eq!(found("[http]\n").as_deref(), Some("[http]\n"));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_the_settings_stays_a_link() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let folder = std::env::temp_dir().join(format!("auris-test-link-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("real")).unwrap();
        let (file, link) = (folder.join("real/mine.toml"), folder.join("config.toml"));
        fs::write(&file, "old").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        symlink("real/mine.toml", &link).unwrap();
        replace(&link, "new").unwrap();
        assert!(link.is_symlink());
        assert_eq!(fs::read_to_string(&file).unwrap(), "new");
        assert_eq!(
            fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(fs::read_dir(folder.join("real")).unwrap().count(), 1);
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn only_the_raw_files_of_the_repository_are_inside_it() {
        let raw = "sparse+https://raw.githubusercontent.com/";
        assert!(is_inside("me/p", &format!("{raw}Me/P/main/index/")));
        assert!(!is_inside("me/p", &format!("{raw}me/p2/main/index/")));
        assert!(!is_inside("me/p", "sparse+https://me.example.com/index/"));
    }

    #[test]
    fn no_prefix_takes_the_name_of_a_crate_that_auris_brings() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut names = Vec::new();
        for folder in ["crates", "drivers", "tools", "ports/esp32"] {
            for entry in fs::read_dir(root.join(folder)).unwrap() {
                let file = entry.unwrap().path().join("Cargo.toml");
                let Ok(text) = fs::read_to_string(file) else {
                    continue;
                };
                let text: DocumentMut = text.parse().unwrap();
                let name = text["package"]["name"].as_str().unwrap();
                // The two of the phone are only for tests, so no project gets them.
                if !["auris-cli", "auris-pack", "auris-phone", "auris-phone-app"].contains(&name) {
                    names.extend(["-p".to_owned(), name.to_owned()]);
                }
            }
        }
        for target in [&[][..], &["--target", "xtensa-esp32-none-elf"]] {
            let output = Command::new(env!("CARGO"))
                .current_dir(&root)
                .args(["tree", "--locked", "--all-features"])
                .args(["--edges", "normal,build", "--prefix", "none"])
                .args(&names)
                .args(target)
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            let tree = String::from_utf8(output.stdout).unwrap();
            // Those from a folder have it in brackets.
            let is_folder = |l: &str| l.contains(" (/") || l.contains(":\\");
            for line in tree.lines().filter(|l| !is_folder(l) && !l.is_empty()) {
                let name = plain(line.split(' ').next().unwrap());
                assert!(BROUGHT.contains(&name.as_str()), "{name} is missing");
            }
        }
    }

    #[test]
    fn a_source_table_for_an_address_is_found_however_it_is_written() {
        let settings = "[source.x]\nregistry = \"sparse+https://EXAMPLE.com/index\"\n"
            .parse()
            .unwrap();
        assert!(has_source_for(
            &settings,
            "sparse+https://example.com/index/"
        ));
        assert!(!has_source_for(
            &settings,
            "sparse+https://example.com/other/"
        ));
        for written in [
            "example.com/x/../index/",
            "example.com/x/%2E%2e/index/",
            "example.com/./index",
            "example.com//index/",
            "example.com:0443/index/",
            "example.com/%69ndex/",
            "example.com/index.git/",
            "example.com/ind\\tex/ ",
        ] {
            let settings = format!("[source.x]\nregistry = \"sparse+https://{written}\"\n");
            assert!(
                has_source_for(
                    &settings.parse().unwrap(),
                    "sparse+https://example.com/index/"
                ),
                "{written}"
            );
        }
    }
}
