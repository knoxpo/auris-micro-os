//! Where the packages of a project come from, and which of them run code on this computer. `auris
//! build` looks at this before Cargo compiles anything or runs a build script, with the rules of
//! `auris add`. The reasons are in proposals/private-registry.md.

use std::{collections::HashSet, path::Path};

use auris_board::{BUILD_SCRIPTS, Problem, SETTINGS};
use serde_json::{Value, json};

use crate::{
    add::{self, CRATES_IO, LOCKFILE, MANIFEST, Systems, label},
    build,
    output::{Failure, print_error},
    packages::Packages,
    project::Project,
    publish::{self, Owner, REGISTRY, list, text, visible},
};

/// Refuses a package of somebody else that has a name of the registry or of Auris itself, and code
/// for this computer if the project does not want any. `metadata` is what Cargo knows about the
/// program. `arguments` are for asking Cargo in the same way once more.
pub fn check(
    here: &Path,
    project: &Project,
    metadata: &Value,
    arguments: &[String],
    json: bool,
) -> Result<(), Failure> {
    let mut problems = check_names(here, project, metadata, json)?;
    if project.files.refuses_build_scripts {
        // `metadata` has only the packages for the chip. A build script can have others.
        let manifest = project.folder.join(MANIFEST);
        let all = add::metadata(&project.folder, &manifest, Systems::Used, arguments)?;
        let mut code: Vec<_> = with_code(&all, list(&all, "packages")).collect();
        code.sort_by_key(|(package, _)| label(package));
        let private = |p: &&Value| is_other_registry(text(p, "source"));
        let address = match code.iter().any(|(p, _)| private(p)) {
            true => own_address().ok(),
            false => None,
        };
        problems.extend(code.into_iter().map(|(package, what)| {
            let users = users(&all, text(package, "id"));
            code_problem(package, what, address.as_deref(), &users)
        }));
    }
    build::refuse(problems)
        .map_err(|failure| failure.with_hint("Nothing was compiled, and no build script ran"))
}

/// Cargo.lock has what every system can use, and a build script too. So nothing has to be asked for.
fn check_names(
    here: &Path,
    project: &Project,
    metadata: &Value,
    json: bool,
) -> Result<Vec<Problem>, Failure> {
    let checkout = publish::checkout(here)?;
    let owner = checkout.map(|checkout| checkout.owner()).transpose()?;
    let mut packages: Vec<_> = list(metadata, "packages")
        .filter(|p| is_registry(text(p, "source")))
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
    let address = if needs_address(&packages, owner.as_ref()) {
        let hint = "The program has packages with names of the registry, and nothing says whether they come from yours";
        Some(own_address().map_err(|failure| failure.with_hint(hint))?)
    } else {
        None
    };
    let manifest = project.folder.join(MANIFEST).display().to_string();
    let problems = packages.iter().filter_map(|[name, version, source]| {
        let package = json!({"name": name, "version": version, "source": source});
        add::name_problem(&package, owner.as_ref(), address.as_deref())
    });
    Ok(problems
        .map(|text| publish::problem(&manifest, text))
        .collect())
}

/// Whether a name of the owner comes from somewhere else than crates.io. Only then it matters where
/// the registry is, and to ask Cargo for that takes time.
fn needs_address(packages: &[[String; 3]], owner: Option<&Owner>) -> bool {
    let is_owned = |name: &str| owner.is_some_and(|owner| owner.owns(name));
    packages
        .iter()
        .any(|[name, _, source]| is_other_registry(source) && is_owned(name))
}

/// Every package from a registry in the Cargo.lock that Cargo uses. `known` are those for the chip.
fn locked(metadata: &Value, known: &[[String; 3]]) -> Result<Vec<[String; 3]>, Failure> {
    let file = Path::new(text(metadata, "workspace_root")).join(LOCKFILE);
    let packages = add::locked(&add::read(&file)?)?;
    let packages: HashSet<_> = packages
        .into_iter()
        .map(|[name, version, source, _]| [name, version, source])
        .filter(|[.., source]| is_registry(source))
        .collect();
    // The settings for Cargo can name another file.
    if let Some([name, version, _]) = known.iter().find(|package| !packages.contains(*package)) {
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

/// The address of the registry in the person's own settings. Those of the project do not count.
fn own_address() -> Result<String, Failure> {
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

pub fn code_problem(
    package: &Value,
    what: &str,
    address: Option<&str>,
    users: &[String],
) -> Problem {
    let used_by = match users {
        [] => String::new(),
        users => format!(" It is used by {}.", users.join(", ")),
    };
    publish::problem(
        SETTINGS,
        format!(
            "{BUILD_SCRIPTS} is \"refuse\", but {} from {} has {what}, which would run on this computer.{used_by} Use another package, or take this setting out",
            label(package),
            add::origin(package, address)
        ),
    )
}

/// The names of the packages that depend on this one.
fn users(metadata: &Value, id: &str) -> Vec<String> {
    let nodes = list(&metadata["resolve"], "nodes");
    let users: HashSet<_> = nodes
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
