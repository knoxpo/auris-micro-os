//! Completion with the Tab key. `auris completion <shell>` prints a script, which asks the hidden
//! command `auris __complete` for what fits. That comes from the command table, so a new command
//! or option needs no new script.

use std::io::{self, Write};

use auris_board::{PROFILES, RULES};

use crate::{
    commands::{self, COMMANDS, Command, Flag, GROUPS, Options, SHARED, VERSION, did_you_mean},
    driver, new,
    output::{Failure, object, string},
    port,
};

const BASH: &str = r#"_auris() {
  # Everything before the cursor. COMP_WORDS would split it at each `=`.
  local line="${COMP_LINE:0:COMP_POINT}" words
  IFS=$' \t' read -ra words <<< "$line"
  [[ "$line" == *[[:space:]] ]] && words+=("")
  local found="$("${words[0]/#\~/$HOME}" __complete "${words[@]:1}" 2>/dev/null | cut -f1)"
  # Set afterwards: Bash 3 joins the words of a slice when IFS has no space.
  local IFS=$'\n'
  COMPREPLY=($found)
  # Bash replaces only what follows the `=`.
  [[ "${words[${#words[@]}-1]}" == --*=* ]] && COMPREPLY=("${COMPREPLY[@]#*=}")
  return 0
}
complete -o default -F _auris auris
"#;
const ZSH: &str = r#"#compdef auris
_auris() {
  local -a lines items
  lines=("${(@f)$(${(Q)~words[1]} __complete "${(@)words[2,CURRENT]}" 2>/dev/null)}")
  local line name
  for line in $lines; do
    name="${${line%%$'\t'*}//:/\\:}"
    [[ "$line" == *$'\t'* ]] && name+=":${line#*$'\t'}"
    items+=("$name")
  done
  if (( ${#items} )); then
    _describe 'auris' items
  else
    _files
  fi
}
if [[ "${funcstack[1]}" == _auris ]]; then
  _auris "$@"
else
  (( $+functions[compdef] )) || { autoload -Uz compinit && compinit -i }
  compdef _auris auris
fi
"#;
const FISH: &str = r#"function __auris_complete
    set -l words (commandline -opc) (commandline -ct)
    set -l found (command auris __complete $words[2..-1] 2>/dev/null)
    if test (count $found) -gt 0
        printf '%s\n' $found
    else
        __fish_complete_path (commandline -ct)
    end
end
complete -c auris -f -a '(__auris_complete)'
"#;
const POWERSHELL: &str = r#"Register-ArgumentCompleter -Native -CommandName auris, auris.exe -ScriptBlock {
    param($wordToComplete, $commandAst, $cursorPosition)
    $words = @($commandAst.CommandElements | Select-Object -Skip 1 |
        Where-Object { $_.Extent.StartOffset -lt $cursorPosition } | ForEach-Object { "$_" })
    # An empty last argument would be lost, so the word at the cursor goes into an option.
    if ($wordToComplete -ne '') { $words = @($words | Select-Object -SkipLast 1) }
    & $commandAst.GetCommandName() __complete "--word=$wordToComplete" @words 2>$null | ForEach-Object {
        $name, $about = $_ -split "`t", 2
        if (-not $about) { $about = $name }
        [System.Management.Automation.CompletionResult]::new($name, $name, 'ParameterValue', $about)
    }
}
"#;

const SHELLS: [(&str, &str); 4] = [
    ("bash", BASH),
    ("zsh", ZSH),
    ("fish", FISH),
    ("powershell", POWERSHELL),
];

pub fn run(options: &Options, json: bool) -> Result<String, Failure> {
    let names = SHELLS.map(|(name, _)| name);
    let Some(shell) = &options.word else {
        return Err(Failure::usage(format!(
            "the shell is missing. Use one of {}",
            names.join(", ")
        )));
    };
    let Some((_, script)) = SHELLS.iter().find(|(name, _)| name == shell) else {
        return Err(Failure::usage(format!(
            "there is no completion for {shell}.{} Use one of {}",
            did_you_mean(shell, names),
            names.join(", ")
        )));
    };
    if json {
        return Ok(object(&[("ok", "true".into()), ("script", string(script))]));
    }
    Ok(script.trim_end().to_owned())
}

/// `auris __complete <words before the cursor> <word at the cursor>`: prints a name, or a name, a
/// tab and what it means, on each line. It never complains, because nobody could read that.
pub fn complete(args: &[String]) {
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let (before, word) = match args.as_slice() {
        [first, before @ ..] if first.starts_with("--word=") => (before, &first["--word=".len()..]),
        [before @ .., word] => (before, *word),
        [] => (&[][..], ""),
    };
    let mut lines = String::new();
    for (name, about) in candidates(before, word) {
        lines += &name;
        if let Some(line) = about.lines().next() {
            lines += &format!("\t{line}");
        }
        lines += "\n";
    }
    let _ = io::stdout().write_all(lines.as_bytes());
}

type Candidate = (String, String);

/// Nothing means that a file could fit. The shell completes those.
fn candidates(before: &[&str], word: &str) -> Vec<Candidate> {
    let all = match before.split_first() {
        None => {
            let mut all = first_words();
            all.extend(flags(&[&VERSION, &SHARED[SHARED.len() - 1]]));
            all
        }
        Some((&"help", [group])) if is_group(group) => second_words(group),
        Some((group, [])) if is_group(group) => second_words(group),
        Some((group, [second, before @ ..])) if is_group(group) => {
            known(&format!("{group} {second}"), before, word)
        }
        Some((name, before)) => known(name, before, word),
    };
    all.into_iter()
        .filter(|(name, _)| name.starts_with(word))
        .collect()
}

fn is_group(name: &str) -> bool {
    GROUPS.iter().any(|(group, _)| *group == name)
}

/// Every command, or the first word of those with two.
fn first_words() -> Vec<Candidate> {
    let one = COMMANDS.iter().filter(|c| !c.name.contains(' '));
    let groups = GROUPS.map(|(name, about)| (name.into(), about.into()));
    one.map(described).chain(groups).collect()
}

fn second_words(group: &str) -> Vec<Candidate> {
    let commands = commands::group(group);
    let second = |c: &&Command| (c.name[group.len() + 1..].into(), c.about.into());
    commands.iter().map(second).collect()
}

fn known(name: &str, before: &[&str], word: &str) -> Vec<Candidate> {
    match commands::find(name) {
        Ok(command) => arguments(command, before, word),
        Err(_) => Vec::new(),
    }
}

fn arguments(command: &Command, before: &[&str], word: &str) -> Vec<Candidate> {
    let find = |name: &str| command.options.iter().find(|flag| flag.name == name);
    // `--port=x` is one word, and gets the option back in front of each value.
    if let Some((name, _)) = word.split_once('=') {
        let values = find(name).map(|flag| values(flag, before));
        let values = values.unwrap_or_default();
        let with_name = |(value, about)| (format!("{name}={value}"), about);
        return values.into_iter().map(with_name).collect();
    }
    if let Some(flag) = before.last().and_then(|name| find(name))
        && !flag.value.is_empty()
    {
        return values(flag, before);
    }
    let mut all: Vec<Candidate> = match command.name {
        _ if before.iter().any(|word| !word.starts_with('-')) => Vec::new(),
        "help" => first_words(),
        // Options in the list would keep the shell from showing files.
        "board check" if word.is_empty() => return Vec::new(),
        // The rest needs a build to be known.
        "explain" => RULES
            .iter()
            .map(|rule| (rule.code.into(), rule.about.into()))
            .collect(),
        "completion" => SHELLS.map(|(name, _)| (name.into(), String::new())).into(),
        _ => Vec::new(),
    };
    let unused = |flag: &&Flag| {
        let used = |word: &&str| word.split('=').next() == Some(flag.name);
        !before.iter().any(used)
    };
    let known: Vec<_> = command
        .options
        .iter()
        .chain(SHARED)
        .filter(unused)
        .collect();
    all.extend(flags(&known));
    all
}

fn described(command: &Command) -> Candidate {
    (command.name.into(), command.about.into())
}

fn flags(flags: &[&Flag]) -> Vec<Candidate> {
    flags
        .iter()
        .map(|flag| (flag.name.into(), flag.about.into()))
        .collect()
}

/// What an option can get here and now. Reads names only, and opens nothing.
fn values(flag: &Flag, before: &[&str]) -> Vec<Candidate> {
    // The profile that is there already, as `--profile lite` or `--profile=lite`.
    let profile = before.iter().enumerate().find_map(|(i, word)| {
        let next = before.get(i + 1).copied();
        match word.strip_prefix("--profile")? {
            "" => next,
            value => value.strip_prefix('='),
        }
    });
    match flag.name {
        "--profile" => PROFILES
            .iter()
            .filter(|p| p.works())
            .map(|p| (p.id.into(), format!("{} of flash", p.flash)))
            .collect(),
        "--flash-size" => PROFILES
            .iter()
            .filter(|p| profile.is_none_or(|id| p.id == id))
            .flat_map(|p| p.sizes.iter().map(move |s| (p, s)))
            .map(|(p, s)| (s.id.into(), format!("for {}", p.id)))
            .collect(),
        "--kind" => driver::KINDS
            .iter()
            .map(|kind| (kind.id.into(), kind.about.into()))
            .collect(),
        "--target" => new::targets(),
        "--board" => new::boards(),
        "--port" => port::adapters()
            .iter()
            .filter_map(|port| Some((port.to_str()?.into(), String::new())))
            .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(line: &str) -> Vec<String> {
        let words: Vec<_> = line.split(' ').collect();
        let (word, before) = words.split_last().unwrap();
        let found = candidates(before, word);
        found.into_iter().map(|(name, _)| name).collect()
    }

    #[test]
    fn every_command_and_option_completes() {
        let all = names("");
        for command in COMMANDS {
            let (first, second) = command.name.split_once(' ').unwrap_or((command.name, ""));
            assert!(all.contains(&first.to_owned()), "{}", command.name);
            if !second.is_empty() {
                assert!(names(&format!("{first} ")).contains(&second.to_owned()));
            }
            let own = names(&format!("{} --", command.name));
            for flag in command.options.iter().chain(SHARED) {
                assert!(own.contains(&flag.name.to_owned()), "{}", flag.name);
            }
        }
    }

    #[test]
    fn only_what_fits_is_offered() {
        let of = |line: &str| names(line).join(" ");
        assert_eq!(of("f"), "flash");
        assert_eq!(of("--"), "--version --help");
        assert_eq!(of("new device --profile "), "nano lite micro");
        assert_eq!(of("new --profile=m"), "--profile=micro");
        assert_eq!(of("new --profile=x"), "");
        assert_eq!(of("new device --flash-size "), "256KB 1MB 512KB 2MB");
        assert_eq!(of("new device --profile lite --flash-size "), "1MB 512KB");
        assert_eq!(
            of("new --profile=lite --flash-size=5"),
            "--flash-size=512KB"
        );
        assert_eq!(of("new --profile micro --flash-size "), "2MB");
        assert_eq!(of("new --profile nano --flash-size "), "256KB");
        assert_eq!(of("new --profile edge --flash-size "), "");
        assert_eq!(of("new --board "), "esp32-devkit-v1");
        assert_eq!(
            of("new --board=esp32-devkit-v1 --b"),
            "",
            "it is there already"
        );
        assert_eq!(of("new --target e"), "esp32-wroom-32");
        assert_eq!(of("driver "), "new test");
        assert_eq!(
            of("driver new x --kind "),
            "light dimmable-light light-sensor i2c spi c"
        );
        assert_eq!(of("help mo"), "monitor");
        assert_eq!(of("help monitor mo"), "");
        assert_eq!(of("b"), "build bench board");
        assert_eq!(of("board "), "check init");
        assert_eq!(of("help board c"), "check");
        assert_eq!(of("help board check "), "--json --no-input --help");
        assert_eq!(of("board init x --target "), "esp32-wroom-32");
        for line in ["board check ", "board check bo"] {
            assert_eq!(of(line), "", "the shell completes a file");
        }
        assert_eq!(of("board check --j"), "--json");
        assert_eq!(of("board nonsense "), "");
        assert_eq!(of("explain HW-10"), "HW-101 HW-102 HW-103");
        assert_eq!(
            of("completion "),
            "bash zsh fish powershell --json --no-input --help"
        );
        assert_eq!(of("flash --n"), "--no-build --no-input");
        assert_eq!(of("flash --seconds "), "", "any number fits");
        assert_eq!(of("new --os-path "), "", "the shell completes a folder");
        assert_eq!(of("nonsense "), "");
    }
}
