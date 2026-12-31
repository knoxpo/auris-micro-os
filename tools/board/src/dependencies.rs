//! Where the packages are that a project names in its Cargo.toml. Only Cargo knows that. It reads files for
//! it, and runs nothing of a package.

use std::{
    env,
    path::Path,
    process::{Command, Output},
};

use crate::json::Json;

/// A package that the project itself names, so its programs can use it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependency {
    pub package: String,
    /// What Rust code calls it.
    pub crate_name: String,
    /// The path of its Cargo.toml.
    pub manifest: String,
}

/// The arguments for Cargo that make it say what [`answer`] reads. The project has to be the
/// current folder.
pub const QUESTION: [&str; 2] = ["metadata", "--format-version=1"];

/// Reads the answer of Cargo. Leaves out packages that are only for tests or build scripts.
fn dependencies(answer: &str) -> Option<Vec<Dependency>> {
    let answer = Json::read(answer)?;
    let resolve = answer.get("resolve")?;
    let root = resolve.text("root")?;
    let nodes = resolve.list("nodes")?;
    let packages = answer.list("packages")?;
    let find = |list: &'static str, id: &str| {
        let list = if list == "nodes" { nodes } else { packages };
        list.iter().find(|item| item.text("id") == Some(id))
    };
    let mut found = Vec::new();
    for dependency in find("nodes", root)?.list("deps")? {
        let kinds = dependency.list("dep_kinds")?;
        if !kinds.iter().any(|k| k.get("kind") == Some(&Json::Null)) {
            continue;
        }
        let package = find("packages", dependency.text("pkg")?)?;
        found.push(Dependency {
            package: package.text("name")?.into(),
            crate_name: dependency.text("name")?.into(),
            manifest: package.text("manifest_path")?.into(),
        });
    }
    Some(found)
}

/// Asks the Cargo that runs this, without the network and without a change of Cargo.lock. `target` is that
/// of the program, because Cargo may have the packages of no other system here.
pub(crate) fn ask(folder: &Path, target: &str) -> Result<Vec<Dependency>, String> {
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = Command::new(cargo)
        .current_dir(folder)
        .args(QUESTION)
        .args(["--offline", "--locked", "--filter-platform", target])
        .output()
        .map_err(|e| format!("cannot start Cargo: {e}"))?;
    answer(&output)
}

/// The packages in what Cargo said, or why it said nothing useful.
pub fn answer(output: &Output) -> Result<Vec<Dependency>, String> {
    if !output.status.success() {
        let errors = String::from_utf8_lossy(&output.stderr);
        // The first line that says what is wrong.
        let first = errors.lines().find_map(|line| line.strip_prefix("error: "));
        return Err(first.unwrap_or("Cargo gives no reason").to_owned());
    }
    let answer = String::from_utf8_lossy(&output.stdout);
    dependencies(&answer).ok_or_else(|| "this version of Cargo answers in an unknown way".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_project_names_for_its_programs_is_found() {
        let answer = r#"{"packages": [
            {"id": "me", "name": "me", "manifest_path": "/me/Cargo.toml"},
            {"id": "a 1", "name": "old-name", "manifest_path": "/a/Cargo.toml"},
            {"id": "a 2", "name": "old-name", "manifest_path": "/a2/Cargo.toml"},
            {"id": "b", "name": "b", "manifest_path": "/b/Cargo.toml"},
            {"id": "c", "name": "c", "manifest_path": "/c/Cargo.toml"}
        ], "resolve": {"root": "me", "nodes": [
            {"id": "a 2", "deps": [{"name": "c", "pkg": "c", "dep_kinds": [{"kind": null}]}]},
            {"id": "me", "deps": [
                {"name": "new_name", "pkg": "a 2", "dep_kinds": [{"kind": "dev"}, {"kind": null}]},
                {"name": "b", "pkg": "b", "dep_kinds": [{"kind": "build"}, {"kind": "dev"}]}
            ]}
        ]}}"#;
        let expected = Dependency {
            package: "old-name".into(),
            crate_name: "new_name".into(),
            manifest: "/a2/Cargo.toml".into(),
        };
        assert_eq!(dependencies(answer), Some(vec![expected]));
        // A folder that holds only other packages.
        let none = answer.replace("\"root\": \"me\"", "\"root\": null");
        assert_eq!(dependencies(&none), None);
    }
}
