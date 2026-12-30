//! `auris tools`: shows the versions of the tools on this computer, chooses one, and removes one.

use std::{
    fs,
    path::{Path, PathBuf},
};

use toml_edit::Document;

use crate::{
    build,
    choice::{
        self, ALL_PROJECTS, By, Choice, Computer, PIN_FILE, PREFIX, TOOLS, Tool, Wanted, pin_file,
        real,
    },
    commands::Options,
    links::{self, State},
    new,
    output::{self, Failure, array, object, print_error, string},
    project, prompt, setup,
    toolchain::{self, Compiler, Espflash, exe, version, with_gcc},
};

/// One version that is there.
struct There {
    tool: Tool,
    number: String,
    gcc: Option<String>,
    folder: PathBuf,
    /// Its names in rustup.
    names: Vec<String>,
    /// Whether Auris installed it, and may delete it.
    ours: bool,
}

impl There {
    fn title(&self) -> String {
        let version = with_gcc(&self.number, self.gcc.as_deref());
        format!("{} {version}", self.tool.title())
    }
}

/// `auris tools list`
pub fn list(_: &Options, json: bool) -> Result<String, Failure> {
    let mut there = compilers()?;
    there.extend(espflashes()?);
    let here = project::here()?;
    let project = project::folder(&here);
    let used: Vec<_> = TOOLS.into_iter().map(used).collect::<Result<_, _>>()?;
    let sized: Vec<_> = there
        .iter()
        .map(|tool| (tool, size(&real(&tool.folder))))
        .collect();
    let is_used = |tool: &There| {
        let folder = used[tool.tool as usize].1.as_ref();
        folder.is_some_and(|folder| real(folder) == real(&tool.folder))
    };
    if json {
        let versions = sized.iter().map(|(tool, size)| {
            object(&[
                ("name", string(tool.tool.id())),
                ("version", string(&tool.number)),
                ("gcc", tool.gcc.as_deref().map_or("null".into(), string)),
                ("bytes", size.to_string()),
                ("folder", string(&tool.folder.display().to_string())),
                (
                    "rustup_names",
                    array(tool.names.iter().map(|name| string(name))),
                ),
                ("installed_by_auris", tool.ours.to_string()),
                ("used_here", is_used(tool).to_string()),
            ])
        });
        let choices = used.iter().map(|(choice, folder)| {
            object(&[
                ("name", string(choice.tool.id())),
                ("wanted", string(&choice.wanted.text())),
                ("chosen_by", string(choice.by.id())),
                ("without_override", string(&choice.pinned.text())),
                ("there", folder.is_some().to_string()),
            ])
        });
        return Ok(object(&[
            ("ok", "true".into()),
            ("versions", array(versions)),
            ("used", array(choices)),
        ]));
    }
    let mut text = String::new();
    for (tool, size) in &sized {
        let mark = if is_used(tool) { "*" } else { " " };
        let who = match tool.ours {
            true => "installed by Auris",
            false => "not installed by Auris, which never changes it",
        };
        text += &format!(
            "{mark} {}\n    {} MB in {}\n    {who}\n",
            tool.title(),
            size.div_ceil(1_000_000),
            tool.folder.display()
        );
        if !tool.names.is_empty() {
            text += &format!("    in rustup: {}\n", tool.names.join(", "));
        }
    }
    if sized.is_empty() {
        text += "No tool of Auris is on this computer yet. `auris setup` installs them\n";
    }
    text += match project {
        Some(_) => "\nThis project uses\n",
        None => "\nOutside a project, this computer uses\n",
    };
    for (choice, folder) in &used {
        text += &format!(
            "  {} {}, {}",
            choice.tool.title(),
            shown(&choice.wanted),
            choice.who()
        );
        if choice.by.is_override() {
            text += &format!(". Without this choice it is {}", shown(&choice.pinned));
        }
        if folder.is_none() {
            text += &format!(". It is missing. {}", choice.fix());
        }
        text += "\n";
    }
    Ok(text.trim_end().into())
}

/// The choice for a tool, and the folder with it if it is there.
fn used(tool: Tool) -> Result<(&'static Choice, Option<PathBuf>), Failure> {
    let choice = choice::here(tool)?;
    let folder = match tool {
        Tool::Compiler => {
            let found = Compiler::look(choice)
                .ok()
                .filter(|found| found.gcc.is_ok());
            found.map(|found| found.sysroot)
        }
        Tool::Espflash => Espflash::look(choice)
            .ok()
            .and_then(|found| place_of(&found.program)),
    };
    Ok((choice, folder))
}

fn shown(wanted: &Wanted) -> String {
    match wanted.number() {
        Some(number) => with_gcc(number, wanted.gcc()),
        None => wanted.text(),
    }
}

/// The folder of espflash if that is one of Auris, or else the program.
fn place_of(program: &Path) -> Option<PathBuf> {
    let tools = toolchain::auris_home().ok()?.join("tools");
    let folder = program.parent()?;
    let own = folder
        .parent()
        .is_some_and(|parent| real(parent) == real(&tools));
    Some(if own { folder } else { program }.to_owned())
}

/// Those of Auris, and every toolchain in rustup that has a GCC for the ESP32.
fn compilers() -> Result<Vec<There>, Failure> {
    let mut found: Vec<There> = Vec::new();
    let own = entries(&toolchain::compilers_folder()?);
    let in_rustup = entries(&toolchain::rustup_toolchains()?);
    let own = own.into_iter().map(|folder| (None, folder));
    let in_rustup = in_rustup.into_iter().map(|folder| {
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        (Some(name.into_owned()), folder)
    });
    for (name, folder) in own.chain(in_rustup) {
        if !folder.join("xtensa-esp-elf").is_dir() {
            continue;
        }
        let folder = real(&folder);
        if let Some(same) = found.iter_mut().find(|other| other.folder == folder) {
            same.names.extend(name);
            continue;
        }
        let choice = Choice {
            wanted: Wanted::Path(folder.clone()),
            ..setup::asked(Tool::Compiler, Wanted::release(Tool::Compiler))?
        };
        // One that does not start is there all the same.
        let compiler = Compiler::look(&choice).ok();
        found.push(There {
            tool: Tool::Compiler,
            number: compiler
                .as_ref()
                .map_or("unknown".into(), |c| c.number.clone()),
            gcc: compiler.and_then(|c| c.gcc.ok()).map(|gcc| gcc.version),
            ours: links::is_ours(&folder),
            names: name.into_iter().collect(),
            folder,
        });
    }
    Ok(found)
}

fn espflashes() -> Result<Vec<There>, Failure> {
    let there = |number: &str, folder, ours| There {
        tool: Tool::Espflash,
        number: number.into(),
        gcc: None,
        folder,
        names: Vec::new(),
        ours,
    };
    let own = entries(&toolchain::auris_home()?.join("tools"));
    let own = own
        .into_iter()
        .filter(|folder| folder.join(exe("espflash")).is_file());
    let mut found: Vec<_> = own
        .filter_map(|folder| {
            let name = folder
                .file_name()?
                .to_str()?
                .strip_prefix("espflash-")?
                .to_owned();
            let ours = links::is_our_tool(&folder, "espflash");
            Some(there(&name, folder, ours))
        })
        .collect();
    if let Some(program) = toolchain::in_path("espflash") {
        let choice = Choice {
            wanted: Wanted::Path(program.clone()),
            ..setup::asked(Tool::Espflash, Wanted::release(Tool::Espflash))?
        };
        if let Ok(espflash) = Espflash::look(&choice)
            && !found.iter().any(|own| program.starts_with(&own.folder))
        {
            found.push(there(&espflash.number, program, false));
        }
    }
    Ok(found)
}

fn entries(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut entries: Vec<_> = entries
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    entries
}

/// In bytes. Links count as nothing.
fn size(place: &Path) -> u64 {
    let Ok(about) = fs::symlink_metadata(place) else {
        return 0;
    };
    if !about.is_dir() {
        return if about.is_file() { about.len() } else { 0 };
    }
    let entries = fs::read_dir(place).into_iter().flatten().flatten();
    entries.map(|entry| size(&entry.path())).sum()
}

/// `auris tools use`
pub fn choose(options: &Options, json: bool) -> Result<String, Failure> {
    let (all, pin, reset) = (
        options.has("--all"),
        options.has("--pin"),
        options.has("--reset"),
    );
    if pin && (all || reset) {
        return Err(Failure::usage(
            "--pin changes the project, so it does not go together with --all and --reset",
        ));
    }
    let asked = options.word.as_deref().map(parse_relative).transpose()?;
    let here = project::here()?;
    let folder = match all {
        true => None,
        false => Some(project::need_folder(&here)?),
    };
    let done = if let (true, Some(folder)) = (pin, folder) {
        write_pin(folder, asked)?
    } else {
        let example = || {
            let wanted = Wanted::release(Tool::Compiler).text();
            Failure::usage(format!(
                "say which tool and version, such as `auris tools use {}@{wanted}`",
                Tool::Compiler.id()
            ))
        };
        let (tool, wanted) = asked.ok_or_else(example)?;
        match (reset, wanted) {
            (true, Some(_)) => {
                return Err(Failure::usage(format!(
                    "--reset takes only the name of the tool, such as {} --reset",
                    tool.id()
                )));
            }
            (true, None) => unset(tool, folder)?,
            (false, None) => return Err(example()),
            (false, Some(wanted)) => set(tool, wanted, folder, options, json)?,
        }
    };
    Ok(if json {
        object(&[("ok", "true".into()), ("done", string(&done))])
    } else {
        done
    })
}

/// A path can start at the current folder here, but not in a file.
fn parse_relative(word: &str) -> Result<(Tool, Option<Wanted>), Failure> {
    if let Some((tool, path)) = word.split_once('@')
        && path.contains(['/', '\\'])
        && let Ok(path) = std::path::absolute(path)
    {
        return Tool::parse(&format!("{tool}@{}", path.display()));
    }
    Tool::parse(word)
}

fn place(folder: Option<&Path>) -> &'static str {
    match folder {
        Some(_) => "in this project, on this computer",
        None => "in all projects on this computer",
    }
}

fn set(
    tool: Tool,
    wanted: Wanted,
    folder: Option<&Path>,
    options: &Options,
    json: bool,
) -> Result<String, Failure> {
    let choice = Choice {
        tool,
        wanted: wanted.clone(),
        by: if folder.is_some() {
            By::ComputerForProject
        } else {
            By::Computer
        },
        pinned: Wanted::release(tool),
    };
    let look = || match tool {
        Tool::Compiler => {
            let found = Compiler::look(&choice)?;
            let gcc = found.gcc.clone()?.version;
            Ok(with_gcc(&found.number, Some(&gcc)))
        }
        Tool::Espflash => Espflash::look(&choice).map(|found| found.number),
    };
    let found = match (look(), &wanted) {
        // Only a version can be installed.
        (Err(_), Wanted::Version { .. }) => {
            let asked = setup::asked(tool, wanted.clone())?;
            setup::go(&[asked], options, json)?;
            look()?
        }
        // The choice is not made yet, so nothing has to be reset.
        (Err(failure), _) => {
            let message = failure
                .message()
                .replace(&format!(". {}", choice.fix()), "");
            return Err(Failure::failed(format!("{message}. Nothing was changed")));
        }
        (Ok(found), _) => found,
    };
    let _lock = setup::lock(&toolchain::auris_home()?)?;
    let mut computer = Computer::read()?;
    computer.scope(folder).set(tool, Some(wanted.clone()));
    computer.write()?;
    let mut text = format!("{} {found} is used {} now", tool.title(), place(folder));
    if tool == Tool::Compiler {
        match folder {
            Some(folder) => follow(folder, &wanted, &mut text)?,
            None => {
                text += "\nCargo without `auris`, and editors, still use what each project names. rustup has no such choice for all projects";
            }
        }
    }
    let release = Wanted::release(tool);
    if found != shown(&release) {
        text += &format!(
            "\nThis version of Auris was tested only with {}",
            shown(&release)
        );
    }
    Ok(text)
}

/// Makes Cargo without `auris` use the same compiler, with rustup's own override. One that somebody
/// else has set stays.
fn follow(folder: &Path, wanted: &Wanted, text: &mut String) -> Result<(), Failure> {
    let name = match wanted {
        Wanted::Named(name) => name.clone(),
        Wanted::Path(path) => {
            let name = links::name_of_path(path);
            links::make(&name, path)?;
            name
        }
        Wanted::Version { number, .. } => {
            let choice = setup::asked(Tool::Compiler, wanted.clone())?;
            let found = Compiler::look(&choice)?;
            let name = format!("{PREFIX}{number}-gcc-{}", found.gcc?.version);
            links::make(&name, &found.sysroot)?;
            name
        }
    };
    let mut computer = Computer::read()?;
    let ours = computer.override_set(folder).map(str::to_owned);
    match links::override_of(folder)? {
        // It was there already, perhaps since before there was a choice.
        Some(there) if there == name => {
            if ours.as_ref() != Some(&there) {
                computer.note_override(folder, None);
                computer.write()?;
            }
        }
        Some(there) if ours.as_ref() != Some(&there) => {
            *text += &format!(
                "\nCargo without `auris` does not follow: rustup has the override {there} for this folder, and Auris did not set it"
            );
        }
        _ => {
            links::set_override(folder, &name)?;
            computer.note_override(folder, Some(name));
            computer.write()?;
        }
    }
    Ok(())
}

fn unset(tool: Tool, folder: Option<&Path>) -> Result<String, Failure> {
    let _lock = setup::lock(&toolchain::auris_home()?)?;
    let mut computer = Computer::read()?;
    let before = computer.scope(folder).get(tool).cloned();
    let mut changed = before.is_some();
    if let (Tool::Compiler, Some(folder)) = (tool, folder)
        && let Some(ours) = computer.override_set(folder).map(str::to_owned)
    {
        if links::override_of(folder)? == Some(ours) {
            links::unset_override(folder)?;
        }
        computer.note_override(folder, None);
        changed = true;
    }
    computer.scope(folder).set(tool, None);
    if changed {
        computer.write()?;
    }
    if before.is_none() {
        return Ok(format!(
            "There was no choice for {} {}",
            tool.title(),
            place(folder)
        ));
    }
    Ok(format!(
        "The choice for {} is gone {}. What counts now: auris tools list",
        tool.title(),
        place(folder)
    ))
}

/// Writes versions into the files of the project. Without one, those of this release.
fn write_pin(folder: &Path, asked: Option<(Tool, Option<Wanted>)>) -> Result<String, Failure> {
    let pins = match asked {
        Some((tool, wanted)) => vec![(tool, wanted.unwrap_or_else(|| Wanted::release(tool)))],
        None => TOOLS.map(|tool| (tool, Wanted::release(tool))).into(),
    };
    let mut done = Vec::new();
    for (tool, wanted) in pins {
        let Some(number) = wanted.number() else {
            return Err(Failure::usage(
                "--pin takes only a version. A path or a name in rustup means something else on every computer",
            ));
        };
        let file = folder.join(pin_file(tool));
        let before = fs::read_to_string(&file).unwrap_or_default();
        let after = match tool {
            Tool::Compiler => {
                let gcc = wanted.gcc().unwrap_or(version("XTENSA_GCC_VERSION"));
                let wanted = Wanted::Version {
                    number: number.into(),
                    gcc: Some(gcc.into()),
                };
                with_channel(&before, &wanted)
            }
            Tool::Espflash => {
                with_espflash(&before, (wanted != Wanted::release(tool)).then_some(number))
            }
        };
        let after =
            after.map_err(|e| Failure::failed(format!("cannot change {}: {e}", file.display())))?;
        if after != before {
            build::write(&file, after.as_bytes())?;
            done.push(format!(
                "Wrote {} {} into {}",
                tool.title(),
                shown(&wanted),
                pin_file(tool)
            ));
        }
    }
    if done.is_empty() {
        done.push("The project names these versions already".into());
    }
    let computer = Computer::read()?;
    for tool in TOOLS {
        let own = computer
            .project(folder)
            .and_then(|tools| tools.get(tool).cloned());
        if own.is_some() || computer.all.get(tool).is_some() {
            done.push(format!(
                "On this computer, another choice wins for {}. See: auris tools list",
                tool.title()
            ));
        }
    }
    Ok(done.join("\n"))
}

/// The text of rust-toolchain.toml with this compiler. Everything else in it stays.
fn with_channel(text: &str, wanted: &Wanted) -> Result<String, String> {
    if text.trim().is_empty() {
        return Ok(new::toolchain(wanted));
    }
    let document = Document::parse(text).map_err(|e| e.message().to_owned())?;
    let channel = document
        .get("toolchain")
        .and_then(|t| t.get("channel")?.span());
    let span = channel.ok_or(format!("{PIN_FILE} has no channel in [toolchain]"))?;
    let name = string(&format!("{PREFIX}{}", wanted.text()));
    Ok(format!(
        "{}{name}{}",
        &text[..span.start],
        &text[span.end..]
    ))
}

/// The text of auris.toml with this espflash, or without one.
fn with_espflash(text: &str, number: Option<&str>) -> Result<String, String> {
    let document = Document::parse(text).map_err(|e| e.message().to_owned())?;
    let table = document.get("tools");
    let value = table.and_then(|t| t.get("espflash")?.span());
    Ok(match (value, number) {
        (None, None) => text.into(),
        (Some(span), Some(number)) => {
            format!(
                "{}{}{}",
                &text[..span.start],
                string(number),
                &text[span.end..]
            )
        }
        (None, Some(_)) if table.is_some() => {
            return Err("[tools] is there, and has no espflash".into());
        }
        (None, Some(number)) => format!(
            "{}\n\n# In place of the one from the Auris release.\n[tools]\nespflash = {}\n",
            text.trim_end(),
            string(number)
        ),
        (Some(_), None) => {
            const ABOUT: &str = "# In place of the one from the Auris release.";
            let mut inside = false;
            let lines = text.lines().filter(|line| {
                let line = line.trim();
                if line.starts_with('[') {
                    inside = line.starts_with("[tools]");
                }
                !(inside && (line.starts_with("[tools]") || line.starts_with("espflash"))
                    || line == ABOUT)
            });
            let lines: Vec<_> = lines.collect();
            format!("{}\n", lines.join("\n").trim_end())
        }
    })
}

/// `auris tools remove`
pub fn remove(options: &Options, json: bool) -> Result<String, Failure> {
    let asked = options.word.as_deref().map(Tool::parse).transpose()?;
    let Some((tool, Some(wanted))) = asked else {
        return Err(Failure::usage(
            "say which version, such as `auris tools remove espflash@4.7.0`. `auris tools list` shows them",
        ));
    };
    let Some(number) = wanted.number() else {
        return Err(Failure::usage(
            "Auris removes only versions that it installed. This is a path or a name of somebody else",
        ));
    };
    let _lock = setup::lock(&toolchain::auris_home()?)?;
    let all = match tool {
        Tool::Compiler => compilers()?,
        Tool::Espflash => espflashes()?,
    };
    let fits = |there: &&There| {
        there.number == number && (wanted.gcc().is_none() || wanted.gcc() == there.gcc.as_deref())
    };
    let fitting: Vec<_> = all.iter().filter(fits).collect();
    let ours: Vec<_> = fitting.iter().filter(|there| there.ours).collect();
    let there = match (ours[..].first(), ours.len()) {
        (Some(there), 1) => there,
        (Some(_), _) => {
            let list: Vec<_> = ours.iter().map(|there| there.title()).collect();
            return Err(Failure::usage(format!(
                "there is more than one: {}. Name the GCC too, as {}@{number}-gcc-...",
                list.join(", "),
                tool.id()
            )));
        }
        (None, _) => return remove_name(options, tool, &wanted, &fitting, json),
    };
    unused(there)?;
    let megabytes = size(&there.folder).div_ceil(1_000_000);
    let title = there.title();
    agreed(
        options,
        &format!("{title}, {megabytes} MB in {}", there.folder.display()),
        "A project may still name it. `auris setup` installs it again then.",
        "delete this folder",
    )?;
    for name in there.names.iter().filter(|name| links::is_our_name(name)) {
        links::remove(name, &there.folder)?;
    }
    links::delete(&there.folder)?;
    print_error("A project may still name this version. `auris setup` installs it again then");
    Ok(done(
        format!("Removed {title}, which had {megabytes} MB"),
        json,
    ))
}

/// Refuses a version that this computer has chosen. A folder that is gone chooses nothing.
fn unused(there: &There) -> Result<(), Failure> {
    let uses = Computer::read()?.uses(there.tool, &there.number, there.gcc.as_deref());
    let (uses, gone): (Vec<_>, Vec<_>) = uses
        .into_iter()
        .partition(|place| place == ALL_PROJECTS || Path::new(place).is_dir());
    if !uses.is_empty() {
        return Err(Failure::failed(format!(
            "this computer uses {} for {}. End that first, with `auris tools use {} --reset`, or with --all too",
            there.title(),
            uses.join(", "),
            there.tool.id()
        )));
    }
    for folder in gone {
        print_error(&format!(
            "This computer chose it for {folder} too, but that folder is gone, so it does not count"
        ));
    }
    Ok(())
}

/// A yes before something goes.
fn agreed(options: &Options, what: &str, about: &str, then: &str) -> Result<(), Failure> {
    if options.has("--yes") {
        return Ok(());
    }
    if !prompt::allowed() {
        return Err(Failure::usage(format!(
            "nothing was removed. Add --yes to delete {what}"
        )));
    }
    output::print(&format!("{what}\n{about}"));
    let answers = [
        (false, "No".into(), "keep it".into()),
        (true, "Yes".into(), then.into()),
    ];
    match prompt::select("Delete it?", &answers, None)? {
        true => Ok(()),
        false => Err(Failure::failed("nothing was removed")),
    }
}

/// If the version is somebody else's, only the name that Auris made for it can go.
fn remove_name(
    options: &Options,
    tool: Tool,
    wanted: &Wanted,
    fitting: &[&There],
    json: bool,
) -> Result<String, Failure> {
    for there in fitting {
        for name in there.names.iter().filter(|name| name.starts_with(PREFIX)) {
            if !matches!(
                links::state(name, &there.folder)?,
                State::Right | State::Old
            ) {
                continue;
            }
            unused(there)?;
            let folder = there.folder.display();
            agreed(
                options,
                &format!("the name {name} in rustup"),
                &format!(
                    "The compiler in {folder} is not from Auris, so it stays. A project that names this version needs `auris setup` then."
                ),
                "delete the name",
            )?;
            if links::remove(name, &there.folder)? {
                print_error("A project may name this version. `auris setup` makes the name again");
                return Ok(done(
                    format!(
                        "Removed only the name {name} in rustup. The compiler in {folder} is not from Auris, so it stays"
                    ),
                    json,
                ));
            }
        }
    }
    Err(Failure::failed(match fitting.first() {
        Some(there) => format!(
            "Auris did not install {}, in {}, so it does not remove it",
            there.title(),
            there.folder.display()
        ),
        None => format!(
            "{} {} is not on this computer. `auris tools list` shows what is there",
            tool.title(),
            shown(wanted)
        ),
    }))
}

fn done(text: String, json: bool) -> String {
    match json {
        true => object(&[("ok", "true".into()), ("done", string(&text))]),
        false => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pin_changes_nothing_else_in_its_file() {
        let wanted = Wanted::parse(Tool::Compiler, "1.99.0.0-gcc-15").unwrap();
        let old = "# mine\n[toolchain]\nchannel = \"esp\" # old\nprofile = \"minimal\"\n";
        assert_eq!(
            with_channel(old, &wanted).unwrap(),
            "# mine\n[toolchain]\nchannel = \"auris-esp32-1.99.0.0-gcc-15\" # old\nprofile = \"minimal\"\n"
        );
        let fresh = with_channel("", &wanted).unwrap();
        assert_eq!(with_channel(&fresh, &wanted).unwrap(), fresh);
        assert!(with_channel("[toolchain]\n", &wanted).is_err());

        let settings = "schema = 1\n\n[app]\nprofile = \"micro\"\n";
        let with = with_espflash(settings, Some("4.8.0")).unwrap();
        assert!(with.ends_with("[tools]\nespflash = \"4.8.0\"\n"), "{with}");
        let other = with_espflash(&with, Some("4.9.0")).unwrap();
        assert_eq!(other, with.replace("4.8.0", "4.9.0"));
        assert_eq!(with_espflash(&other, None).unwrap(), settings);
        assert_eq!(with_espflash(settings, None).unwrap(), settings);
        let middle = "[tools]\nespflash = \"4.8.0\"\n[app]\nespflash = 1\n";
        assert_eq!(
            with_espflash(middle, None).unwrap(),
            "[app]\nespflash = 1\n"
        );
    }
}
