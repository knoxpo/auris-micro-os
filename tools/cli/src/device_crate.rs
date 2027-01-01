//! `auris-device` has to be there only once in a program. Auris brings it from Git or from a folder, and a
//! driver from the registry asks for the copy of the registry. An entry in [patch] puts the one of Auris in
//! its place. `auris new` and `auris add` write the entry, and `auris build` checks it. The reasons are in
//! proposals/device-classes.md.

use std::{collections::BTreeMap, fs, path::Path};

use auris_board::Problem;
use serde_json::Value;
use toml_edit::{Document, Item, TableLike};

use crate::{
    output::{Failure, string},
    packages::SYSTEM,
    publish::{self, list, text, visible},
};

pub const NAME: &str = "auris-device";
/// The address of the registry, for a new project. `auris add` writes the one that Cargo has.
pub const INDEX: &str = "sparse+https://pkg.auris.knoxpo.com/index/";

/// What says where a dependency comes from.
const PLACE: [&str; 5] = ["path", "git", "tag", "rev", "branch"];
type Place = BTreeMap<&'static str, String>;

/// An entry of [patch] for `auris-device`.
struct Entry {
    /// The address that it replaces.
    source: String,
    place: Place,
    line: Option<usize>,
}

fn parse(manifest: &str) -> Option<Document<String>> {
    manifest.parse().ok()
}

fn place(dependency: &dyn TableLike) -> Place {
    let found = PLACE.into_iter().filter_map(|key| {
        let value = dependency.get(key)?.as_str()?;
        Some((key, value.to_owned()))
    });
    found.collect()
}

/// The place that `auris-device` has to come from: that of `auris` in this Cargo.toml. None if it does not
/// say, such as in a package of a larger workspace.
fn expected(manifest: &Document<String>) -> Option<Place> {
    fn auris(of: Option<&Item>) -> Option<&dyn TableLike> {
        let table = of?.as_table_like()?;
        // An entry of [patch] can also have the name of the package.
        let found = table.get("auris").or_else(|| table.get(SYSTEM))?;
        found.as_table_like()
    }
    let mut found = auris(manifest.get("dependencies"))?;
    if found.get("workspace").is_some() {
        let workspace = manifest.get("workspace")?.as_table_like()?;
        found = auris(workspace.get("dependencies"))?;
    }
    // A [patch] that puts another auris in this one's place says where it really comes from.
    if let Some(git) = found.get("git").and_then(Item::as_str) {
        let patch = manifest.get("patch").and_then(Item::as_table_like);
        let trim = |url: &str| url.trim_end_matches('/').to_owned();
        let patched = patch.and_then(|patch| {
            let mut sources = patch.iter();
            sources.find_map(|(source, packages)| {
                (trim(source) == trim(git)).then(|| auris(Some(packages)))?
            })
        });
        found = patched.unwrap_or(found);
    }
    let mut place = place(found);
    if let Some(path) = place.get_mut("path") {
        // From <repository>/crates/auris to <repository>/crates/device.
        *path = format!("{}device", path.strip_suffix("auris")?);
    }
    (!place.is_empty()).then_some(place)
}

fn entries(manifest: &Document<String>) -> Vec<Entry> {
    let patch = manifest.get("patch").and_then(Item::as_table_like);
    let sources = patch.into_iter().flat_map(TableLike::iter);
    sources
        .filter_map(|(source, packages)| {
            let entry = packages.as_table_like()?.get(NAME)?;
            let line = entry
                .span()
                .map(|span| manifest.raw()[..span.start].matches('\n').count() + 1);
            Some(Entry {
                source: source.to_owned(),
                place: entry.as_table_like().map(place).unwrap_or_default(),
                line,
            })
        })
        .collect()
}

/// The line of the entry, as it is written into Cargo.toml.
fn line(place: &Place) -> String {
    let parts: Vec<_> = PLACE
        .into_iter()
        .filter_map(|key| Some(format!("{key} = {}", string(place.get(key)?))))
        .collect();
    format!("{NAME} = {{ {} }}", parts.join(", "))
}

fn header(address: &str) -> String {
    format!("[patch.{}]", string(address))
}

/// The entry for a project whose `auris` comes from `dependency`, such as `tag = "v1", git = "..."`.
pub fn new_entry(dependency: &str) -> String {
    let manifest = parse(&format!("[dependencies]\nauris = {{ {dependency} }}\n"));
    let place = manifest.as_ref().and_then(expected).unwrap_or_default();
    format!("{}\n{}\n", header(INDEX), line(&place))
}

/// This Cargo.toml with the entry for this address. None if it has one already, or if it does not say where
/// `auris` comes from.
pub fn with_entry(manifest: &str, address: &str) -> Option<String> {
    let parsed = parse(manifest)?;
    if entries(&parsed).iter().any(|e| e.source == address) {
        return None;
    }
    let line = line(&expected(&parsed)?);
    let header = header(address);
    let mut out = String::new();
    let mut done = false;
    for text in manifest.lines() {
        out += text;
        out.push('\n');
        // Such a table can be there for another package.
        if !done && text.trim() == header {
            out += &line;
            out.push('\n');
            done = true;
        }
    }
    if !done {
        out += &format!(
            "\n# One copy of {NAME} for Auris and for the drivers from the registry.\n{header}\n{line}\n"
        );
    }
    Some(out)
}

/// Whether two places are the same. A folder can be written in more than one way.
fn same(folder: &Path, a: &Place, b: &Place) -> bool {
    let plain = |place: &Place| {
        let mut place = place.clone();
        if let Some(path) = place.get_mut("path") {
            let full = folder.join(&*path);
            let full = full.canonicalize().unwrap_or(full);
            *path = full.display().to_string();
        }
        if let Some(git) = place.get_mut("git") {
            *git = git.trim_end_matches('/').to_owned();
        }
        place
    };
    plain(a) == plain(b)
}

/// The entries of this Cargo.toml that name another place than that of `auris`.
fn wrong_entries(folder: &Path, manifest: &str) -> Vec<Problem> {
    let Some(parsed) = parse(manifest) else {
        // Cargo says what is wrong.
        return Vec::new();
    };
    let Some(expected) = expected(&parsed) else {
        return Vec::new();
    };
    let file = folder.join("Cargo.toml").display().to_string();
    entries(&parsed)
        .into_iter()
        .filter(|entry| !same(folder, &entry.place, &expected))
        .map(|entry| Problem {
            file: file.clone(),
            line: entry.line,
            code: None,
            text: format!(
                "{NAME} does not come from the same place as auris, so the program would have two copies of it. Change this line to: {}",
                line(&expected)
            ),
        })
        .collect()
}

/// Before a build. A folder without a Cargo.toml is for Cargo to report.
pub fn check_entry(folder: &Path) -> Result<(), Failure> {
    let manifest = fs::read_to_string(folder.join("Cargo.toml")).unwrap_or_default();
    publish::refuse(wrong_entries(folder, &manifest))
}

fn is_registry(source: &str) -> bool {
    source.starts_with("registry+") || source.starts_with("sparse+")
}

/// The address of the registry if a package in what `cargo metadata` found asks one for `auris-device`.
pub fn needs_entry(metadata: &Value, address: &str) -> bool {
    list(metadata, "packages").any(|package| {
        // Not Auris itself, and not a path dependency, which names a registry only for when it is published.
        list(package, "dependencies").any(|d| {
            text(d, "name") == NAME && !text(d, "source").is_empty() && d["registry"] == address
        })
    })
}

/// Why the program would have more than one copy. `metadata` is what `cargo metadata` found, and `manifest`
/// the Cargo.toml that it was for.
fn second_copy(metadata: &Value, folder: &Path, manifest: &str) -> Option<String> {
    let copies: Vec<_> = list(metadata, "packages")
        .filter(|p| text(p, "name") == NAME)
        .collect();
    let from_registry = copies.iter().find(|p| is_registry(text(p, "source")));
    let Some(copy) = from_registry else {
        if copies.len() < 2 {
            return None;
        }
        let places: Vec<_> = copies.iter().map(|p| visible(text(p, "id"))).collect();
        return Some(format!(
            "the program has two copies of {NAME}: {}. A driver with one does not fit a program with the other. Take out the dependency that brings the second one. A program uses {NAME} as auris::device",
            places.join(" and ")
        ));
    };
    // Auris brings its own. So with only one, this Auris is from before there was auris-device.
    if copies.len() == 1 {
        let wanted = visible(text(copy, "version"));
        return Some(format!(
            "a package needs {NAME} {wanted}, and this Auris does not have {NAME}. Update Auris, or use an older version of the package"
        ));
    }
    let source = text(copy, "source");
    let address = source.strip_prefix("registry+").unwrap_or(source);
    let users: Vec<_> = list(metadata, "packages")
        .filter(|p| {
            list(p, "dependencies").any(|d| {
                text(d, "name") == NAME && !text(d, "source").is_empty() && d["kind"] != "dev"
            })
        })
        .map(|p| visible(&format!("{} {}", text(p, "name"), text(p, "version"))))
        .collect();
    let users = match users.is_empty() {
        true => "a package".into(),
        false => users.join(" and "),
    };
    let parsed = parse(manifest)?;
    if entries(&parsed).iter().any(|e| e.source == address) {
        let wanted = visible(text(copy, "version"));
        return Some(format!(
            "{users} needs {NAME} {wanted}, which this Auris does not have. Update Auris, or use an older version of the package"
        ));
    }
    let file = folder.join("Cargo.toml").display().to_string();
    let lines = match expected(&parsed) {
        Some(place) => format!("\n{}\n{}", header(address), line(&place)),
        None => format!(
            "\n{}\nand in it {NAME} from the same place as auris",
            header(address)
        ),
    };
    Some(format!(
        "{users} takes {NAME} from a registry, so the program would have a second copy of it, beside that of Auris. Add these lines to {file}:{lines}"
    ))
}

pub fn check_one_copy(metadata: &Value, folder: &Path, manifest: &str) -> Result<(), Failure> {
    match second_copy(metadata, folder, manifest) {
        Some(text) => Err(Failure::failed(text)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const GIT: &str = "[dependencies]\nauris = { git = \"https://example.com/auris\", tag = \"v2\", features = [\"esp32\"] }\n";
    const ADDRESS: &str = "sparse+https://packages.example.com/index/";

    #[test]
    fn the_entry_names_the_place_of_auris() {
        let added = with_entry(GIT, ADDRESS).unwrap();
        assert!(
            added.ends_with("[patch.\"sparse+https://packages.example.com/index/\"]\nauris-device = { git = \"https://example.com/auris\", tag = \"v2\" }\n"),
            "{added}"
        );
        assert!(added.starts_with(GIT));
        // Once is enough, and what it wrote is right.
        assert_eq!(with_entry(&added, ADDRESS), None);
        assert!(wrong_entries(Path::new("/p"), &added).is_empty());
        // A table that is there for another package gets the line.
        let other = format!("{GIT}{}\nx = {{ path = \"x\" }}\n", header(ADDRESS));
        let added = with_entry(&other, ADDRESS).unwrap();
        assert!(parse(&added).is_some(), "{added}");
        assert_eq!(entries(&parse(&added).unwrap()).len(), 1);
        let path = new_entry("path = \"/os/crates/auris\"");
        assert_eq!(
            path,
            format!(
                "{}\nauris-device = {{ path = \"/os/crates/device\" }}\n",
                header(INDEX)
            )
        );
        let workspace = "[dependencies]\nauris.workspace = true\n[workspace.dependencies]\nauris = { path = \"crates/auris\" }\n";
        assert!(
            with_entry(workspace, ADDRESS)
                .unwrap()
                .contains("path = \"crates/device\"")
        );
        // Without `auris`, nothing says where it has to come from.
        assert_eq!(with_entry("[dependencies]\n", ADDRESS), None);
    }

    #[test]
    fn another_tag_is_refused_and_the_line_is_named() {
        let added = with_entry(GIT, ADDRESS).unwrap();
        let wrong = added.replace("tag = \"v2\" }", "tag = \"v1\" }");
        let found = wrong_entries(Path::new("/p"), &wrong);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].line, Some(6), "{wrong}");
        assert!(found[0].text.contains("tag = \"v2\""), "{}", found[0].text);
        for other in ["example.com/fork", "example.com/auris\", branch = \"x"] {
            let wrong = added.replacen("example.com/auris\", tag = \"v2\" }", other, 1);
            let wrong = format!(
                "{GIT}[patch.\"a\"]\nauris-device = {{ git = \"https://{other}\", tag = \"v2\" }}\n{wrong}"
            );
            assert!(!wrong_entries(Path::new("/p"), &wrong).is_empty() || parse(&wrong).is_none());
        }
        let folder = format!("{GIT}[patch.\"a\"]\nauris-device = {{ path = \"x\" }}\n");
        assert_eq!(wrong_entries(Path::new("/p"), &folder).len(), 1);
        let slash = added.replace("auris\", tag = \"v2\" }", "auris/\", tag = \"v2\" }");
        assert!(wrong_entries(Path::new("/p"), &slash).is_empty());
    }

    #[test]
    fn a_patch_of_auris_says_where_it_comes_from() {
        let local = format!(
            "{GIT}[patch.\"https://example.com/auris/\"]\nauris = {{ path = \"/os/crates/auris\" }}\nauris-device = {{ path = \"/os/crates/device\" }}\n[patch.\"a\"]\nauris-device = {{ path = \"/os/crates/device\" }}\n"
        );
        assert_eq!(wrong_entries(Path::new("/p"), &local), []);
        let added = with_entry(&local, ADDRESS).unwrap();
        assert!(
            added.ends_with("auris-device = { path = \"/os/crates/device\" }\n"),
            "{added}"
        );
    }

    fn metadata(copies: &[(&str, &str)]) -> Value {
        let mut packages: Vec<_> = copies
            .iter()
            .map(|(source, version)| {
                let source = (!source.is_empty()).then_some(*source);
                json!({"name": NAME, "id": format!("{source:?}"), "version": version, "source": source, "dependencies": []})
            })
            .collect();
        packages.push(
            json!({"name": "acme-x", "version": "1.0.0", "dependencies": [
                {"name": NAME, "source": ADDRESS, "registry": ADDRESS, "kind": null},
            ]}),
        );
        json!({"packages": packages})
    }

    #[test]
    fn a_second_copy_says_what_to_do() {
        let folder = Path::new("/p");
        let said = |copies: &[(&str, &str)], manifest: &str| {
            second_copy(&metadata(copies), folder, manifest)
        };
        let git = "git+https://example.com/auris?tag=v2#1";
        assert_eq!(said(&[(git, "0.1.0")], GIT), None);
        assert_eq!(said(&[("", "0.1.0")], GIT), None);
        let two = [(git, "0.1.0"), (ADDRESS, "0.2.0")];
        let missing = said(&two, GIT).unwrap();
        assert!(
            missing.contains("acme-x 1.0.0")
                && missing.contains(&header(ADDRESS))
                && missing.contains(
                    "auris-device = { git = \"https://example.com/auris\", tag = \"v2\" }"
                ),
            "{missing}"
        );
        let newer = said(&two, &with_entry(GIT, ADDRESS).unwrap()).unwrap();
        assert!(newer.contains("Update Auris"), "{newer}");
        // One copy, but from the registry: then Auris has none, and no line in Cargo.toml would help.
        let old = said(&[(ADDRESS, "0.2.0")], GIT).unwrap();
        assert!(
            old.contains("Update Auris") && !old.contains("[patch"),
            "{old}"
        );
        let others = said(&[(git, "0.1.0"), ("", "0.1.0")], GIT).unwrap();
        assert!(others.contains("two copies"), "{others}");
        assert!(needs_entry(&metadata(&[]), ADDRESS));
        assert!(!needs_entry(&metadata(&[]), INDEX));
        let folder_dependency = json!({"packages": [{"dependencies": [
            {"name": NAME, "source": null, "registry": ADDRESS},
        ]}]});
        assert!(!needs_entry(&folder_dependency, ADDRESS));
    }
}
