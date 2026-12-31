//! The shell: `[services.shell]` in the settings, which says what a release makes of it. A development build
//! does not look at it.

use std::fmt;

use crate::{Problem, toml::Section};

const RELEASE: &str = "release";
const COMMANDS: &str = "commands";
const LOOK: &str = "look";
const CONTROL: &str = "control";
/// Known words for groups that do not work yet.
const PLANNED: [&str; 3] = ["pins", "settings", "files"];

/// What a release makes of the shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shell {
    /// It has none.
    Off,
    /// It runs only what the owner of a key has signed.
    Signed {
        /// Whether the built-in commands that change something are there: `restart` and `priority`.
        control: bool,
    },
}

/// As the settings have it.
impl fmt::Display for Shell {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::Off => "off",
            Self::Signed { control: false } => "signed, with the commands look",
            Self::Signed { control: true } => "signed, with the commands look and control",
        })
    }
}

impl Shell {
    /// None if nobody has decided it yet.
    pub fn read(section: &Section) -> Result<Option<Self>, Problem> {
        section.only(&[RELEASE, COMMANDS])?;
        let refuse = |key, text| Err(section.problem(key, None, text));
        let control = if section.has(COMMANDS) {
            let groups = section.texts(COMMANDS)?;
            for group in &groups {
                if PLANNED.contains(group) {
                    let text = format!(
                        "the group {group} of commands is planned and does not work yet. Remove it"
                    );
                    return refuse(COMMANDS, text);
                }
                if ![LOOK, CONTROL].contains(group) {
                    let text = format!(
                        "there is no group {group} of built-in commands. Use {LOOK}, or {LOOK} and {CONTROL}. The commands of the program are always there"
                    );
                    return refuse(COMMANDS, text);
                }
            }
            if !groups.contains(&LOOK) {
                let text = format!(
                    "{COMMANDS} always has {LOOK}, because `auris shell` needs `help`. Add it"
                );
                return refuse(COMMANDS, text);
            }
            groups.contains(&CONTROL)
        } else {
            false
        };
        if !section.has(RELEASE) {
            return Ok(None);
        }
        match section.text(RELEASE)? {
            "off" if section.has(COMMANDS) => refuse(
                COMMANDS,
                format!("a release without a shell has no commands. Remove {COMMANDS}"),
            ),
            "off" => Ok(Some(Self::Off)),
            "signed" => Ok(Some(Self::Signed { control })),
            "open" => refuse(
                RELEASE,
                "a release has no open shell. Use signed or off. A development build is always open"
                    .into(),
            ),
            other => refuse(
                RELEASE,
                format!("{RELEASE} is signed or off, and not {other}"),
            ),
        }
    }
}
