//! The folder that somebody is in, in the tree of names. The device takes only whole paths and remembers no folder,
//! so this side does, and makes the whole path before the line is sent. It knows no terminal and no device.

use std::ops::Range;

use super::link::Command;

pub const CD: &str = "cd";
pub const PWD: &str = "pwd";
const CD_HELP: &str = "Goes to a folder of the tree, such as /sys or ..";
const PWD_HELP: &str = "Shows the folder";

/// A command of `auris::tree!` or `auris::storage!`.
struct Known {
    name: &'static str,
    arguments: &'static str,
    help: &'static str,
    /// So many of its arguments are paths, from the first one on.
    paths: usize,
    changes: bool,
}

const fn known(
    name: &'static str,
    arguments: &'static str,
    help: &'static str,
    paths: usize,
    changes: bool,
) -> Known {
    Known {
        name,
        arguments,
        help,
        paths,
        changes,
    }
}

/// The program can have a command of its own with such a name, and that gets its text unchanged. So the arguments
/// and the help have to be the same too. A test compares them with the source.
const KNOWN: [Known; 8] = [
    known(
        "ls",
        "<folder>",
        "Lists a folder, such as / or /sys",
        1,
        false,
    ),
    known(
        "cat",
        "<path>",
        "Shows a value or a file, such as /sys/uptime",
        1,
        false,
    ),
    known("stat", "<path>", "Says what has this name", 1, false),
    known(
        "write",
        "<file> <text>",
        "Gives a file this text as its whole content",
        1,
        true,
    ),
    known(
        "cp",
        "<from> <to>",
        "Copies a file, over another one if it is there",
        2,
        true,
    ),
    known(
        "mv",
        "<from> <to>",
        "Moves or renames in one volume",
        2,
        true,
    ),
    known("rm", "<path>", "Deletes a file or an empty folder", 1, true),
    known("mkdir", "<folder>", "Makes a folder", 1, true),
];

/// The folders in `/`. Any other name there is that of a volume, as in `data/a.txt`.
const TOP: [&str; 5] = ["boot", "dev", "mnt", "proc", "sys"];

fn find(commands: &[Command], name: &str) -> Option<&'static Known> {
    let theirs = commands
        .iter()
        .find(|c| c.app.is_empty() && c.name == name)?;
    KNOWN.iter().find(|known| {
        (known.name, known.arguments, known.help)
            == (name, theirs.arguments.as_str(), theirs.help.as_str())
    })
}

/// `cd` and `pwd`, if the program has the tree, and nothing of its own with that name.
pub fn own(commands: &[Command]) -> Vec<Command> {
    if find(commands, "stat").is_none() {
        return Vec::new();
    }
    let own = [(CD, "<folder>", CD_HELP), (PWD, "", PWD_HELP)];
    let is_free = |name: &str| commands.iter().all(|c| c.name != name && c.app != name);
    let own = own.into_iter().filter(|(name, ..)| is_free(name));
    own.map(|(name, arguments, help)| Command {
        app: String::new(),
        name: name.into(),
        arguments: arguments.into(),
        help: help.into(),
    })
    .collect()
}

/// Where the words are. As on the device, a space between quotes belongs to the word, and so do the quotes.
fn words(line: &str) -> Vec<Range<usize>> {
    let mut words = Vec::new();
    let (mut start, mut quoted) = (None, false);
    for (at, c) in line.char_indices() {
        quoted ^= c == '"';
        if c == ' ' && !quoted {
            words.extend(start.take().map(|start| start..at));
        } else {
            start = start.or(Some(at));
        }
    }
    words.extend(start.map(|start| start..line.len()));
    words
}

/// Without its quotes. Nothing if they are at another place than around it.
fn bare(word: &str) -> Option<&str> {
    let inner = word
        .strip_prefix('"')
        .and_then(|word| word.strip_suffix('"'));
    Some(inner.unwrap_or(word)).filter(|word| !word.contains('"'))
}

pub fn quoted(path: &str) -> String {
    match path.contains(' ') {
        true => format!("\"{path}\""),
        false => path.into(),
    }
}

/// What Tab needs to know from the device.
#[derive(Debug, PartialEq, Eq)]
pub struct Wanted {
    pub folder: String,
    /// What the name starts with.
    pub start: String,
    pub only_folders: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Folder(String);

impl Default for Folder {
    fn default() -> Self {
        Self("/".into())
    }
}

impl Folder {
    pub fn path(&self) -> &str {
        &self.0
    }

    pub fn is_root(&self) -> bool {
        self.0 == "/"
    }

    pub fn go(&mut self, path: String) {
        self.0 = path;
    }

    /// The whole path. `..` in the root stays there.
    fn join(&self, path: &str) -> String {
        let from = if path.starts_with('/') { "" } else { &self.0 };
        let mut names = Vec::new();
        for name in from.split('/').chain(path.split('/')) {
            match name {
                "" | "." => {}
                ".." => _ = names.pop(),
                name => names.push(name),
            }
        }
        format!("/{}", names.join("/"))
    }

    /// Whether the command means a place in the tree by this, and not a file as `data/a.txt`. That is only open in
    /// the root. There, a command that changes files never gets another path than somebody typed.
    fn is_in_tree(&self, path: &str, changes: bool) -> bool {
        let first = path.split('/').next().unwrap_or_default();
        !self.is_root()
            || path.starts_with('/')
            || !changes && (TOP.contains(&first) || [".", ".."].contains(&first))
    }

    /// Where `cd` goes with this line. Without a folder, it is the root.
    pub fn target(&self, line: &str) -> Result<String, &'static str> {
        match &words(line)[1..] {
            [] => Ok("/".into()),
            [word] => match bare(&line[word.clone()]) {
                Some(path) => Ok(self.join(path)),
                None => Err("quotes go around the whole folder"),
            },
            _ => Err("cd takes one folder. A name with a space needs quotes"),
        }
    }

    /// The line for the device. Only paths of commands that it knows from the tree are changed.
    pub fn whole(&self, commands: &[Command], line: &str) -> String {
        let words = words(line);
        let name = words.first().map_or("", |word| &line[word.clone()]);
        let Some(known) = find(commands, name) else {
            return line.into();
        };
        if known.name == "ls" && words.len() == 1 {
            return format!("ls {}", quoted(&self.0));
        }
        let mut whole = line.to_owned();
        // From the back, so that the places in front stay right.
        for word in words.into_iter().skip(1).take(known.paths).rev() {
            if let Some(path) = bare(&line[word.clone()])
                && !path.is_empty()
                && self.is_in_tree(path, known.changes)
            {
                whole.replace_range(word, &quoted(&self.join(path)));
            }
        }
        whole
    }

    /// What to ask for if somebody presses Tab behind this. Nothing if no path of the tree is there.
    pub fn wanted(&self, commands: &[Command], before: &str) -> Option<Wanted> {
        find(commands, "ls")?;
        let mut words = words(before);
        if before.ends_with(' ') {
            words.push(before.len()..before.len());
        }
        let name = &before[words.first()?.clone()];
        let (paths, changes, only_folders) = match find(commands, name) {
            Some(known) => (known.paths, known.changes, known.arguments == "<folder>"),
            None if name == CD && has_own(commands, CD) => (1, false, true),
            None => return None,
        };
        let number = words.len() - 1;
        let typed = &before[words[number].clone()];
        // A new name or a folder in quotes is rare, so nobody completes that.
        if !(1..=paths).contains(&number) || typed.contains('"') {
            return None;
        }
        let (folder, start) = match typed.rsplit_once('/') {
            None if changes && self.is_root() => return None,
            None => (self.0.clone(), typed),
            Some((folder, start)) if name == CD || self.is_in_tree(typed, changes) => {
                // With its `/`, which is all that there is of the root.
                (self.join(&typed[..=folder.len()]), start)
            }
            // A volume by its short name.
            Some((folder, start)) => (folder.into(), start),
        };
        Some(Wanted {
            folder,
            start: start.into(),
            only_folders,
        })
    }
}

/// Whether this is one of [`own`], and not one of the program.
pub fn has_own(commands: &[Command], name: &str) -> bool {
    let mut theirs = commands
        .iter()
        .filter(|c| c.app.is_empty() && c.name == name);
    theirs.any(|c| [CD_HELP, PWD_HELP].contains(&c.help.as_str()))
}

/// The names in the output of `ls` that Tab can complete to. A folder ends with `/`.
pub fn names(output: &str, wanted: &Wanted) -> Vec<String> {
    let name = |line: &str| {
        let (kind, name) = line.trim_start().split_once(' ')?;
        // The device shows other bytes as `\x1b`.
        let is_plain = name
            .bytes()
            .all(|b| b.is_ascii_graphic() && b != b'"' && b != b'\\');
        let is_folder = ["folder", "link"].contains(&kind);
        if !is_plain || !name.starts_with(&wanted.start) || wanted.only_folders && !is_folder {
            return None;
        }
        Some(if is_folder {
            format!("{name}/")
        } else {
            name.into()
        })
    };
    output.lines().filter_map(name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(name: &str, arguments: &str, help: &str) -> Command {
        Command {
            app: String::new(),
            name: name.into(),
            arguments: arguments.into(),
            help: help.into(),
        }
    }

    /// Those of a program with the tree and volumes, and one that takes a text.
    fn commands() -> Vec<Command> {
        let known = KNOWN.iter().map(|k| command(k.name, k.arguments, k.help));
        let mut all: Vec<_> = known.chain([command("say", "<text>", "Says it")]).collect();
        all.extend(own(&all));
        all
    }

    fn at(path: &str) -> Folder {
        Folder(path.into())
    }

    /// The commands are known by what `auris::tree!` and `auris::storage!` say about them.
    #[test]
    fn the_known_commands_are_those_of_the_source() {
        let source = |file: &str| {
            let path = format!(
                "{}/../../crates/auris/src/{file}",
                env!("CARGO_MANIFEST_DIR")
            );
            std::fs::read_to_string(path).unwrap()
        };
        let (tree, storage) = (source("tree.rs"), source("storage.rs"));
        for known in &KNOWN {
            let text = if known.changes { &storage } else { &tree };
            let (_, rest) = (text.split_once(&format!("/// {}\n", known.help))).expect(known.name);
            let (_, rest) = rest.split_once("pub fn ").unwrap();
            let (signature, _) = rest.split_once("->").unwrap();
            assert!(
                signature.starts_with(&format!("{}(", known.name)),
                "{signature}"
            );
            let arguments = signature
                .split(',')
                .filter_map(|part| part.trim().strip_suffix(": &str"));
            let last = signature.trim_end().trim_end_matches([')', ',', ' ', '\n']);
            let last = last
                .rsplit(',')
                .next()
                .unwrap()
                .trim()
                .strip_suffix(": &str");
            let mut names: Vec<_> = arguments.collect();
            if last != names.last().copied() {
                names.extend(last);
            }
            let names: Vec<_> = names.iter().map(|name| format!("<{name}>")).collect();
            assert_eq!(names.join(" "), known.arguments, "{}", known.name);
        }
        for name in TOP {
            assert!(tree.contains(&format!("\"{name}\"")), "{name}");
        }
    }

    #[test]
    fn a_path_becomes_whole() {
        for (folder, line, whole) in [
            ("/sys", "cat uptime", "cat /sys/uptime"),
            ("/sys", "cat  ./uptime ", "cat  /sys/uptime "),
            ("/sys", "cat ../boot/slot", "cat /boot/slot"),
            ("/sys", "ls ../../..", "ls /"),
            ("/sys", "ls", "ls /sys"),
            ("/sys", "ls /proc/", "ls /proc"),
            ("/", "ls", "ls /"),
            ("/", "ls sys", "ls /sys"),
            ("/", "ls .", "ls /"),
            // The short name of a file, which only the root has.
            ("/", "cat data/a.txt", "cat data/a.txt"),
            ("/", "rm data/a.txt", "rm data/a.txt"),
            ("/", "rm mnt/data/a.txt", "rm mnt/data/a.txt"),
            ("/mnt/data", "rm a.txt", "rm /mnt/data/a.txt"),
            (
                "/mnt/data",
                "cp a.txt /mnt/other/b",
                "cp /mnt/data/a.txt /mnt/other/b",
            ),
            ("/mnt/data", "mv a ../b", "mv /mnt/data/a /mnt/b"),
            // A text stays as it is, also if it looks like a path.
            (
                "/mnt/data",
                "write a  \"../b  c\"",
                "write /mnt/data/a  \"../b  c\"",
            ),
            ("/mnt/data", "write a ../b", "write /mnt/data/a ../b"),
            ("/mnt/data", "say ../b", "say ../b"),
            ("/mnt/data", "say", "say"),
            ("/mnt/data", "threads", "threads"),
            ("/mnt/data", "cat \"my file\"", "cat \"/mnt/data/my file\""),
            ("/mnt/my files", "cat a", "cat \"/mnt/my files/a\""),
            ("/mnt/my files", "ls", "ls \"/mnt/my files\""),
            // The device says what is wrong with these.
            ("/sys", "cat a\"b", "cat a\"b"),
            ("/sys", "cat \"\"", "cat \"\""),
            ("/sys", "cat", "cat"),
        ] {
            assert_eq!(
                at(folder).whole(&commands(), line),
                whole,
                "{folder} {line}"
            );
        }
    }

    /// The program can have a command with the same name.
    #[test]
    fn a_command_of_the_program_is_left_alone() {
        let mut all = commands();
        all[1] = command("cat", "<path>", "Says what a cat says");
        assert_eq!(at("/sys").whole(&all, "cat uptime"), "cat uptime");
        assert_eq!(at("/sys").wanted(&all, "cat upt"), None);
        // Without `stat`, nobody could say if a folder is there.
        assert_eq!(own(&all[..2]), []);
        for name in [CD, PWD] {
            let theirs = command(name, "<disc>", "Plays it");
            let all: Vec<_> = KNOWN
                .iter()
                .map(|k| command(k.name, k.arguments, k.help))
                .chain([theirs])
                .collect();
            assert_eq!(own(&all).len(), 1);
            assert!(!has_own(&all, name));
            assert!(has_own(&commands(), name));
        }
    }

    #[test]
    fn cd_goes_to_a_folder() {
        for (folder, line, target) in [
            ("/sys", "cd", "/"),
            ("/sys", "cd ..", "/"),
            ("/", "cd ..", "/"),
            ("/", "cd proc/3", "/proc/3"),
            ("/proc/3", "cd ../4/", "/proc/4"),
            ("/mnt", "cd \"my files\"", "/mnt/my files"),
        ] {
            assert_eq!(at(folder).target(line).as_deref(), Ok(target));
        }
        assert!(at("/").target("cd a b").is_err());
        assert!(at("/").target("cd a\"b").is_err());
    }

    #[test]
    fn tab_knows_what_to_ask_for() {
        for (folder, before, expected) in [
            ("/sys", "cat ", Some(("/sys", "", false))),
            ("/sys", "cat up", Some(("/sys", "up", false))),
            ("/", "ls s", Some(("/", "s", true))),
            ("/", "cd /pr", Some(("/", "pr", true))),
            ("/sys", "cd ../proc/3", Some(("/proc", "3", true))),
            ("/", "cat data/a", Some(("data", "a", false))),
            ("/", "rm data/a", Some(("data", "a", false))),
            ("/mnt/data", "cp a b", Some(("/mnt/data", "b", false))),
            ("/", "rm d", None),
            ("/sys", "cat", None),
            ("/sys", "cat a b", None),
            ("/sys", "write a b", None),
            ("/sys", "say a", None),
            ("/sys", "pwd ", None),
            ("/sys", "cat \"a", None),
        ] {
            let wanted = at(folder).wanted(&commands(), before);
            let wanted = wanted
                .as_ref()
                .map(|w| (w.folder.as_str(), w.start.as_str(), w.only_folders));
            assert_eq!(wanted, expected, "{folder} {before}");
        }
        let output = "  folder light\n    link 23\n   value uptime\n      12 a.txt\n      12 a b\n      12 a\\x1b\n";
        let wanted = |start: &str, only_folders| Wanted {
            folder: "/".into(),
            start: start.into(),
            only_folders,
        };
        assert_eq!(
            names(output, &wanted("", false)),
            ["light/", "23/", "uptime", "a.txt"]
        );
        assert_eq!(names(output, &wanted("", true)), ["light/", "23/"]);
        assert_eq!(names(output, &wanted("a", false)), ["a.txt"]);
    }
}
