//! Reads `cargo metadata`: the project's own package, the Auris that it uses, and Espressif
//! packages, of which only the radio driver may bring one.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use serde_json::Value;

use crate::{add::CRATES_IO, new::BUILT_FROM, output::Failure, toolchain::Built};

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The version before the first release.
const UNRELEASED: &str = "0.0.0";
/// The package that programs use. In their Cargo.toml it is called `auris`.
pub const SYSTEM: &str = "auris-os";
const RADIO_DRIVER: &str = "auris-radio-esp32";
/// The closed radio libraries, and all that the radio driver may use from Espressif.
const RADIO_LIBRARIES: &str = "esp-wifi-sys-esp32";

pub struct Packages<'a> {
    metadata: &'a Value,
}

/// The Auris that a project uses.
#[derive(Debug, PartialEq)]
pub struct System {
    pub folder: PathBuf,
    /// From `auris new --os-path`, so not a release.
    pub local: bool,
    /// Tells releases apart: address and tag, or the folder of a local copy.
    pub source: String,
}

/// An Espressif package, and the package that depends on it.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Espressif {
    pub name: String,
    pub used_by: String,
}

/// A package that Cargo compiled for the chip.
#[derive(Debug, Default, PartialEq)]
pub struct Package {
    pub name: String,
    pub version: String,
    /// The names in the program. The project can have two: its library and its program.
    pub crate_names: Vec<String>,
    /// Part of Auris.
    pub auris: bool,
    /// It contains C code or a finished library.
    pub c_code: bool,
    pub features: Vec<String>,
    /// Who depends on it, and which features each of them asks for.
    pub used_by: Vec<(String, Vec<String>)>,
}

impl Package {
    pub fn has_crate(&self, name: &str) -> bool {
        self.crate_names.iter().any(|n| n == name)
    }
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

fn list<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value[key].as_array().into_iter().flatten()
}

impl<'a> Packages<'a> {
    pub fn new(metadata: &'a Value) -> Self {
        Self { metadata }
    }

    fn all(&self) -> impl Iterator<Item = &'a Value> {
        list(self.metadata, "packages")
    }

    fn by_id(&self, id: &str) -> Option<&'a Value> {
        self.all().find(|p| text(p, "id") == id)
    }

    pub fn by_name(&self, name: &str) -> Option<&'a Value> {
        self.all().find(|p| text(p, "name") == name)
    }

    /// The project itself.
    pub fn root(&self) -> Result<&'a Value, Failure> {
        self.by_id(text(&self.metadata["resolve"], "root"))
            .ok_or_else(|| Failure::failed("Cargo.toml has no [package]. A project needs one"))
    }

    pub fn target_folder(&self) -> PathBuf {
        text(self.metadata, "target_directory").into()
    }

    /// Whether the program is built with this feature of this package.
    pub fn has_feature(&self, package: &str, feature: &str) -> bool {
        let package = self.by_name(package).map(|p| text(p, "id"));
        let nodes = list(&self.metadata["resolve"], "nodes");
        nodes
            .filter(|node| Some(text(node, "id")) == package)
            .any(|node| list(node, "features").any(|f| f == feature))
    }

    /// Finds the source of Auris, and makes sure that this command belongs to it.
    pub fn system(&self) -> Result<System, Failure> {
        let mut found = self.all().filter(|p| text(p, "name") == SYSTEM);
        let (Some(auris), None) = (found.next(), found.next()) else {
            return Err(Failure::failed(
                "the project has to use the auris package, and only one version of it. Compare [dependencies] in Cargo.toml with a new project from `auris new`",
            ));
        };
        let folder = system_folder(auris).to_owned();
        let local = auris["source"].is_null();
        if local {
            same_folder(&folder, BUILT_FROM.map(Path::new))?;
        } else {
            same_release(text(auris, "source"), text(auris, "version"), VERSION)?;
        }
        let source = match auris["source"].as_str() {
            Some(source) => source.to_owned(),
            None => folder.display().to_string(),
        };
        Ok(System {
            folder,
            local,
            source,
        })
    }

    /// The IDs of the packages of Auris, and of all that they need, also for their build scripts. A
    /// [patch] can put any package in the place of one of those, so only what is from crates.io or the
    /// repository of Auris counts.
    pub fn brought_by_auris(&self) -> HashSet<&'a str> {
        let Some(auris) = self.by_name(SYSTEM) else {
            return HashSet::new();
        };
        let folder = system_folder(auris);
        let is_part = |p: &&Value| is_auris(p, folder);
        let mut found: HashSet<_> = self.all().filter(is_part).map(|p| text(p, "id")).collect();
        let mut open: Vec<_> = found.iter().copied().collect();
        while let Some(id) = open.pop() {
            let node = list(&self.metadata["resolve"], "nodes").find(|n| text(n, "id") == id);
            for id in node.into_iter().flat_map(|n| list(n, "deps")) {
                let id = text(id, "pkg");
                // The macros also use a package in `tools`.
                let is_known = |p: &Value| {
                    text(p, "source") == CRATES_IO
                        || Path::new(text(p, "manifest_path")).starts_with(folder)
                };
                if self.by_id(id).is_some_and(is_known) && found.insert(id) {
                    open.push(id);
                }
            }
        }
        found
    }

    /// The Cargo.toml of every package in the program that says what it needs from Auris, and of the
    /// project itself if it does. Leaves out packages for tests and build scripts only, but with
    /// `tests` those of the tests of the project itself.
    pub fn with_metadata(&self, root: &'a Value, tests: bool) -> Vec<&'a str> {
        let mut found = Vec::new();
        let mut seen = HashSet::from([text(root, "id")]);
        let mut open = vec![root];
        while let Some(package) = open.pop() {
            if !package["metadata"]["auris"].is_null() {
                found.push(text(package, "manifest_path"));
            }
            let tests = tests && package == root;
            for id in self.dependencies(text(package, "id"), tests) {
                if seen.insert(id) {
                    open.extend(self.by_id(id));
                }
            }
        }
        found.sort_unstable();
        found
    }

    /// The name of each package with one of these Cargo.toml that says itself that it contains C.
    pub fn marked_c(&self, manifests: &[&str]) -> Vec<&'a str> {
        let marked = self
            .all()
            .filter(|p| manifests.contains(&text(p, "manifest_path")) && says_c(p));
        marked.map(|p| text(p, "name")).collect()
    }

    /// The Cargo.toml of each of these packages, given by ID, that has metadata for Auris.
    pub fn manifests(&self, ids: &HashSet<String>) -> Vec<&'a str> {
        let found = self
            .all()
            .filter(|p| ids.contains(text(p, "id")) && !p["metadata"]["auris"].is_null());
        let mut found: Vec<_> = found.map(|p| text(p, "manifest_path")).collect();
        found.sort_unstable();
        found
    }

    /// The IDs of what a package uses in the program itself.
    fn dependencies(&self, id: &str, tests: bool) -> impl Iterator<Item = &'a str> {
        let mut nodes = list(&self.metadata["resolve"], "nodes");
        let node = nodes.find(|n| text(n, "id") == id);
        let all = node.into_iter().flat_map(|n| list(n, "deps"));
        // Not the ones for tests and build scripts only.
        all.filter(move |d| {
            let mut kinds = list(d, "dep_kinds").map(|kind| &kind["kind"]);
            kinds.any(|kind| kind.is_null() || (tests && kind == "dev"))
        })
        .map(|d| text(d, "pkg"))
    }

    /// What Cargo compiled for the chip, without Rust's own library.
    pub fn compiled(&self, built: &Built, system: &Path) -> Vec<Package> {
        let for_chip = &built.for_chip;
        let nodes = || {
            let nodes = list(&self.metadata["resolve"], "nodes");
            nodes.filter(|n| for_chip.contains(text(n, "id")))
        };
        let strings = |list: &mut dyn Iterator<Item = &Value>| -> Vec<String> {
            list.filter_map(Value::as_str).map(str::to_owned).collect()
        };
        let mut found = Vec::new();
        for node in nodes() {
            let id = text(node, "id");
            let Some(package) = self.by_id(id) else {
                continue;
            };
            let name = text(package, "name");
            let mut used_by = Vec::new();
            for user_node in nodes() {
                let mut kinds = list(user_node, "deps")
                    .filter(|d| text(d, "pkg") == id)
                    .flat_map(|d| list(d, "dep_kinds"));
                if !kinds.any(|kind| kind["kind"].is_null()) {
                    continue;
                }
                let Some(user) = self.by_id(text(user_node, "id")) else {
                    continue;
                };
                let mut asked = Vec::new();
                let of_package = |d: &&Value| text(d, "name") == name;
                // Features use the name in the Cargo.toml of the user: `auris` for `auris-os`.
                let called = |of: &str| {
                    let mut names = list(user, "dependencies").filter(of_package);
                    names.any(|d| d["rename"].as_str().unwrap_or(name) == of)
                };
                // A feature of the user can ask as well, such as "name/feature" or "name?/feature".
                let active = list(user_node, "features").filter_map(Value::as_str);
                for setting in active.flat_map(|f| strings(&mut list(&user["features"], f))) {
                    if let Some((of, feature)) = setting.split_once('/')
                        && called(of.trim_end_matches('?'))
                    {
                        asked.push(feature.to_owned());
                    }
                }
                let asks = list(user, "dependencies")
                    .filter(of_package)
                    .filter(|d| d["kind"].is_null());
                for dependency in asks {
                    if dependency["uses_default_features"] == true
                        && !package["features"]["default"].is_null()
                    {
                        asked.push("default".to_owned());
                    }
                    asked.extend(strings(&mut list(dependency, "features")));
                }
                asked.sort();
                asked.dedup();
                used_by.push((text(user, "name").to_owned(), asked));
            }
            used_by.sort();
            // Of a dependency, Cargo compiles only the library.
            let is_root = id == text(&self.metadata["resolve"], "root");
            let is_code = |t: &&Value| {
                let mut kinds = list(t, "kind").filter_map(Value::as_str);
                kinds.any(|kind| kind.ends_with("lib") || (is_root && kind == "bin"))
            };
            let targets = list(package, "targets").filter(is_code);
            let crate_names = targets.map(|t| text(t, "name").replace('-', "_"));
            found.push(Package {
                name: name.into(),
                version: text(package, "version").into(),
                crate_names: crate_names.collect(),
                auris: is_auris(package, system),
                c_code: built.with_c.contains(id) || says_c(package),
                features: strings(&mut list(node, "features")),
                used_by,
            });
        }
        found.sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));
        found
    }

    /// The Espressif packages in a program, without what they need themselves. Leaves out the
    /// radio libraries if they come from the package that `is_driver` names. Looks only at
    /// packages in `for_chip`.
    ///
    /// `for_chip` holds the packages that Cargo compiled for the chip in this very build and
    /// hands to the linker. The metadata alone would not do: it also lists packages that are
    /// used only by build scripts and macros, or only with other features. It says who
    /// depends on whom, which the build does not. A package counts even if the linker then
    /// drops all of its code.
    pub fn espressif(
        &self,
        root: &Value,
        for_chip: &HashSet<String>,
        tests: bool,
        is_driver: impl Fn(&Value) -> bool,
    ) -> Vec<Espressif> {
        let mut found = Vec::new();
        let mut seen = HashSet::new();
        let mut open = vec![root];
        while let Some(package) = open.pop() {
            // What the tests of the project alone use is compiled for the chip only for them.
            let tests = tests && text(package, "id") == text(root, "id");
            for id in self.dependencies(text(package, "id"), tests) {
                let Some(next) = self.by_id(id) else { continue };
                if !for_chip.contains(id) {
                    continue;
                }
                let allowed = text(next, "name") == RADIO_LIBRARIES && is_driver(package);
                if is_espressif(next) && !allowed {
                    found.push(Espressif {
                        name: text(next, "name").into(),
                        used_by: text(package, "name").into(),
                    });
                } else if seen.insert(id) {
                    open.push(next);
                }
            }
        }
        found.sort();
        found.dedup();
        found
    }
}

/// The repository of Auris, from <repository>/crates/auris/Cargo.toml.
fn system_folder(auris: &Value) -> &Path {
    let manifest = Path::new(text(auris, "manifest_path"));
    manifest.ancestors().nth(3).unwrap_or(Path::new(""))
}

/// Whether its metadata has the mark for C code.
fn says_c(package: &Value) -> bool {
    package["metadata"]["auris"]["c_code"] == true
}

/// Whether a package is part of the Auris in this folder.
fn is_auris(package: &Value, system: &Path) -> bool {
    let manifest = Path::new(text(package, "manifest_path"));
    ["crates", "drivers", "ports"]
        .iter()
        .any(|part| manifest.starts_with(system.join(part)))
}

pub fn is_radio_driver(package: &Value, system: &Path) -> bool {
    text(package, "name") == RADIO_DRIVER && is_auris(package, system)
}

/// Espressif publishes from these two GitHub accounts. The name decides if a package does not
/// say where it comes from.
fn is_espressif(package: &Value) -> bool {
    match package["repository"].as_str() {
        Some(address) => {
            let address = address.to_lowercase();
            ["github.com/esp-rs/", "github.com/espressif/"]
                .iter()
                .any(|account| address.contains(account))
        }
        None => ["esp-", "esp32", "xtensa-lx"]
            .iter()
            .any(|start| text(package, "name").starts_with(start)),
    }
}

/// Only a command that was built from this folder is sure to fit it.
fn same_folder(used: &Path, built_from: Option<&Path>) -> Result<(), Failure> {
    let real = |path: &Path| path.canonicalize().ok();
    if real(used).is_some() && real(used) == built_from.and_then(real) {
        return Ok(());
    }
    let origin = match built_from {
        Some(_) => "was built from another folder",
        None => "is a release, which works only with its own version of Auris",
    };
    Err(Failure::failed(format!(
        "the project uses Auris from {0}, but this command {origin}. Run `cargo build -p auris-cli` in {0} and use the command from there",
        used.display()
    )))
}

fn same_release(source: &str, used: &str, version: &str) -> Result<(), Failure> {
    if version == UNRELEASED {
        return Err(Failure::failed(
            "this command is not from a release, so it builds only projects made with --os-path",
        ));
    }
    // git+https://host/repository?tag=v1.2.3#commit
    let address = source.trim_start_matches("git+");
    let address = address.split('#').next().unwrap_or(address);
    let (address, reference) = address.split_once('?').unwrap_or((address, ""));
    if used == version {
        // A branch can have the version of a release and still be something else.
        if reference == format!("tag=v{version}") {
            return Ok(());
        }
        return Err(Failure::failed(format!(
            "the project does not use a release of Auris. Set tag = \"v{version}\" for auris in Cargo.toml, in place of a branch or rev"
        )));
    }
    Err(Failure::failed(format!(
        "the project uses Auris {used}, but this command is from {version}. Install the right one: cargo install --locked --git {address} --tag v{used} auris-cli"
    )))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::release_shell;

    fn package(name: &str, folder: &str, repository: Option<&str>) -> Value {
        json!({
            "id": name,
            "name": name,
            "version": "1.0.0",
            "source": null,
            "manifest_path": format!("{folder}/{name}/Cargo.toml"),
            "repository": repository,
        })
    }

    /// device -> auris -> esp-hal -> esp32
    ///        -> auris-radio-esp32 -> esp-wifi-sys-esp32 -> esp-config
    ///                             -> esp-radio -> esp-hal
    ///        -> driver -> esp-println (Espressif, by its repository)
    ///        -> tests -> esp-sync (only for tests)
    fn metadata() -> Value {
        let hal = Some("https://github.com/esp-rs/esp-hal");
        let node = |id: &str, deps: &[(&str, Option<&str>)]| {
            let deps: Vec<_> = deps
                .iter()
                .map(|(id, kind)| json!({"pkg": id, "dep_kinds": [{"kind": kind}]}))
                .collect();
            json!({"id": id, "deps": deps})
        };
        json!({
            "packages": [
                package("device", "/os/crates-not", None),
                package("auris-os", "/os/crates", None),
                package("auris-radio-esp32", "/os/ports/esp32", None),
                package("driver", "/home", Some("https://github.com/someone/esp-driver")),
                package("tests", "/home", None),
                package("esp-hal", "/registry", hal),
                package("esp-radio", "/registry", hal),
                package("esp-config", "/registry", hal),
                package("esp-wifi-sys-esp32", "/registry", hal),
                package("printing", "/registry", hal),
                package("esp-sync", "/registry", None),
                package("esp32", "/registry", None),
            ],
            "resolve": {"root": "device", "nodes": [
                node("device", &[
                    ("auris-os", None),
                    ("auris-radio-esp32", None),
                    ("driver", None),
                    ("tests", Some("dev")),
                ]),
                node("auris-os", &[("esp-hal", None), ("esp-sync", Some("build"))]),
                node("auris-radio-esp32", &[
                    ("esp-wifi-sys-esp32", None),
                    ("esp-radio", None),
                ]),
                node("esp-wifi-sys-esp32", &[("esp-config", None)]),
                node("driver", &[("printing", None)]),
                node("tests", &[("esp-sync", None)]),
                node("esp-hal", &[("esp32", None)]),
                node("esp-radio", &[("esp-hal", None)]),
            ]},
        })
    }

    fn found(for_chip: &str, os: &str) -> Vec<String> {
        let metadata = metadata();
        let packages = Packages::new(&metadata);
        let for_chip = for_chip.split(' ').map(str::to_owned).collect();
        let root = packages.root().unwrap();
        packages
            .espressif(root, &for_chip, false, |p| {
                is_radio_driver(p, Path::new(os))
            })
            .into_iter()
            .map(|e| format!("{} from {}", e.name, e.used_by))
            .collect()
    }

    const WITH_RADIO: &str = "device auris-radio-esp32 esp-wifi-sys-esp32";

    #[test]
    fn espressif_packages_are_found() {
        let all = "auris-os driver tests esp-hal esp-radio esp-config printing esp-sync esp32";
        assert_eq!(
            found(&format!("{WITH_RADIO} {all}"), "/os"),
            [
                "esp-config from esp-wifi-sys-esp32",
                "esp-hal from auris-os",
                "esp-radio from auris-radio-esp32",
                "printing from driver"
            ]
        );
    }

    #[test]
    fn only_the_radio_driver_may_use_the_radio_libraries() {
        assert_eq!(found(WITH_RADIO, "/os"), [""; 0]);
        // The same name is not enough: this driver is not part of the Auris in use.
        assert_eq!(
            found(WITH_RADIO, "/other"),
            ["esp-wifi-sys-esp32 from auris-radio-esp32"]
        );
    }

    #[test]
    fn packages_that_were_not_compiled_for_the_chip_do_not_count() {
        assert_eq!(
            found("device auris-os esp-hal driver", "/os"),
            ["esp-hal from auris-os"]
        );
    }

    #[test]
    fn only_packages_of_the_program_that_declare_something_are_checked() {
        let mut metadata = metadata();
        // device, auris-radio-esp32, driver, esp-sync, which is only for tests and build scripts.
        for i in [0, 2, 3, 10] {
            metadata["packages"][i]["metadata"] = json!({"auris": {"schema": 1}});
        }
        metadata["packages"][1]["metadata"] = json!({"other": {}});
        let packages = Packages::new(&metadata);
        assert_eq!(
            packages.with_metadata(packages.root().unwrap(), false),
            [
                "/home/driver/Cargo.toml",
                "/os/crates-not/device/Cargo.toml",
                "/os/ports/esp32/auris-radio-esp32/Cargo.toml",
            ]
        );
    }

    #[test]
    fn a_package_says_who_asked_for_its_features() {
        let mut metadata = metadata();
        let kernel = json!({"name": "auris-os", "rename": "auris", "kind": null, "uses_default_features": true, "features": ["esp32"]});
        metadata["packages"][0]["dependencies"] = json!([kernel]);
        metadata["packages"][1]["features"] = json!({"default": []});
        metadata["packages"][0]["features"] =
            json!({"loud": ["auris?/print"], "off": ["auris/no"]});
        metadata["resolve"]["nodes"][0]["features"] = json!(["loud"]);
        let library = json!({"kind": ["lib"], "name": "auris_x"});
        let program = |name: &str| json!({"kind": ["bin"], "name": name});
        metadata["packages"][1]["targets"] = json!([library, program("tool")]);
        let library = json!({"kind": ["lib"], "name": "logic"});
        metadata["packages"][0]["targets"] = json!([library, program("my-device")]);
        metadata["resolve"]["nodes"][1]["features"] = json!(["default", "esp32"]);
        let built = Built {
            for_chip: ["device", "auris-os"].map(str::to_owned).into(),
            with_c: ["auris-os".to_owned()].into(),
            program: PathBuf::new(),
        };
        let found = Packages::new(&metadata).compiled(&built, Path::new("/os"));
        let text = |list: &[&str]| list.iter().map(|t| (*t).to_owned()).collect::<Vec<_>>();
        assert_eq!(found.len(), 2);
        assert_eq!(
            found[0],
            Package {
                name: "auris-os".into(),
                version: "1.0.0".into(),
                crate_names: text(&["auris_x"]),
                auris: true,
                c_code: true,
                features: text(&["default", "esp32"]),
                used_by: vec![("device".into(), text(&["default", "esp32", "print"]))],
            }
        );
        assert!(!found[1].auris && !found[1].c_code && found[1].used_by.is_empty());
        // The mark counts too, for code that this build left out.
        metadata["packages"][0]["metadata"] = json!({"auris": {"c_code": true}});
        let packages = Packages::new(&metadata);
        assert!(packages.compiled(&built, Path::new("/os"))[1].c_code);
        let device = "/os/crates-not/device/Cargo.toml";
        assert_eq!(packages.marked_c(&[device]), ["device"]);
        assert!(
            packages
                .marked_c(&["/os/crates/auris/Cargo.toml"])
                .is_empty()
        );
        // Only a package with metadata has a place for the mark.
        assert_eq!(packages.manifests(&built.for_chip), [device]);
        assert_eq!(found[1].crate_names, ["logic", "my_device"]);
    }

    #[test]
    fn espressif_packages_are_known_by_origin_or_name() {
        for (name, repository, expected) in [
            ("esp-hal", Some("https://github.com/esp-rs/esp-hal"), true),
            ("anything", Some("https://github.com/Espressif/x"), true),
            ("esp-hal", None, true),
            ("esp32", None, true),
            ("xtensa-lx-rt", None, true),
            ("espresso", None, false),
            ("esp-driver", Some("https://github.com/a/esp-driver"), false),
        ] {
            let package = package(name, "/registry", repository);
            assert_eq!(is_espressif(&package), expected, "{name}");
        }
    }

    #[test]
    fn the_command_and_the_project_use_the_same_release() {
        let source = "git+https://example.com/auris?tag=v0.2.0#abc";
        assert!(same_release(source, "0.2.0", "0.2.0").is_ok());
        let error = format!("{:?}", same_release(source, "0.2.0", "0.1.0").unwrap_err());
        assert!(
            error.contains(
                "cargo install --locked --git https://example.com/auris --tag v0.2.0 auris-cli"
            ),
            "{error}"
        );
        for other in [
            "?branch=v0.2.0#abc",
            "?rev=abc#abc",
            "?tag=v0.2.0-rc#abc",
            "#abc",
        ] {
            let source = format!("git+https://example.com/auris{other}");
            let error = same_release(&source, "0.2.0", "0.2.0").unwrap_err();
            let error = format!("{error:?}");
            assert!(error.contains("does not use a release"), "{error}");
        }
        let error = format!("{:?}", same_release(source, "0.0.0", "0.0.0").unwrap_err());
        assert!(error.contains("not from a release"), "{error}");
    }

    #[test]
    fn a_local_auris_has_to_be_the_one_this_command_was_built_from() {
        let ours = Path::new(BUILT_FROM.unwrap());
        assert!(same_folder(&ours.canonicalize().unwrap(), Some(ours)).is_ok());
        assert!(same_folder(Path::new("/"), Some(ours)).is_err());
        assert!(same_folder(Path::new("/no/such"), Some(Path::new("/no/such"))).is_err());
    }

    /// Two packages can both have a feature with the same name.
    #[test]
    fn a_feature_belongs_to_one_package() {
        let metadata = json!({
            "packages": [package("auris-os", "/os", None), package("driver", "/home", None)],
            "resolve": {"nodes": [
                {"id": "auris-os", "features": ["esp32", "shell"]},
                {"id": "driver", "features": ["shell-off"]},
            ]},
        });
        let packages = Packages::new(&metadata);
        assert!(
            packages.has_feature(SYSTEM, "shell") && packages.has_feature("driver", "shell-off")
        );
        assert!(
            !packages.has_feature(SYSTEM, "shell-off") && !packages.has_feature("none", "shell")
        );
        assert!(release_shell::check_features(&packages).is_ok());
        for package in ["auris-os", "auris-start-esp32"] {
            let mut metadata = metadata.clone();
            metadata["packages"][1] = self::package(package, "/os", None);
            metadata["resolve"]["nodes"][1]["id"] = package.into();
            if package == "auris-os" {
                metadata["resolve"]["nodes"][0]["features"] = json!([]);
            }
            let refused = release_shell::check_features(&Packages::new(&metadata)).unwrap_err();
            assert!(
                refused
                    .message()
                    .contains("asks for the feature shell-off of Auris")
            );
        }
    }
}
