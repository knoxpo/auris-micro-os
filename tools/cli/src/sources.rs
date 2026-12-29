//! Where the packages of a project come from, and which of them run code on this computer. `auris
//! build` looks at this before Cargo compiles anything or runs a build script, with the rules of
//! `auris add`. The reasons are in proposals/private-registry.md.

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    path::{Path, PathBuf},
};

use auris_board::{BUILD_SCRIPTS, Problem, SETTINGS};
use serde_json::{Value, json};
use toml_edit::{DocumentMut, Item};

use crate::{
    add::{self, CRATES_IO, LOCKFILE, MANIFEST, label},
    build::{self, LOCKED},
    output::{Failure, print_error},
    packages::Packages,
    project::Project,
    publish::{self, Owner, REGISTRY, list, text, visible},
    toolchain::{self, Toolchain},
};

/// Refuses a package of somebody else that has a name of the registry or of Auris itself, and code
/// for this computer if the project does not want any. `metadata` is what Cargo knows about the
/// program. `arguments` are those for the build. They get more if the build has to use the Cargo.lock
/// that was looked at.
pub fn check(
    here: &Path,
    project: &Project,
    toolchain: &Toolchain,
    metadata: &Value,
    arguments: &mut Vec<String>,
    json: bool,
) -> Result<(), Failure> {
    let checkout = publish::checkout(here)?;
    let owner = checkout.map(|checkout| checkout.owner()).transpose()?;
    if owner.is_some() {
        // The settings for Cargo can name another file. Cargo has just brought its own up to date, so
        // this stops only a build that would use other packages than the ones in this file.
        arguments.extend(toolchain::use_lockfile(&lockfile(metadata)));
        if !arguments.iter().any(|argument| argument == LOCKED) {
            arguments.push(LOCKED.into());
        }
    }
    let mut problems = check_names(project, owner.as_ref(), metadata, json)?;
    let managed = project
        .files
        .board
        .devices
        .iter()
        .any(|d| d.actuator.is_some());
    if project.files.refuses_build_scripts || managed {
        let program = build::program_of(Packages::new(metadata).root()?)?;
        let units = toolchain.units(&project.folder, program, |cargo| {
            cargo.args(&*arguments);
        })?;
        if managed {
            problems.extend(check_driver_code(&units, metadata).err());
        }
        if project.files.refuses_build_scripts {
            problems.extend(check_code(&compiled(&units, metadata)));
        }
    }
    build::refuse(problems)
        .map_err(|failure| failure.with_hint("Nothing was compiled, and no build script ran"))
}

/// Cargo's target-filtered metadata can omit dependencies enabled by the build flags. Follow
/// the actual units of the generated package, even when the application allows build scripts.
/// Keep distinct units of the same package separate, as they can have different features.
fn check_driver_code(graph: &Value, metadata: &Value) -> Result<(), Problem> {
    let invalid = || {
        publish::problem(
            SETTINGS,
            "cannot verify the generated driver package in Cargo's build graph".into(),
        )
    };
    let resolve = &metadata["resolve"];
    let nodes: BTreeMap<_, _> = list(resolve, "nodes").map(|n| (text(n, "id"), n)).collect();
    let root = nodes.get(text(resolve, "root")).ok_or_else(invalid)?;
    let mut helpers = list(root, "deps").filter(|d| d["name"] == "auris_drivers");
    let (Some(helper), None) = (helpers.next(), helpers.next()) else {
        return Err(invalid());
    };
    let helper = helper["pkg"].as_str().ok_or_else(invalid)?;
    let units = graph["units"].as_array().ok_or_else(invalid)?;
    let mut pending: Vec<_> = units
        .iter()
        .enumerate()
        .filter(|(_, unit)| unit["pkg_id"] == helper)
        .map(|(i, _)| (i, None::<&Value>))
        .collect();
    if pending.is_empty() {
        return Err(invalid());
    }
    let mut seen = HashSet::new();
    while let Some((i, parent)) = pending.pop() {
        let unit = units.get(i).ok_or_else(invalid)?;
        if unit["is_std"] == true {
            continue;
        }
        let id = unit["pkg_id"].as_str().ok_or_else(invalid)?;
        let kinds = unit["target"]["kind"].as_array().ok_or_else(invalid)?;
        let script =
            unit["mode"] == "run-custom-build" || kinds.iter().any(|k| k == "custom-build");
        if script || kinds.iter().any(|k| k == "proc-macro") {
            let what = if script { "a build script" } else { "macros" };
            return Err(publish::problem(
                SETTINGS,
                format!(
                    "automatic driver installation refuses {what} in {}",
                    visible(id)
                ),
            ));
        }
        // Only packages reached through these metadata edges were checked by drivers::validate.
        if parent.is_some_and(|p| !list(p, "dependencies").any(|dep| dep == id)) {
            return Err(publish::problem(
                SETTINGS,
                format!(
                    "automatic driver installation refuses an unverified dependency {}",
                    visible(id)
                ),
            ));
        }
        if !seen.insert(i) {
            continue;
        }
        let node = nodes.get(id).ok_or_else(invalid)?;
        for dep in unit["dependencies"].as_array().ok_or_else(invalid)? {
            let index = dep["index"]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or_else(invalid)?;
            pending.push((index, Some(node)));
        }
    }
    Ok(())
}

fn check_code(metadata: &Value) -> Vec<Problem> {
    let mut code: Vec<_> = with_code(metadata, list(metadata, "packages")).collect();
    code.sort_by_key(|(package, _)| label(package));
    let is_private = |(p, _): &(&Value, _)| is_other_registry(text(p, "source"));
    let address = match code.iter().any(is_private) {
        true => own_address().ok(),
        false => None,
    };
    let problem = |(package, what)| {
        let users = users(metadata, text(package, "id")).join(", ");
        let why = format!(", which would run on this computer. It is used by {users}");
        code_problem(package, what, address.as_deref(), &why)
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
fn check_names(
    project: &Project,
    owner: Option<&Owner>,
    metadata: &Value,
    json: bool,
) -> Result<Vec<Problem>, Failure> {
    let mut packages: Vec<_> = list(metadata, "packages")
        .filter(|p| !p["source"].is_null())
        .map(|p| ["name", "version", "source"].map(|key| text(p, key).to_owned()))
        .collect();
    if owner.is_some() {
        packages = locked(metadata, &packages)?;
    } else if !json
        && packages
            .iter()
            .any(|[.., source]| is_other_registry(source))
    {
        print_error(&format!(
            "There is no checkout of {REGISTRY}, so no name was compared with it."
        ));
    }
    let address = if needs_address(&packages, owner) {
        let hint = "The program has packages with names of the registry, and nothing says whether they come from yours";
        Some(own_address().map_err(|failure| failure.with_hint(hint))?)
    } else {
        None
    };
    let mut chosen = None;
    let mut problems = Vec::new();
    for [name, version, source] in &packages {
        let package = json!({"name": name, "version": version, "source": source});
        let Some(mut problem) = add::name_problem(&package, owner, address.as_deref()) else {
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
        problems.push(publish::problem(
            &project.folder.join(MANIFEST).display().to_string(),
            problem,
        ));
    }
    Ok(problems)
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

/// Whether a name of the owner comes from somewhere else than crates.io. Only then it matters where
/// the registry is, and to ask Cargo for that takes time.
fn needs_address(packages: &[[String; 3]], owner: Option<&Owner>) -> bool {
    let is_owned = |name: &str| owner.is_some_and(|owner| owner.owns(name));
    packages
        .iter()
        .any(|[name, _, source]| is_other_registry(source) && is_owned(name))
}

fn lockfile(metadata: &Value) -> PathBuf {
    Path::new(text(metadata, "workspace_root")).join(LOCKFILE)
}

/// Every package in the Cargo.lock of the project that is not from a folder. `known` are those for the
/// chip.
fn locked(metadata: &Value, known: &[[String; 3]]) -> Result<Vec<[String; 3]>, Failure> {
    let file = lockfile(metadata);
    let packages = add::locked(&add::read(&file)?)?;
    let packages: HashSet<_> = packages
        .into_iter()
        .map(|[name, version, source, _]| [name, version, source])
        .filter(|[.., source]| !source.is_empty())
        .collect();
    // The settings for Cargo can name another file. What only build scripts need is not in `known`, but
    // the build then uses this file. A Git address can look different in it.
    let mut known = known.iter().filter(|[.., source]| is_registry(source));
    if let Some([name, version, _]) = known.find(|package| !packages.contains(*package)) {
        return Err(Failure::failed(format!(
            "Cargo uses {}, but {} does not have it. So the names of the packages cannot be compared with {REGISTRY}. Let Cargo use this file",
            visible(&format!("{name} {version}")),
            file.display()
        )));
    }
    let mut packages: Vec<_> = packages.into_iter().collect();
    packages.sort();
    Ok(packages)
}

fn is_registry(source: &str) -> bool {
    !source.is_empty() && !source.starts_with("git+")
}

fn is_other_registry(source: &str) -> bool {
    is_registry(source) && source != CRATES_IO
}

/// The address of the registry in the person's own settings. Those of the project do not count. This is
/// only the address. A project can keep it and replace the source behind it, which nothing here sees.
pub(crate) fn own_address() -> Result<String, Failure> {
    let work = publish::work_folder("build")?;
    let address = publish::address(&work, &work);
    let _ = std::fs::remove_dir_all(&work);
    address?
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
pub fn code_problem(package: &Value, what: &str, address: Option<&str>, why: &str) -> Problem {
    publish::problem(
        SETTINGS,
        format!(
            "{BUILD_SCRIPTS} is \"refuse\", but {} from {} has {what}{why}. Use another package, or take this setting out",
            label(package),
            add::origin(package, address)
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

    fn unit(id: &str, kind: &str, uses: &[usize]) -> Value {
        let uses: Vec<_> = uses.iter().map(|i| json!({"index": i})).collect();
        json!({"pkg_id": id, "target": {"kind": [kind]}, "dependencies": uses})
    }

    fn driver_graph() -> (Value, Value) {
        let metadata = json!({"resolve":{"root":"device","nodes":[
            {"id":"device","deps":[{"name":"auris_drivers","pkg":"helper"}]},
            {"id":"helper","dependencies":["driver"]},
            {"id":"driver","dependencies":["shared"]},
            {"id":"shared","dependencies":[]}
        ]}});
        let mut std = unit("core", "custom-build", &[]);
        std["is_std"] = json!(true);
        let graph = json!({"units":[
            unit("device", "bin", &[1, 4]),
            unit("helper", "lib", &[2]),
            unit("driver", "lib", &[3]),
            unit("shared", "lib", &[6]),
            unit("shared", "lib", &[5]),
            unit("unrelated", "custom-build", &[]),
            std
        ]});
        (graph, metadata)
    }

    #[test]
    fn automatic_drivers_allow_unrelated_build_scripts_and_rust_itself() {
        let (graph, metadata) = driver_graph();
        check_driver_code(&graph, &metadata).unwrap();
    }

    #[test]
    fn automatic_drivers_refuse_host_code_even_when_missing_from_metadata() {
        let (mut graph, metadata) = driver_graph();
        graph["units"][3]["dependencies"] = json!([{"index":5}]);
        for (kind, what) in [
            ("custom-build", "build script"),
            ("proc-macro", "macros"),
            ("lib", "unverified"),
        ] {
            graph["units"][5] = unit("conditional", kind, &[]);
            let problem = check_driver_code(&graph, &metadata).unwrap_err();
            assert!(problem.text.contains(what) && problem.text.contains("conditional"));
        }
    }

    #[test]
    fn automatic_drivers_require_a_complete_build_graph() {
        let (mut graph, metadata) = driver_graph();
        // The shared package was checked via the driver, but the helper did not declare it.
        graph["units"][1]["dependencies"] = json!([{"index":3},{"index":2}]);
        assert!(check_driver_code(&graph, &metadata).is_err());
        graph["units"][1]["dependencies"] = json!([{"index":2}]);
        graph["units"][2]["dependencies"] = json!([{"index":100}]);
        assert!(check_driver_code(&graph, &metadata).is_err());
        graph["units"] = json!([]);
        assert!(check_driver_code(&graph, &metadata).is_err());
    }

    #[test]
    fn units_become_packages_without_the_library_of_rust() {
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
    fn cargo_is_asked_for_the_address_only_if_it_matters() {
        let owner = Owner {
            prefix: "acme-".into(),
            names: Vec::new(),
        };
        let other = "sparse+https://example.com/index/";
        for (name, source, needed) in [
            ("acme-x", other, true),
            ("acme-x", CRATES_IO, false),
            ("tiny", other, false),
        ] {
            let packages = [[name, "1.0.0", source].map(str::to_owned)];
            assert_eq!(needs_address(&packages, Some(&owner)), needed, "{name}");
            assert!(!needs_address(&packages, None));
        }
    }
}
