//! Every command with its options. Reading arguments, help, completion and suggestions all come
//! from this one table.

use crate::{IS_RELEASE, build, completion, doctor, flash, monitor, new, output::Failure, setup};

pub struct Command {
    pub name: &'static str,
    /// One line, for lists.
    pub about: &'static str,
    /// The one word that it takes beside options, or nothing.
    pub word: &'static str,
    /// What to know before using it.
    pub details: &'static str,
    pub options: &'static [Flag],
    pub example: &'static str,
    /// Returns what to print. The second argument says whether to print JSON.
    pub run: fn(&Options, bool) -> Result<String, Failure>,
}

pub struct Flag {
    pub name: &'static str,
    /// Such as `<PORT>`, or nothing if it takes no value.
    pub value: &'static str,
    pub about: &'static str,
}

const fn flag(name: &'static str, value: &'static str, about: &'static str) -> Flag {
    Flag { name, value, about }
}

const LOCKED: Flag = flag(
    "--locked",
    "",
    "fail if Cargo.lock would change. For automatic builds",
);
const PORT: Flag = flag(
    "--port",
    "<PORT>",
    "the board's serial port. Without it, AURIS_PORT or the only USB adapter",
);
const SECONDS: Flag = flag("--seconds", "<N>", "stop after this time");
const UNTIL: Flag = flag(
    "--until",
    "<TEXT>",
    "stop when the output contains this text. Fails if it never does",
);
const SCREEN: Flag = flag(
    "--screen",
    "",
    "full screen, to scroll back, search, pause and restart. Shows its keys with ?\nPlain output if nobody can press a key, or in a small window",
);
const SAVE: Flag = flag(
    "--save",
    "<FILE>",
    "write the output to a new file too, without colours and control characters",
);

pub const COMMANDS: &[Command] = &[
    Command {
        name: "new",
        about: "Create a project",
        word: "<name>",
        details: "Creates a project in a folder called <name>. In a terminal, it asks for what is missing.",
        options: &[
            flag(
                "--profile",
                "<ID>",
                "flash budget: micro. The other profiles are planned",
            ),
            flag("--target", "<ID>", "chip or module, such as esp32-wroom-32"),
            flag(
                "--board",
                "<ID>",
                "known board, such as esp32-devkit-v1. Selects the target as well",
            ),
            flag(
                "--os-path",
                "<DIR>",
                if IS_RELEASE {
                    "not for a release, which gets its own version of Auris by itself"
                } else {
                    "the copy of the Auris repository that this command was built from.\nNeeded, because this command is not a release"
                },
            ),
        ],
        example: if IS_RELEASE {
            "auris new device --profile micro --board esp32-devkit-v1"
        } else {
            "auris new device --profile micro --board esp32-devkit-v1 --os-path ../auris-micro-os"
        },
        run: new::run,
    },
    Command {
        name: "build",
        about: "Compile and check the program, without a board",
        word: "",
        details: "\
Compiles the project in the current folder and its bootloader, checks them, and writes
target/auris/flash.bin, which holds the first 1 MiB of flash. It reports how much flash and
memory they take, what is in the program and why, and also writes that to
target/auris/report.json.",
        options: &[LOCKED],
        example: "auris build --locked",
        run: build::run,
    },
    Command {
        name: "flash",
        about: "Build, write it to the board, and restart the board",
        word: "",
        details: "\
Builds, writes the program and the bootloader to the board, and restarts it. Calibration,
factory data and settings on the board stay.",
        options: &[
            PORT,
            flag("--no-build", "", "write the result of the last build"),
            flag(
                "--dry-run",
                "",
                "show what would be written and what stays. Does not open the port",
            ),
            flag(
                "--monitor",
                "",
                "show the output afterwards. Takes --seconds, --until, --screen and --save too",
            ),
            SCREEN,
            SAVE,
            SECONDS,
            UNTIL,
            LOCKED,
        ],
        example: "auris flash --monitor",
        run: flash::run,
    },
    Command {
        name: "monitor",
        about: "Restart the board and show its output",
        word: "",
        details: "\
Restarts the board and shows its output until you press Ctrl-C. With --screen, it fills the
window, waits for a board that is unplugged, and connects again.",
        options: &[
            PORT,
            SCREEN,
            SAVE,
            flag("--no-reset", "", "do not restart the board"),
            SECONDS,
            UNTIL,
        ],
        example: "auris monitor --until \"hello, running for\" --seconds 10",
        run: monitor::run,
    },
    Command {
        name: "setup",
        about: "Install the compiler and tools for the ESP32",
        word: "",
        details: "\
Installs what `build` and `flash` need: Espressif's Rust compiler with its linker, and espflash.
Everything goes to your home folder, and no password is needed. It shows what is missing and
how big it is, and installs nothing without a yes. Safe to run again.",
        options: &[
            flag("--yes", "", "install without asking"),
            flag("--dry-run", "", "only show what would be installed"),
        ],
        example: "auris setup --dry-run",
        run: setup::run,
    },
    Command {
        name: "doctor",
        about: "Check this computer and this project",
        word: "",
        details: "\
Checks the programs that Auris needs on this computer and, inside a project, its settings and
its Auris. Every problem comes with its fix. Changes nothing.",
        options: &[flag(
            "--port",
            "<PORT>",
            "check this board too, which restarts it. Without it, no port is opened",
        )],
        example: "auris doctor",
        run: doctor::run,
    },
    Command {
        name: "completion",
        about: "Print the script that completes with the Tab key",
        word: "<shell>",
        details: "\
Prints the script that completes commands, options and ports with the Tab key, for bash, zsh,
fish or powershell. It works when `auris` is in PATH. Add this line to the file:

  ~/.bashrc    eval \"$(auris completion bash)\"
  ~/.zshrc     eval \"$(auris completion zsh)\"
  $PROFILE     auris completion powershell | Out-String | Invoke-Expression

For fish: auris completion fish > ~/.config/fish/completions/auris.fish",
        options: &[],
        example: "auris completion zsh",
        run: completion::run,
    },
    Command {
        name: "help",
        about: "Show every command, or explain one",
        word: "<command>",
        details: "Shows every command, or explains one of them.",
        options: &[],
        example: "auris help flash",
        run: help,
    },
];

/// Options that every command takes. `main` reads them.
pub const SHARED: &[Flag] = &[
    flag(
        "--json",
        "",
        "print the result as JSON, and never ask. `monitor` prints one JSON object\nper line of output, and one at the end",
    ),
    flag(
        "--no-input",
        "",
        "never ask. So do AURIS_NO_INPUT=1, CI=1, and a pipe in place of a terminal",
    ),
    flag("--help", "", "explain a command. Also -h"),
];
pub const VERSION: Flag = flag("--version", "", "print the version. Also -V");

const EXIT_CODES: &str = "\
exit codes: 0 success, 1 failed, 2 wrong usage, 3 the board was not found or does not answer,
4 a budget is exceeded, 130 a question was cancelled";

impl Command {
    fn flag(&self, name: &str) -> Option<&'static Flag> {
        self.options.iter().find(|flag| flag.name == name)
    }

    pub fn help(&self) -> String {
        let mut usage = format!("usage: auris {}", self.name);
        if !self.word.is_empty() {
            usage += " ";
            usage += self.word;
        }
        usage += " [options]";
        let options: Vec<_> = self.options.iter().chain(SHARED).map(row).collect();
        format!(
            "{}\n\n{usage}\n\n{}\n\nexample: {}",
            self.details,
            table(&options),
            self.example
        )
    }
}

pub fn names() -> impl Iterator<Item = &'static str> {
    COMMANDS.iter().map(|c| c.name)
}

pub fn find(name: &str) -> Result<&'static Command, Failure> {
    COMMANDS.iter().find(|c| c.name == name).ok_or_else(|| {
        let known: Vec<_> = names().collect();
        Failure::usage(format!(
            "there is no command {name}.{} The commands are {}. See auris --help",
            did_you_mean(name, names()),
            known.join(", ")
        ))
    })
}

/// Runs the command that these arguments start with, and returns what to print.
pub fn run(args: &[String], json: bool) -> Result<String, Failure> {
    let (name, rest) = args.split_first().expect("it starts with a command");
    let command = find(name)?;
    (command.run)(&Options::parse(command, rest)?, json)
}

/// The commands with what they do, one on each line.
pub fn list() -> String {
    let rows: Vec<_> = COMMANDS
        .iter()
        .map(|c| (c.name.to_owned(), c.about))
        .collect();
    table(&rows)
}

pub fn overview() -> String {
    let shared: Vec<_> = SHARED.iter().chain([&VERSION]).map(row).collect();
    format!(
        "The command line of Auris Micro OS. Alone, in a terminal, it shows a list to choose from.\n\nusage: auris <command> [options]\n\n{}\n\nAll commands:\n{}\n\n`auris <command> --help` explains one command.\n\n{EXIT_CODES}",
        list(),
        table(&shared)
    )
}

fn help(options: &Options, _json: bool) -> Result<String, Failure> {
    match &options.word {
        Some(name) => Ok(find(name)?.help()),
        None => Ok(overview()),
    }
}

fn row(flag: &Flag) -> (String, &'static str) {
    let name = format!("{} {}", flag.name, flag.value);
    (name.trim_end().to_owned(), flag.about)
}

fn table(rows: &[(String, &str)]) -> String {
    let width = rows.iter().map(|(name, _)| name.len()).max().unwrap_or(0);
    let lines: Vec<_> = rows
        .iter()
        .map(|(name, about)| {
            let about = about.replace('\n', &format!("\n{:width$}", "", width = width + 4));
            format!("  {name:<width$}  {about}")
        })
        .collect();
    lines.join("\n")
}

/// The arguments of one command.
#[derive(Debug, Default)]
pub struct Options {
    pub word: Option<String>,
    values: Vec<(&'static str, String)>,
}

impl Options {
    pub fn parse(command: &Command, args: &[String]) -> Result<Self, Failure> {
        let mut options = Self::default();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            if !arg.starts_with('-') && !command.word.is_empty() {
                if let Some(word) = &options.word {
                    return Err(Failure::usage(format!(
                        "`{}` takes one {}, but got {word} and {arg}",
                        command.name,
                        command.word.trim_matches(['<', '>'])
                    )));
                }
                options.word = Some(arg.clone());
                continue;
            }
            let (name, value) = match arg.split_once('=') {
                Some((name, value)) => (name, Some(value.to_owned())),
                None => (arg.as_str(), None),
            };
            let flag = command.flag(name);
            let Some(flag) = flag.filter(|f| !f.value.is_empty() || value.is_none()) else {
                let known = command.options.iter().chain(SHARED).map(|f| f.name);
                return Err(Failure::usage(format!(
                    "`{0}` does not take {arg}.{1} See auris {0} --help",
                    command.name,
                    did_you_mean(name, known)
                )));
            };
            let value = if flag.value.is_empty() {
                String::new()
            } else {
                value
                    .or_else(|| next_value(&mut args))
                    .filter(|value| !value.is_empty())
                    .ok_or_else(|| Failure::usage(format!("{name} needs a value")))?
            };
            if options.has(name) {
                // A script may add it to a command that has it already.
                if name == LOCKED.name {
                    continue;
                }
                return Err(Failure::usage(format!("{name} is there twice")));
            }
            options.values.push((flag.name, value));
        }
        Ok(options)
    }

    pub fn has(&self, name: &str) -> bool {
        self.value(name).is_some()
    }

    pub fn value(&self, name: &str) -> Option<&str> {
        let found = self.values.iter().find(|(known, _)| *known == name);
        found.map(|(_, value)| value.as_str())
    }
}

/// Takes the next argument, unless it is another option.
fn next_value(args: &mut std::slice::Iter<'_, String>) -> Option<String> {
    let value = args.as_slice().first().filter(|v| !v.starts_with('-'))?;
    args.next();
    Some(value.clone())
}

/// Names the closest known word, with a space before it, or says nothing if none is close: at
/// most two typing mistakes, and never more than half of the word. It is only a hint. Nothing
/// is guessed and run.
pub fn did_you_mean<'a>(word: &str, known: impl IntoIterator<Item = &'a str>) -> String {
    // Every option starts with these, so they say nothing.
    let plain = |text: &'a str| text.trim_start_matches('-');
    let word = word.trim_start_matches('-');
    let limit = (word.chars().count() / 2).min(2);
    known
        .into_iter()
        .map(|known| (strsim::osa_distance(word, plain(known)), known))
        .filter(|(distance, _)| *distance <= limit)
        .min_by_key(|(distance, _)| *distance)
        .map_or(String::new(), |(_, known)| {
            format!(" Did you mean {known}?")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_names_every_command_and_option() {
        let all = overview();
        for flag in SHARED.iter().chain([&VERSION]) {
            assert!(all.contains(flag.name), "{}", flag.name);
        }
        for command in COMMANDS {
            let start = format!("  {} ", command.name);
            let mut lines = all.lines().filter(|line| line.starts_with(&start));
            assert!(lines.any(|line| line.ends_with(command.about)), "{all}");
            let own = command.help();
            assert!(own.contains(&format!("usage: auris {}", command.name)));
            assert!(
                command
                    .example
                    .starts_with(&format!("auris {}", command.name))
            );
            for flag in command.options.iter().chain(SHARED) {
                let name = format!("  {} {}", flag.name, flag.value);
                assert!(own.contains(name.trim_end()), "{name}");
                assert!(own.contains(flag.about.lines().next().unwrap()), "{own}");
            }
            for line in own.lines().chain(all.lines()) {
                assert!(line.chars().count() <= 100, "{line}");
            }
        }
    }

    #[test]
    fn a_typing_mistake_gets_a_hint_but_another_word_does_not() {
        for (word, expected) in [
            ("biuld", " Did you mean build?"),
            ("buildd", " Did you mean build?"),
            ("mointr", " Did you mean monitor?"),
            ("nwe", " Did you mean new?"),
            ("erase", ""),
            ("xyz", ""),
            ("n", ""),
            ("", ""),
        ] {
            assert_eq!(did_you_mean(word, names()), expected, "{word}");
        }
        let flash = find("flash").ok().unwrap();
        let hint = |arg: &str| format!("{:?}", Options::parse(flash, &[arg.into()]).unwrap_err());
        assert!(hint("--mointor").contains("does not take --mointor. Did you mean --monitor? See"));
        assert!(hint("--dry-run=yes").contains("Did you mean --dry-run?"));
        assert!(!hint("--erase").contains("Did you mean"));
    }

    #[test]
    fn only_locked_may_be_repeated() {
        let parse = |name, args: [&str; 2]| {
            Options::parse(find(name).ok().unwrap(), &args.map(str::to_owned))
        };
        assert!(
            parse("build", ["--locked", "--locked"])
                .unwrap()
                .has("--locked")
        );
        assert!(parse("flash", ["--no-build", "--no-build"]).is_err());
    }
}
