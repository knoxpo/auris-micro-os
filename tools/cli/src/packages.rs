//! Reads `cargo metadata`: the project's own package, the Auris that it uses, and Espressif
//! packages, of which only the radio driver may bring one.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use serde_json::Value;

use crate::{new::BUILT_FROM, output::Failure};

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The version until the first release.
const UNRELEASED: &str = "0.0.0";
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

    /// Finds the source of Auris, and makes sure that this command belongs to it.
    pub fn system(&self) -> Result<System, Failure> {
        let mut found = self.all().filter(|p| text(p, "name") == "auris");
        let (Some(auris), None) = (found.next(), found.next()) else {
            return Err(Failure::failed(
                "the project has to use the auris package, and only one version of it. Compare [dependencies] in Cargo.toml with a new project from `auris new`",
            ));
        };
        // <system>/crates/auris/Cargo.toml
        let folder = Path::new(text(auris, "manifest_path")).ancestors().nth(3);
        let folder = folder.unwrap_or(Path::new("")).to_owned();
        let local = auris["source"].is_null();
        if local {
            same_folder(&folder, Path::new(BUILT_FROM))?;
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
        is_driver: impl Fn(&Value) -> bool,
    ) -> Vec<Espressif> {
        let mut found = Vec::new();
        let mut seen = HashSet::new();
        let mut open = vec![root];
        while let Some(package) = open.pop() {
            let id = text(package, "id");
            let nodes = list(&self.metadata["resolve"], "nodes");
            let node = nodes.into_iter().find(|n| text(n, "id") == id);
            for dependency in node.into_iter().flat_map(|n| list(n, "deps")) {
                let id = text(dependency, "pkg");
                // Not the ones for tests and build scripts only.
                let normal = list(dependency, "dep_kinds").any(|kind| kind["kind"].is_null());
                let Some(next) = self.by_id(id) else { continue };
                if !normal || !for_chip.contains(id) {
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

/// Whether a package is part of the Auris in this folder.
fn is_auris(package: &Value, system: &Path) -> bool {
    let manifest = Path::new(text(package, "manifest_path"));
    ["crates", "ports"]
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

/// Every version is 0.0.0 until the first release, so only the folder can tell.
fn same_folder(used: &Path, built_from: &Path) -> Result<(), Failure> {
    let real = |path: &Path| path.canonicalize().ok();
    if real(used).is_some() && real(used) == real(built_from) {
        return Ok(());
    }
    Err(Failure::failed(format!(
        "the project uses Auris from {0}, but this command was built from another folder. Run `cargo build -p auris-cli` in {0} and use the command from there",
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
                package("auris", "/os/crates", None),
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
                    ("auris", None),
                    ("auris-radio-esp32", None),
                    ("driver", None),
                    ("tests", Some("dev")),
                ]),
                node("auris", &[("esp-hal", None), ("esp-sync", Some("build"))]),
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
            .espressif(root, &for_chip, |p| is_radio_driver(p, Path::new(os)))
            .into_iter()
            .map(|e| format!("{} from {}", e.name, e.used_by))
            .collect()
    }

    const WITH_RADIO: &str = "device auris-radio-esp32 esp-wifi-sys-esp32";

    #[test]
    fn espressif_packages_are_found() {
        let all = "auris driver tests esp-hal esp-radio esp-config printing esp-sync esp32";
        assert_eq!(
            found(&format!("{WITH_RADIO} {all}"), "/os"),
            [
                "esp-config from esp-wifi-sys-esp32",
                "esp-hal from auris",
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
            found("device auris esp-hal driver", "/os"),
            ["esp-hal from auris"]
        );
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
        let ours = Path::new(BUILT_FROM);
        assert!(same_folder(&ours.canonicalize().unwrap(), ours).is_ok());
        assert!(same_folder(Path::new("/"), ours).is_err());
        assert!(same_folder(Path::new("/no/such"), Path::new("/no/such")).is_err());
    }
}
