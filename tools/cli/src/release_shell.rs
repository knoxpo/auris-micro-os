//! What a release does with the shell of the program. No release has an open one, whichever command makes it:
//! the compiler gets another feature of `auris` for it, and the finished program is checked for its mark.

use std::fs;

use auris_board::{SETTINGS, Shell};
use auris_shell::Kind;
use toml_edit::Document;

use crate::{output::Failure, packages::Packages, project::Project, prompt};

const QUESTION: &str = "The program has a shell. What does a release do with it?";
const HOW: &str = "`auris ota key <name>-shell --id 2` makes one, and prints the line for `shell::Access` in the program";

/// The features that only `auris.toml` chooses, through [`features`].
const CHOSEN: [&str; 3] = ["shell-signed", "shell-control", "shell-off"];

/// Refuses a Cargo.toml that names one of those. In a release, it would win over `auris.toml`, and a
/// development build would have another shell than anybody expects.
pub fn check_features(packages: &Packages) -> Result<(), Failure> {
    let named = CHOSEN.iter().find(|feature| {
        let mut both = [crate::packages::SYSTEM, "auris-start-esp32"].iter();
        both.any(|package| packages.has_feature(package, feature))
    });
    match named {
        None => Ok(()),
        Some(feature) => Err(Failure::failed(format!(
            "a Cargo.toml asks for the feature {feature} of Auris. Remove it there. Only [services.shell] in {SETTINGS} chooses what a release does with the shell"
        ))),
    }
}

/// What `auris.toml` says. If it says nothing, a person has to choose, and the answer goes there.
pub fn choose(project: &mut Project) -> Result<Shell, Failure> {
    if let Some(shell) = project.files.shell {
        return Ok(shell);
    }
    if !prompt::allowed() {
        return Err(Failure::failed(format!(
            "this program has a shell, and {SETTINGS} does not say what a release does with it. Add these two lines, or \"off\" for a release without a shell:\n\n[services.shell]\nrelease = \"signed\"\n\nWith \"signed\", only the owner of a key can use it. {HOW}"
        )));
    }
    let item = |name: &str, about: &str| (name.to_owned(), name.to_owned(), about.to_owned());
    let answer = prompt::select(
        QUESTION,
        &[
            item("signed", "only the owner of a key can use it"),
            item("off", "it has no shell"),
        ],
        None,
    )?;
    write(project, &answer)?;
    let again = crate::project::find(&project.folder)?;
    *project = again;
    project
        .files
        .shell
        .ok_or_else(|| Failure::failed(format!("cannot find the answer in {SETTINGS} again")))
}

/// Adds the answer, and leaves everything else in the file as it is.
fn write(project: &Project, answer: &str) -> Result<(), Failure> {
    let file = project.folder.join(SETTINGS);
    let failed = |what: &str, e: String| {
        Failure::failed(format!(
            "cannot {what} {}: {e}. Add `release = \"{answer}\"` to [services.shell] there",
            file.display()
        ))
    };
    let text = fs::read_to_string(&file).map_err(|e| failed("read", e.to_string()))?;
    let text = with_answer(&text, answer).map_err(|e| failed("change", e.into()))?;
    fs::write(&file, text).map_err(|e| failed("write", e.to_string()))
}

/// Changes the text itself, so that comments and order stay. The result is read again, because not every way
/// to write a table is known here.
fn with_answer(text: &str, answer: &str) -> Result<String, &'static str> {
    let line = format!("release = \"{answer}\"\n");
    let before: Document<&str> = Document::parse(text).map_err(|_| "it is not valid TOML")?;
    let shell = before
        .get("services")
        .and_then(|services| services.as_table_like()?.get("shell"));
    let after = match shell {
        None => {
            let end = if text.ends_with('\n') { "" } else { "\n" };
            format!("{text}{end}\n[services.shell]\n{line}")
        }
        // Below the line with the name of the table.
        Some(shell) => {
            let name = shell.span().map_or(0, |span| span.start);
            let end = text[name..].find('\n').map(|n| name + n + 1);
            match end {
                Some(end) => format!("{}{line}{}", &text[..end], &text[end..]),
                None => format!("{text}\n{line}"),
            }
        }
    };
    let read = Document::parse(after.as_str()).ok();
    let found = read.and_then(|document| {
        let services = document.get("services")?.as_table_like()?;
        let release = services.get("shell")?.as_table_like()?.get("release")?;
        Some(release.as_str() == Some(answer))
    });
    match found {
        Some(true) => Ok(after),
        _ => Err("it is written in a way that this command does not know"),
    }
}

/// The features of `auris` that make this of the shell.
pub fn features(shell: Shell) -> &'static [&'static str] {
    match shell {
        Shell::Off => &["shell-off"],
        Shell::Signed { control: false } => &["shell-signed"],
        Shell::Signed { control: true } => &["shell-signed", "shell-control"],
    }
}

/// Refuses a program with a shell that no release may have. `wanted` is what the project has chosen, if this
/// build knows it.
pub fn check(found: Option<Kind>, wanted: Option<Shell>) -> Result<(), Failure> {
    let problem = match (found, wanted) {
        (Some(Kind::Open), None) => {
            "this program has a shell that is open to whoever has the cable, so it cannot be a release. It is a development build. `auris build --release` makes one for a release"
        }
        (Some(Kind::Open), Some(_)) => {
            "this release has a shell that is open to whoever has the cable. The program or one of its packages starts it without `shell::over_cable` and `update::with_shell`. Use those, so that `auris` can close it"
        }
        (Some(Kind::WithoutKey), _) => {
            return Err(Failure::failed(format!(
                "nobody could use the shell of this release, because `keys` of its `shell::Access` is empty. {HOW}. Or say `release = \"off\"` in {SETTINGS}"
            )));
        }
        (Some(Kind::Signed), Some(Shell::Off)) => {
            "this release has a shell, although auris.toml says that it has none. The program or one of its packages starts it without `shell::over_cable` and `update::with_shell`. Use those, so that `auris` can leave it out"
        }
        (Some(Kind::Signed) | None, _) => return Ok(()),
    };
    Err(Failure::failed(problem))
}

/// For people.
pub fn text(found: Option<Kind>) -> Option<&'static str> {
    Some(match found? {
        Kind::Open => "open to whoever has the cable",
        Kind::WithoutKey => "closed to everybody, because it has no key",
        Kind::Signed => "only for the owner of a key",
    })
}

/// For JSON.
pub fn word(found: Option<Kind>) -> &'static str {
    match found {
        None => "none",
        Some(Kind::Open) => "open",
        Some(Kind::WithoutKey) => "without-key",
        Some(Kind::Signed) => "signed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_goes_into_the_file_and_changes_nothing_else() {
        let app = "# Mine\nschema = 1\n\n[app]\nprofile = \"micro\" # small\nboard = \"b.toml\"\n";
        for (before, after) in [
            (
                app.to_owned(),
                format!("{app}\n[services.shell]\nrelease = \"signed\"\n"),
            ),
            (
                format!("{app}\n[services.power]\nsource = \"mains\"\n"),
                format!(
                    "{app}\n[services.power]\nsource = \"mains\"\n\n[services.shell]\nrelease = \"signed\"\n"
                ),
            ),
            (
                format!("{app}\n[services.shell]\ncommands = [\"look\"]\n"),
                format!("{app}\n[services.shell]\nrelease = \"signed\"\ncommands = [\"look\"]\n"),
            ),
        ] {
            assert_eq!(with_answer(&before, "signed").unwrap(), after);
        }
        for strange in [
            "services = 1",
            "services = { shell = {} }",
            "a = [",
            "services.shell.commands = [\"look\"]\n",
        ] {
            assert!(with_answer(strange, "off").is_err(), "{strange}");
        }
    }

    #[test]
    fn only_a_closed_shell_with_a_key_is_a_release() {
        let signed = Some(Shell::Signed { control: false });
        for wanted in [None, signed, Some(Shell::Off)] {
            assert!(check(None, wanted).is_ok());
            for kind in [Kind::Open, Kind::WithoutKey] {
                assert!(check(Some(kind), wanted).is_err(), "{kind:?} {wanted:?}");
            }
        }
        assert!(check(Some(Kind::Signed), signed).is_ok());
        // `auris ota sign --file` does not know what was wanted.
        assert!(check(Some(Kind::Signed), None).is_ok());
        assert!(check(Some(Kind::Signed), Some(Shell::Off)).is_err());
    }
}
