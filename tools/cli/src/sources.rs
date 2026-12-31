//! Where the packages of a project come from, and which of them run code on this computer. `auris
//! build` looks at this before Cargo compiles anything or runs a build script, with the rules of
//! `auris add`. The reasons are in proposals/private-registry.md.

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    path::{Path, PathBuf},
};

use auris_board::{BUILD_SCRIPTS, Problem, SETTINGS};
use serde_json::{Value, json};
use toml_edit::{DocumentMut, Item, Table};

use crate::{
    add::{self, CRATES_IO, LOCKFILE, MANIFEST, label},
    build::{self, LOCKED},
    marketplace::Markets,
    output::{Failure, print_error},
    packages::Packages,
    project::Project,
    publish::{self, list, plain, text, visible},
    toolchain::{self, Toolchain},
};

/// Refuses a package of somebody else that has a name of a marketplace or of Auris itself, and code
/// for this computer if the project does not want any. `metadata` is what Cargo knows about the
/// program. `arguments` are those for the build. They get more if the build has to use the Cargo.lock
/// that was looked at.
pub fn check(
    project: &Project,
    toolchain: &Toolchain,
    metadata: &Value,
    arguments: &mut Vec<String>,
    json: bool,
) -> Result<(), Failure> {
    let markets = Markets::load()?;
    // The settings for Cargo can name another file, so Cargo gets this one.
    arguments.extend(toolchain::use_lockfile(&lockfile(metadata)));
    let (mut problems, complete) = check_names(project, &markets, metadata, json)?;
    // Cargo has just brought its file up to date, so this stops only a build that would use other
    // packages than the ones that were compared. A feature of Auris that this build turns on, as for a
    // signed shell, can need packages that are not in the file yet. Cargo adds those.
    if complete && !arguments.iter().any(|argument| argument == LOCKED) {
        arguments.push(LOCKED.into());
    }
    if project.files.refuses_build_scripts {
        let program = build::program_of(Packages::new(metadata).root()?)?;
        let units = toolchain.units(&project.folder, program, |cargo| {
            cargo.args(&*arguments);
        })?;
        problems.extend(check_code(&compiled(&units, metadata), &markets));
    }
    build::refuse(problems)
        .map_err(|failure| failure.with_hint("Nothing was compiled, and no build script ran"))
}

fn check_code(metadata: &Value, markets: &Markets) -> Vec<Problem> {
    let mut code: Vec<_> = with_code(metadata, list(metadata, "packages")).collect();
    code.sort_by_key(|(package, _)| label(package));
    let problem = |(package, what)| {
        let users = users(metadata, text(package, "id")).join(", ");
        let why = format!(", which would run on this computer. It is used by {users}");
        code_problem(package, what, markets, &why)
    };
    code.into_iter().map(problem).collect()
}

/// The packages that a build compiles, for the chip and for this computer, in the form of `cargo
/// metadata`. `units` is what Cargo says about the build. `metadata` has more about most packages, but
/// not about those that only build scripts and macros need.
fn compiled(units: &Value, metadata: &Value) -> Value {
    let units: Vec<_> = list(units, "units").collect();
    // Rust's own library comes with the compiler.
    let of_project = units.iter().filter(|unit| unit["is_std"] != true);
    let mut found: BTreeMap<&str, (Vec<&Value>, BTreeSet<&str>)> = BTreeMap::new();
    for unit in of_project {
        let (targets, uses) = found.entry(text(unit, "pkg_id")).or_default();
        targets.push(&unit["target"]);
        let indexes = list(unit, "dependencies").filter_map(|d| d["index"].as_u64());
        uses.extend(indexes.filter_map(|i| Some(text(units.get(i as usize)?, "pkg_id"))));
    }
    let nodes: Vec<_> = found
        .iter()
        .map(|(id, (_, uses))| {
            let deps: Vec<_> = uses.iter().map(|id| json!({"pkg": id})).collect();
            json!({"id": id, "deps": deps})
        })
        .collect();
    // Those of the chip first. So the Auris of the program is found before any other `auris`.
    let mut packages = Vec::new();
    for package in list(metadata, "packages") {
        if let Some((targets, _)) = found.remove(text(package, "id")) {
            let mut package = package.clone();
            package["targets"] = json!(targets);
            packages.push(package);
        }
    }
    for (id, (targets, _)) in found {
        let mut package = from_id(id);
        package["targets"] = json!(targets);
        packages.push(package);
    }
    json!({
        "packages": packages,
        "resolve": {"root": metadata["resolve"]["root"], "nodes": nodes},
    })
}

/// What the ID of a package says: `<source>#<name>@<version>`, or without the name if the folder has it.
fn from_id(id: &str) -> Value {
    let (source, rest) = id.rsplit_once('#').unwrap_or((id, ""));
    let folder = source.strip_prefix("path+file://");
    let in_source = source.split('?').next().unwrap_or(source);
    let last = in_source.trim_end_matches('/').rsplit('/').next();
    let (name, version) = rest
        .rsplit_once('@')
        .unwrap_or((last.unwrap_or_default(), rest));
    json!({
        "id": id,
        "name": name,
        "version": version,
        "source": folder.is_none().then_some(source),
        "manifest_path": folder.map(|folder| format!("{folder}/{MANIFEST}")),
    })
}

/// Cargo.lock has what every system can use, and a build script too. So nothing has to be asked for.
/// Also says whether the file has every package of this program.
fn check_names(
    project: &Project,
    markets: &Markets,
    metadata: &Value,
    json: bool,
) -> Result<(Vec<Problem>, bool), Failure> {
    let packages: Vec<_> = list(metadata, "packages")
        .filter(|p| !p["source"].is_null())
        .map(|p| ["name", "version", "source"].map(|key| text(p, key).to_owned()))
        .collect();
    let (mut packages, complete) = locked(metadata, &packages)?;
    if !packages.is_empty() {
        let brought = brought_in_lock(&add::read(&lockfile(metadata))?);
        packages.retain(|[name, version, source]| {
            source != CRATES_IO || !brought.contains(&(name.clone(), version.clone()))
        });
    }
    if !json {
        for address in not_added(&packages, markets) {
            print_error(&format!(
                "The program takes packages from {}, a marketplace that you have not added, so nothing was compared with it. `auris marketplace add` adds one.",
                visible(&address)
            ));
        }
    }
    let manifest = project.folder.join(MANIFEST).display().to_string();
    let mut chosen = None;
    let mut problems = Vec::new();
    for [name, version, source] in &packages {
        let package = json!({"name": name, "version": version, "source": source});
        let Some(mut problem) = add::name_problem(&package, markets) else {
            continue;
        };
        if let Some(address) = add::git_address(&package) {
            let chosen = match &mut chosen {
                Some(chosen) => chosen,
                None => chosen.insert(chosen_addresses(metadata)?),
            };
            if chosen.contains(plain_address(address)) {
                continue;
            }
            problem += &format!(". If this address is right, name it in {MANIFEST} too");
        }
        problems.push(publish::problem(&manifest, problem));
    }
    let two = two_places(metadata).into_iter();
    problems.extend(two.map(|text| publish::problem(&manifest, text)));
    Ok((problems, complete))
}

/// The names and versions in Cargo.lock that Auris itself needs. Cargo.lock also has packages that
/// nothing compiles, such as `serde_core` for a feature that is off, and the program does not list
/// those. So this follows Cargo.lock and not the program.
fn brought_in_lock(lock: &str) -> HashSet<(String, String)> {
    let Ok(lock) = lock.parse::<DocumentMut>() else {
        return HashSet::new();
    };
    let packages = lock.get("package").and_then(Item::as_array_of_tables);
    let packages: Vec<_> = packages.into_iter().flatten().collect();
    let value = |package: &Table, key: &str| {
        let value = package.get(key).and_then(Item::as_str);
        value.unwrap_or_default().to_owned()
    };
    // Auris comes from a folder or from Git.
    let mut open: Vec<_> = packages
        .iter()
        .filter(|p| publish::is_auris(&value(p, "name")) && !is_registry(&value(p, "source")))
        .copied()
        .collect();
    let mut found = HashSet::new();
    while let Some(package) = open.pop() {
        let needs = package.get("dependencies").and_then(Item::as_array);
        for needed in needs
            .into_iter()
            .flatten()
            .filter_map(toml_edit::Value::as_str)
        {
            // The name, and the version if there is more than one.
            let mut words = needed.split(' ');
            let (name, version) = (words.next().unwrap_or_default(), words.next());
            for other in &packages {
                let source = value(other, "source");
                let from_auris = source == CRATES_IO || publish::is_auris(name);
                let key = (value(other, "name"), value(other, "version"));
                if from_auris
                    && key.0 == name
                    && version.is_none_or(|v| v == key.1)
                    && found.insert(key)
                {
                    open.push(other);
                }
            }
        }
    }
    found
}

/// The registries other than crates.io and the marketplaces that this computer knows.
fn not_added(packages: &[[String; 3]], markets: &Markets) -> BTreeSet<String> {
    packages
        .iter()
        .map(|[.., source]| source)
        .filter(|source| is_other_registry(source) && markets.of_source(source).is_none())
        .cloned()
        .collect()
}

/// A board file names a driver by its crate name alone, so there can be only one crate of a name. This
/// counts if one of them is a driver or has other data for Auris, or comes from a registry other than
/// crates.io. Other packages can have the same name, as Cargo allows.
pub fn two_places(metadata: &Value) -> Vec<String> {
    let brought = Packages::new(metadata).brought_by_auris();
    let mut names: BTreeMap<String, (BTreeSet<&str>, bool)> = BTreeMap::new();
    for package in list(metadata, "packages") {
        if brought.contains(text(package, "id")) {
            continue;
        }
        let source = package["source"].as_str();
        let place = source.unwrap_or_else(|| text(package, "manifest_path"));
        let (places, counts) = names.entry(plain(text(package, "name"))).or_default();
        places.insert(place);
        *counts |= !package["metadata"]["auris"].is_null() || source.is_some_and(is_other_registry);
    }
    names
        .into_iter()
        .filter(|(_, (places, counts))| *counts && places.len() > 1)
        .map(|(name, (places, _))| {
            let places: Vec<_> = places.into_iter().map(visible).collect();
            format!(
                "the program has {} from two places, {}. A board file names a driver by this name alone, so take one of them out",
                visible(&name),
                places.join(" and ")
            )
        })
        .collect()
}

/// The Git addresses that the project names itself, in its own Cargo.toml or in that of a package in a
/// folder. Another package from Git can bring any address.
fn chosen_addresses(metadata: &Value) -> Result<HashSet<String>, Failure> {
    let in_folders = list(metadata, "packages").filter(|p| p["source"].is_null());
    let dependencies = in_folders.flat_map(|p| list(p, "dependencies"));
    let mut found: HashSet<_> = dependencies
        .filter_map(add::git_address)
        .map(|address| plain_address(address).to_owned())
        .collect();
    let file = Path::new(text(metadata, "workspace_root")).join(MANIFEST);
    let manifest: DocumentMut = add::read(&file)?
        .parse()
        .map_err(|e| Failure::failed(format!("cannot read {}: {e}", file.display())))?;
    let tables = |item: &Item| -> Vec<Item> {
        let table = item.as_table_like().into_iter();
        table
            .flat_map(|t| t.iter().map(|(_, i)| i.clone()))
            .collect()
    };
    let patches = manifest.get("patch").map(tables).unwrap_or_default();
    for patch in patches.iter().flat_map(tables) {
        let address = patch.get("git").and_then(Item::as_str);
        found.extend(address.map(|address| plain_address(address).to_owned()));
    }
    Ok(found)
}

fn plain_address(address: &str) -> &str {
    address.trim_end_matches('/')
}

fn lockfile(metadata: &Value) -> PathBuf {
    Path::new(text(metadata, "workspace_root")).join(LOCKFILE)
}

/// Every package in the Cargo.lock of the project that is not from a folder. `known` are those for the
/// chip.
fn locked(metadata: &Value, known: &[[String; 3]]) -> Result<(Vec<[String; 3]>, bool), Failure> {
    let file = lockfile(metadata);
    // A program without a package from a registry needs no file. With `--locked`, Cargo makes none.
    let nothing = !known.iter().any(|[.., source]| is_registry(source)) && !file.exists();
    let written = if nothing {
        String::new()
    } else {
        add::read(&file)?
    };
    let packages = add::locked(&written)?;
    let mut packages: HashSet<_> = packages
        .into_iter()
        .map(|[name, version, source, _]| [name, version, source])
        .filter(|[.., source]| !source.is_empty())
        .collect();
    // The settings for Cargo can name another file. What only build scripts need is not in `known`, but
    // the build then uses this file. A Git address can look different in it.
    let missing: Vec<_> = known
        .iter()
        .filter(|[.., source]| is_registry(source))
        .filter(|package| !packages.contains(*package))
        .collect();
    let complete = missing.is_empty();
    let found = Packages::new(metadata);
    let brought = found.brought_by_auris();
    let is_brought = |[name, version, source]: &[String; 3]| {
        list(metadata, "packages").any(|p| {
            brought.contains(text(p, "id"))
                && text(p, "name") == name
                && text(p, "version") == version
                && text(p, "source") == source
        })
    };
    if let Some([name, version, _]) = missing.iter().find(|package| !is_brought(package)) {
        return Err(Failure::failed(format!(
            "Cargo uses {}, but {} does not have it. So the names of the packages cannot be compared with those of the marketplaces. Let Cargo use this file",
            visible(&format!("{name} {version}")),
            file.display()
        )));
    }
    // What Cargo will add is compared too.
    packages.extend(missing.into_iter().cloned());
    let mut packages: Vec<_> = packages.into_iter().collect();
    packages.sort();
    Ok((packages, complete))
}

fn is_registry(source: &str) -> bool {
    !source.is_empty() && !source.starts_with("git+")
}

fn is_other_registry(source: &str) -> bool {
    is_registry(source) && source != CRATES_IO
}

/// Those of `packages` that run code on this computer when they are built, and what that is. Leaves
/// out the project itself, and what Auris brings. `metadata` says how all of them belong together.
pub fn with_code<'a>(
    metadata: &'a Value,
    packages: impl Iterator<Item = &'a Value>,
) -> impl Iterator<Item = (&'a Value, &'static str)> {
    let root = text(&metadata["resolve"], "root");
    let from_auris = Packages::new(metadata).brought_by_auris();
    packages
        .filter(move |package| {
            let id = text(package, "id");
            id != root && !from_auris.contains(id)
        })
        .filter_map(|package| Some((package, add::code_of(package)?)))
}

/// `why` goes on after what the package has.
pub fn code_problem(package: &Value, what: &str, markets: &Markets, why: &str) -> Problem {
    publish::problem(
        SETTINGS,
        format!(
            "{BUILD_SCRIPTS} is \"refuse\", but {} from {} has {what}{why}. Use another package, or take this setting out",
            label(package),
            add::origin(package, markets)
        ),
    )
}

/// The names of the packages that depend on this one.
fn users(metadata: &Value, id: &str) -> Vec<String> {
    let nodes = list(&metadata["resolve"], "nodes");
    let users: HashSet<_> = nodes
        .filter(|node| text(node, "id") != id)
        .filter(|node| list(node, "deps").any(|d| text(d, "pkg") == id))
        .map(|node| text(node, "id"))
        .collect();
    let users = list(metadata, "packages").filter(|p| users.contains(text(p, "id")));
    let mut users: Vec<_> = users.map(|p| visible(text(p, "name"))).collect();
    users.sort();
    users.dedup();
    users
}

#[cfg(test)]
mod tests {
    use super::*;

    /// device -> auris -> auris-macros -> auris-board -> syn
    ///        -> syn, tool, patched
    fn metadata(patched: Option<&str>) -> Value {
        let package = |name: &str, source: Option<&str>, folder: &str, kind: &str| {
            json!({
                "id": name, "name": name, "version": "1.0.0", "source": source,
                "manifest_path": format!("{folder}/{name}/Cargo.toml"),
                "targets": [{"kind": [kind]}],
            })
        };
        let node = |id: &str, deps: &[&str]| {
            let deps: Vec<_> = deps.iter().map(|id| json!({"pkg": id})).collect();
            json!({"id": id, "deps": deps})
        };
        let (script, crates_io) = ("custom-build", Some(CRATES_IO));
        json!({
            "packages": [
                package("device", None, "/home", script),
                package("auris", None, "/os/crates", script),
                package("auris-macros", None, "/os/crates", "proc-macro"),
                package("auris-board", None, "/os/tools", "lib"),
                package("auris-sample", None, "/os/examples/packages", script),
                package("syn", crates_io, "/registry", script),
                package("tool", crates_io, "/registry", "proc-macro"),
                package("quiet", crates_io, "/registry", "lib"),
                package("patched", patched, "/registry", script),
            ],
            "resolve": {"root": "device", "nodes": [
                node("device", &["auris", "auris-sample", "syn", "tool", "quiet", "patched"]),
                node("auris", &["auris-macros", "patched"]),
                node("auris-macros", &["auris-board"]),
                node("auris-board", &["syn"]),
                node("tool", &["syn"]),
            ]},
        })
    }

    #[test]
    fn only_the_project_and_what_auris_brings_may_run_code() {
        let found = |metadata: &Value| {
            let found = with_code(metadata, list(metadata, "packages"));
            let found = found.map(|(p, what)| format!("{}: {what}", text(p, "name")));
            found.collect::<Vec<_>>()
        };
        let mut all = metadata(Some(CRATES_IO));
        let others = ["auris-sample: a build script", "tool: macros"];
        assert_eq!(found(&all), others);
        assert_eq!(users(&all, "syn"), ["auris-board", "device", "tool"]);
        // [patch] can put any package behind Auris.
        for source in [None, Some("git+https://example.com/x#1")] {
            let changed = metadata(source);
            assert_eq!(
                found(&changed),
                [others[0], others[1], "patched: a build script"]
            );
        }
        // Without Auris, nothing is from there.
        all["packages"].as_array_mut().unwrap().remove(1);
        assert_eq!(found(&all).len(), 5);
    }

    #[test]
    fn an_id_says_what_the_package_is() {
        for (id, name, source) in [
            ("path+file:///home/device#0.1.0", "device", None),
            ("path+file:///home/x#acme-x@0.1.0", "acme-x", None),
            (
                "registry+https://github.com/rust-lang/crates.io-index#syn@0.1.0",
                "syn",
                Some(CRATES_IO),
            ),
            (
                "git+https://example.com/far?tag=v1#0.1.0",
                "far",
                Some("git+https://example.com/far?tag=v1"),
            ),
        ] {
            let package = from_id(id);
            assert_eq!(text(&package, "name"), name);
            assert_eq!(text(&package, "version"), "0.1.0");
            assert_eq!(package["source"].as_str(), source);
        }
        let package = from_id("path+file:///home/device#0.1.0");
        assert_eq!(text(&package, "manifest_path"), "/home/device/Cargo.toml");
    }

    #[test]
    fn units_become_packages_without_the_library_of_rust() {
        let unit = |id: &str, kind: &str, uses: &[usize]| {
            let uses: Vec<_> = uses.iter().map(|i| json!({"index": i})).collect();
            json!({"pkg_id": id, "target": {"kind": [kind]}, "dependencies": uses})
        };
        let mut std = unit("path+file:///rust/core#1.0.0", "custom-build", &[]);
        std["is_std"] = json!(true);
        // Another `auris`, which only a build script uses, comes before the right one.
        let other = "path+file:///a/b/auris#1.0.0";
        let units = json!({"units": [
            unit(other, "custom-build", &[]),
            unit("auris", "custom-build", &[]),
            unit("auris", "lib", &[1]),
            unit("device", "custom-build", &[0]),
            unit("device", "bin", &[2, 3, 5]),
            std,
        ]});
        let all = compiled(&units, &metadata(None));
        let names: Vec<_> = list(&all, "packages").map(|p| text(p, "id")).collect();
        assert_eq!(names, ["device", "auris", other]);
        let code: Vec<_> = with_code(&all, list(&all, "packages")).collect();
        assert_eq!(code.len(), 1);
        assert_eq!(text(code[0].0, "id"), other);
        assert_eq!(users(&all, other), ["device"]);
        assert_eq!(users(&all, "auris"), ["device"]);
    }

    #[test]
    fn what_auris_needs_is_followed_through_cargo_lock() {
        let package = |name: &str, more: &str| {
            format!("[[package]]\nname = \"{name}\"\nversion = \"1.0.0\"\n{more}")
        };
        let from = format!("source = \"{CRATES_IO}\"\n");
        let lock = [
            package("auris", "dependencies = [\"toml_datetime\"]\n"),
            package(
                "toml_datetime",
                &format!("{from}dependencies = [\"serde_core 1.0.0\"]\n"),
            ),
            package("serde_core", &from),
            package("device", "dependencies = [\"auris\", \"serde-mine\"]\n"),
            package("serde-mine", &from),
        ]
        .concat();
        let mut found: Vec<_> = brought_in_lock(&lock)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        found.sort();
        assert_eq!(found, ["serde_core", "toml_datetime"]);
    }

    #[test]
    fn one_name_comes_from_one_place_if_a_board_file_could_name_it() {
        let package = |source: Option<&str>, auris: Value| {
            let id = source.unwrap_or("folder");
            json!({
                "id": id, "name": "x", "source": source, "manifest_path": "/x/Cargo.toml",
                "metadata": {"auris": auris}, "targets": [],
            })
        };
        let found = |packages: &[Value]| {
            let metadata =
                json!({"packages": packages, "resolve": {"root": "device", "nodes": []}});
            two_places(&metadata).len()
        };
        let (crates_io, other) = (Some(CRATES_IO), Some("sparse+https://example.com/index/"));
        let driver = json!({"schema": 1});
        // Two versions from one place are what Cargo does.
        assert_eq!(
            found(&[
                package(crates_io, Value::Null),
                package(crates_io, Value::Null)
            ]),
            0
        );
        assert_eq!(
            found(&[package(crates_io, Value::Null), package(None, Value::Null)]),
            0
        );
        assert_eq!(
            found(&[package(crates_io, Value::Null), package(None, driver)]),
            1
        );
        assert_eq!(
            found(&[package(crates_io, Value::Null), package(other, Value::Null)]),
            1
        );
    }
}
