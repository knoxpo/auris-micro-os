//! `auris setup`: installs what `build` and `flash` need, in the home folder and without a
//! password. It shows everything first, and installs nothing without a yes.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use sha2::{Digest, Sha256};

use crate::{
    IS_RELEASE,
    choice::{self, By, Choice, PREFIX, Tool, Wanted},
    commands::Options,
    doctor,
    links::{self, State},
    output::{self, Failure, array, object, print_error, string},
    prompt,
    toolchain::{self, Compiler, Espflash, OLD_NAME, no_start, version, with_gcc},
    ui,
};

const COMPILER: &str = "ESP32 compiler";
const LINK: &str = "name in rustup";

/// Something to install.
pub struct Part {
    name: &'static str,
    version: String,
    there: bool,
    /// In MB, on an Apple silicon Mac. Others differ a little.
    size: u32,
    address: String,
    folder: PathBuf,
    /// No checksum in this command belongs to it.
    unknown: bool,
}

pub fn run(options: &Options, json: bool) -> Result<String, Failure> {
    let choices = match &options.word {
        None => vec![
            choice::here(Tool::Compiler)?.clone(),
            choice::here(Tool::Espflash)?.clone(),
        ],
        Some(word) => {
            let (tool, wanted) = Tool::parse(word)?;
            vec![asked(
                tool,
                wanted.unwrap_or_else(|| Wanted::release(tool)),
            )?]
        }
    };
    let (parts, done) = go(&choices, options, json)?;
    let mut text = done;
    if options.word.is_some() && !options.has("--dry-run") {
        text += ". No project uses it because of that. `auris tools use` chooses it";
    }
    let parts = ("parts", array(parts.iter().map(Part::json)));
    Ok(if json {
        object(&[("ok", "true".into()), parts])
    } else {
        text
    })
}

/// For a version that was named in a command, and that no project has to use.
pub fn asked(tool: Tool, wanted: Wanted) -> Result<Choice, Failure> {
    if wanted.number().is_none() {
        return Err(Failure::usage(format!(
            "only a version can be installed, such as {}@{}",
            tool.id(),
            Wanted::release(tool).text()
        )));
    }
    Ok(Choice {
        tool,
        pinned: wanted.clone(),
        wanted,
        by: By::Release,
    })
}

/// Shows the plan for these tools, asks, and installs. Returns the plan as it was, and the last line.
pub fn go(
    choices: &[Choice],
    options: &Options,
    json: bool,
) -> Result<(Vec<Part>, String), Failure> {
    let computer = computer(env::consts::OS, env::consts::ARCH)?;
    let home = toolchain::auris_home()?;
    let parts = plan(choices, computer, &home)?;
    let is_complete = parts.iter().all(|part| part.there);
    let downloads = parts.iter().any(|part| !part.there && part.size > 0);
    let needs = missing_programs(downloads);
    let fields = || vec![("parts", array(parts.iter().map(Part::json)))];
    if !json {
        output::print(&describe(&parts, needs.is_empty()));
    }
    if options.has("--dry-run") {
        for need in &needs {
            print_error(need);
        }
        return Ok((
            parts,
            "This was only the plan. Nothing was installed".into(),
        ));
    }
    if !needs.is_empty() {
        let message = format!("{}. Then run `auris setup` again", needs.join(". "));
        return Err(Failure::failed(message).with_fields(fields()));
    }
    if is_complete {
        return Ok((
            parts,
            "Everything is there already. Nothing to install".into(),
        ));
    }
    if !options.has("--yes") {
        if !prompt::allowed() {
            let message = "nothing was installed. Add --yes to install this";
            return Err(Failure::usage(message).with_fields(fields()));
        }
        let answers = [
            (true, "Yes".into(), "install this now".into()),
            (false, "No".into(), "change nothing".into()),
        ];
        if !prompt::select("Install this?", &answers, None)? {
            return Err(Failure::failed("nothing was installed"));
        }
    }

    let _lock = lock(&home)?;
    // Another `setup` may have done it by now.
    let now = plan(choices, computer, &home)?;
    let wanted: Vec<_> = now.iter().filter(|part| !part.there).collect();
    let count = wanted.len();
    for (i, part) in wanted.into_iter().enumerate() {
        let name = part.title();
        print_error(&format!("Installing {} of {count}: {name}", i + 1));
        install(part, choices, computer, &home)
            .map_err(|failure| failure.with_hint("Run `auris setup` again to go on"))?;
    }
    if options.word.is_none() {
        doctor::after_setup(json)?;
        return Ok((parts, "Everything is installed. Next: auris new".into()));
    }
    Ok((parts, "Everything is installed".into()))
}

/// Only one command at a time changes the tools. It waits for another one.
pub fn lock(home: &Path) -> Result<fs::File, Failure> {
    create(home)?;
    let file = home.join("tools.lock");
    let failed = |e: io::Error| Failure::failed(format!("cannot lock {}: {e}", file.display()));
    let lock = fs::File::create(&file).map_err(failed)?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => {
            print_error("Another `auris` is changing the tools. Waiting for it");
            lock.lock().map_err(failed)?;
        }
        Err(fs::TryLockError::Error(e)) => return Err(failed(e)),
    }
    // It ends with the file, also if the program is stopped.
    Ok(lock)
}

/// The name that rustup, espup and espflash use for this computer. This program can have
/// another one: on Linux it does not depend on a C library, but they do.
fn computer(system: &str, processor: &str) -> Result<&'static str, Failure> {
    Ok(match (system, processor) {
        ("macos", "aarch64") => "aarch64-apple-darwin",
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        ("windows", "x86_64") => "x86_64-pc-windows-msvc",
        ("macos", _) => {
            return Err(Failure::failed(
                "Espressif has no Rust compiler for Macs with an Intel processor. Use a Mac with Apple silicon, or Linux",
            ));
        }
        _ => {
            return Err(Failure::failed(format!(
                "Auris has not chosen the tools for {system} on {processor} yet"
            )));
        }
    })
}

impl Part {
    fn title(&self) -> String {
        // Any version of rustup will do.
        if self.there && self.name == "rustup" {
            return self.name.into();
        }
        format!("{} {}", self.name, self.version)
    }

    fn json(&self) -> String {
        object(&[
            ("name", string(self.name)),
            ("version", string(&self.version)),
            ("there", self.there.to_string()),
            ("download_mb", self.size.to_string()),
            ("address", string(&self.address)),
            ("folder", string(&self.folder.display().to_string())),
        ])
    }
}

fn plan(choices: &[Choice], computer: &str, home: &Path) -> Result<Vec<Part>, Failure> {
    let cargo = toolchain::cargo_home()?;
    let of = |tool| choices.iter().find(|choice| choice.tool == tool);
    let tool = |name, key, number: Option<&str>, there, size| {
        let download = Download::new(key, number, computer);
        Part {
            name,
            there,
            size,
            folder: toolchain::tool_folder(home, name, &download.version),
            unknown: download.sha256.is_none(),
            version: download.version,
            address: download.address,
        }
    };
    let mut parts = Vec::new();
    if let Some(choice) = of(Tool::Compiler) {
        let rustup = toolchain::check_rustup().is_ok();
        parts.push(Part {
            folder: cargo.join("bin"),
            ..tool("rustup", "RUSTUP", None, rustup, 11)
        });
        // Only the repository needs it, to build this command. A project does not.
        if !IS_RELEASE {
            parts.push(Part {
                name: "Rust",
                version: version("RUST_VERSION").into(),
                there: rustup && toolchain::check_host_rust().is_ok(),
                size: 91,
                address: "https://static.rust-lang.org/dist".into(),
                folder: toolchain::rustup_toolchains()?,
                unknown: false,
            });
        }
        parts.extend(plan_compiler(choice, rustup, computer, home)?);
    }
    if let Some(choice) = of(Tool::Espflash) {
        let found = Espflash::look(choice);
        let Some(number) = choice.wanted.number() else {
            let found = found?;
            parts.push(Part {
                version: found.number,
                folder: found.program,
                ..tool("espflash", "ESPFLASH", None, true, 8)
            });
            return Ok(parts);
        };
        parts.push(tool("espflash", "ESPFLASH", Some(number), found.is_ok(), 8));
    }
    Ok(parts)
}

/// The compiler, what installs it, and its name in rustup.
fn plan_compiler(
    choice: &Choice,
    rustup: bool,
    computer: &str,
    home: &Path,
) -> Result<Vec<Part>, Failure> {
    let part = |version: String, there, folder| Part {
        name: COMPILER,
        version,
        there,
        size: 289,
        address: "https://github.com/esp-rs/rust-build and Espressif's releases of GCC and LLVM"
            .into(),
        folder,
        unknown: false,
    };
    let found = match rustup {
        true => Compiler::look(choice).and_then(|found| found.gcc.clone().map(|_| found)),
        false => Err(Failure::failed("rustup is missing")),
    };
    let Some(number) = choice.wanted.number() else {
        // Somebody else brought this one, so nothing can be installed here.
        let found = found?;
        return Ok(vec![part(found.number, true, found.sysroot)]);
    };
    let gcc = match (&found, choice.wanted.gcc()) {
        (_, Some(gcc)) => gcc.to_owned(),
        (Ok(found), None) => found.gcc.clone()?.version,
        (Err(_), None) => version("XTENSA_GCC_VERSION").into(),
    };
    let own = toolchain::compilers_folder()?.join(format!("esp32-{number}-gcc-{gcc}"));
    let name = format!("{PREFIX}{number}-gcc-{gcc}");
    let folder = match &found {
        // The name, and not where that leads to, in case it is changed later.
        Ok(found) if found.runs == OLD_NAME => {
            let folder = toolchain::in_rustup(OLD_NAME)?;
            if folder.is_dir() {
                folder
            } else {
                found.sysroot.clone()
            }
        }
        Ok(found) => choice::real(&found.sysroot),
        Err(_) => own,
    };
    // Before anything is installed, and before anybody is asked.
    let link = links::state(&name, &folder)?;
    if link == State::Foreign {
        return Err(links::refuse(&name)?);
    }
    let mut parts = Vec::new();
    // It has no other use than to install the compiler.
    if found.is_err() {
        let download = Download::new("ESPUP", None, computer);
        parts.push(Part {
            name: "espup",
            there: espup(home).is_some(),
            size: 11,
            folder: toolchain::tool_folder(home, "espup", &download.version),
            version: download.version,
            address: download.address,
            unknown: false,
        });
    }
    parts.push(part(number.into(), found.is_ok(), folder.clone()));
    parts.push(Part {
        name: LINK,
        version: name,
        there: link == State::Right,
        size: 0,
        address: String::new(),
        folder,
        unknown: false,
    });
    Ok(parts)
}

fn describe(parts: &[Part], complete: bool) -> String {
    let mut text = String::from("Auris needs these on this computer:\n");
    let mut size = 0;
    for part in parts {
        let title = part.title();
        if part.there {
            text += &format!("\n  {title:<26} already there");
            continue;
        }
        if part.name == LINK {
            text += &format!("\n  {title}\n    leads to {}", part.folder.display());
            continue;
        }
        size += part.size;
        text += &format!(
            "\n  {title:<26} will be installed, {} MB\n    from {}\n    to   {}",
            part.size,
            part.address,
            part.folder.display()
        );
    }
    if size == 0 {
        return text;
    }
    text += &format!("\n\nAbout {size} MB to download.");
    let missing = |name: &str| parts.iter().any(|p| p.name == name && !p.there);
    if missing(COMPILER) {
        text += " The compiler takes 1.4 GB on the disk.\nespup downloads the compiler. It trusts the address (HTTPS) and compares no checksum.";
        text += "\nIt gets a folder of its own. No toolchain that is there already changes.";
    }
    for part in parts.iter().filter(|p| !p.there && p.unknown) {
        text += &format!(
            "\nThis command knows no checksum for {}, so it trusts the address (HTTPS).",
            part.title()
        );
    }
    text += "\nThe other files are compared with checksums in this command. No password is needed.";
    if !complete {
        text += "\nSomething has to be installed by hand first:";
    }
    text
}

/// What only the system's own installer can bring, and how.
fn missing_programs(downloads: bool) -> Vec<String> {
    let mut missing: Vec<_> = toolchain::check_c_linker()
        .err()
        .map(|failure| failure.message().to_owned())
        .into_iter()
        .collect();
    let programs: &[&str] = if cfg!(target_os = "linux") {
        &["curl", "unzip"]
    } else {
        &["curl", "tar"]
    };
    for program in programs {
        if downloads && toolchain::in_path(program).is_none() {
            let hint = if cfg!(target_os = "linux") {
                ". Install it, such as with `sudo apt install curl unzip`"
            } else {
                ", although the system brings it. Check PATH"
            };
            missing.push(format!("{program} is missing{hint}"));
        }
    }
    missing
}

fn install(part: &Part, choices: &[Choice], computer: &str, home: &Path) -> Result<(), Failure> {
    let get = |key, number| install_tool(home, part.name, &Download::new(key, number, computer));
    match part.name {
        "rustup" => {
            let work = Work::new(home)?;
            let file = work.fetch(&Download::new("RUSTUP", None, computer))?;
            let mut rustup = Command::new(file);
            rustup.args(["-y", "--no-modify-path", "--profile", "minimal"]);
            rustup.args(["--default-toolchain", "none"]);
            finish("rustup-init", &mut rustup, "")
        }
        "Rust" => {
            let mut rustup = toolchain::rustup();
            rustup.args(["toolchain", "install", &part.version, "--no-self-update"]);
            finish("rustup", rustup.args(["--profile", "minimal"]), "")
        }
        COMPILER => install_compiler(home, choices, part, computer),
        LINK => links::make(&part.version, &part.folder),
        "espup" => get("ESPUP", None),
        _ => get("ESPFLASH", Some(&part.version)),
    }
}

/// Lets espup work in a home of rustup that is only for this, and gives the finished folder its name.
/// So espup sees no toolchain that is there, and cannot replace one.
fn install_compiler(
    home: &Path,
    choices: &[Choice],
    part: &Part,
    computer: &str,
) -> Result<(), Failure> {
    let program = espup(home).ok_or_else(|| Failure::failed("espup is gone again"))?;
    let parent = toolchain::compilers_folder()?;
    let folder = &part.folder;
    if folder.exists() && !links::is_ours(folder) {
        return Err(Failure::failed(format!(
            "{} is there, and Auris did not finish or make it. Look what it is, and move it away",
            folder.display()
        )));
    }
    let work = Work::in_folder(&parent)?;
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    let (_, gcc) = name
        .split_once("-gcc-")
        .expect("the plan has both in the name");
    let mut espup = Command::new(program);
    espup.args(["install", "--targets", "esp32", "--name", "auris"]);
    espup.args(["--toolchain-version", &part.version]);
    espup.args(["--crosstool-toolchain-version", gcc]);
    espup.args(["--stable-version", version("RUST_VERSION")]);
    // Settings for the shell, which would name this folder. Nobody needs them.
    let export = if cfg!(windows) {
        "export.ps1"
    } else {
        "export.sh"
    };
    espup.arg("--export-file").arg(work.0.join(export));
    // The released espup looks for liblzma in Homebrew. macOS has its own copy here.
    if cfg!(target_os = "macos") {
        espup.env("DYLD_FALLBACK_LIBRARY_PATH", "/usr/lib");
    }
    // It calls rustup, which can be new. A rust-toolchain.toml in the current folder must not count,
    // and rustup must not install what one names.
    let path = env::var_os("PATH").unwrap_or_default();
    let folders = [toolchain::cargo_home()?.join("bin")];
    let folders = folders.into_iter().chain(env::split_paths(&path));
    let path = env::join_paths(folders)
        .map_err(|e| Failure::failed(format!("cannot add Cargo's folder to PATH: {e}")))?;
    espup.env("PATH", path).env("RUSTUP_AUTO_INSTALL", "0");
    espup.env("RUSTUP_HOME", &work.0).current_dir(&work.0);
    espup.env_remove("RUSTUP_TOOLCHAIN");
    // Everybody behind one internet address shares this limit, such as in an office.
    let hint = ". If that is about a rate limit, GitHub takes no more requests from your internet address for up to an hour. Wait, or set GITHUB_TOKEN";
    let settings = UserSettings::save(&work.0)?;
    let done = finish("espup", &mut espup, hint);
    settings.restore()?;
    done?;

    let new = work.0.join("toolchains").join("auris");
    let choice = choices.iter().find(|choice| choice.tool == Tool::Compiler);
    let choice = Choice {
        wanted: Wanted::Path(new.clone()),
        ..choice.expect("it was planned for one").clone()
    };
    // The advice in the message is for a path that a person chose.
    let failed = |failure: Failure| {
        let message = failure
            .message()
            .replace(&format!(". {}", choice.fix()), "");
        Failure::failed(format!("espup made no compiler that works: {message}"))
    };
    let found = Compiler::look(&choice).map_err(failed)?;
    let its_gcc = found.gcc.map_err(failed)?.version;
    if found.number != part.version || its_gcc != gcc {
        return Err(Failure::failed(format!(
            "espup brought the compiler {}, and not {}",
            with_gcc(&found.number, Some(&its_gcc)),
            with_gcc(&part.version, Some(gcc))
        )));
    }
    links::write_linker(&new, computer, gcc)?;
    links::mark(&new, &part.version, gcc, &part.address)?;
    if folder.exists() {
        // One of ours that is broken, or it would not be installed again.
        fs::remove_dir_all(folder)
            .map_err(|e| Failure::failed(format!("cannot delete {}: {e}", folder.display())))?;
    }
    rename(&new, folder)
}

/// On Windows, espup writes these into the settings of the user, where every other program sees them.
/// They get their old values back.
struct UserSettings(Option<PathBuf>, Vec<&'static str>);

impl UserSettings {
    const KEY: &str = r"HKCU\Environment";
    const NAMES: [&str; 3] = ["PATH", "LIBCLANG_PATH", "CLANG_PATH"];

    fn save(folder: &Path) -> Result<Self, Failure> {
        if !cfg!(windows) {
            return Ok(Self(None, Vec::new()));
        }
        let file = folder.join("environment.reg");
        let mut reg = Command::new("reg");
        finish(
            "reg",
            reg.args(["export", Self::KEY]).arg(&file).arg("/y"),
            "",
        )?;
        let is_there = |name: &&str| {
            let mut reg = Command::new("reg");
            let output = reg.args(["query", Self::KEY, "/v", name]).output();
            output.is_ok_and(|output| output.status.success())
        };
        let absent = Self::NAMES.into_iter().filter(|name| !is_there(name));
        Ok(Self(Some(file), absent.collect()))
    }

    fn restore(&self) -> Result<(), Failure> {
        let Some(file) = &self.0 else {
            return Ok(());
        };
        let mut reg = Command::new("reg");
        finish("reg", reg.arg("import").arg(file), "")?;
        for name in &self.1 {
            // It fails if espup did not get that far.
            let mut reg = Command::new("reg");
            let _ = reg.args(["delete", Self::KEY, "/v", name, "/f"]).output();
        }
        Ok(())
    }
}

/// The one that this command installed, or else one in PATH, if it is the right version.
fn espup(home: &Path) -> Option<PathBuf> {
    let version = version("ESPUP_VERSION");
    let own = toolchain::tool_folder(home, "espup", version).join(toolchain::exe("espup"));
    let right = |program: &PathBuf| {
        let mut espup = Command::new(program);
        if cfg!(target_os = "macos") {
            espup.env("DYLD_FALLBACK_LIBRARY_PATH", "/usr/lib");
        }
        let output = espup.arg("--version").output();
        output
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == format!("espup {version}"))
    };
    [Some(own), toolchain::in_path("espup")]
        .into_iter()
        .flatten()
        .find(right)
}

/// Runs an installer. What it prints goes to the error output, so that JSON stays alone.
/// `hint` follows the message if it fails.
fn finish(name: &str, command: &mut Command, hint: &str) -> Result<(), Failure> {
    let status = command
        .stdin(Stdio::null())
        .stdout(io::stderr())
        .status()
        .map_err(|e| no_start(name, &e))?;
    if status.success() {
        return Ok(());
    }
    Err(Failure::failed(format!(
        "{name} failed. Its message is above{hint}"
    )))
}

/// A file, with its checksum if this command knows it.
struct Download {
    version: String,
    address: String,
    sha256: Option<String>,
    is_zip: bool,
}

impl Download {
    /// `key` is the start of the names in scripts/versions.env. Without a number, it is the one there.
    fn new(key: &str, number: Option<&str>, computer: &str) -> Self {
        let tested = version(&format!("{key}_VERSION"));
        let number = number.unwrap_or(tested);
        let exe = if computer.contains("windows") {
            ".exe"
        } else {
            ""
        };
        let address = match key {
            "RUSTUP" => format!(
                "https://static.rust-lang.org/rustup/archive/{number}/{computer}/rustup-init{exe}"
            ),
            "ESPUP" => format!(
                "https://github.com/esp-rs/espup/releases/download/v{number}/espup-{computer}{exe}"
            ),
            _ => format!(
                "https://github.com/esp-rs/espflash/releases/download/v{number}/espflash-{computer}.zip"
            ),
        };
        let sha256 = version(&format!("{key}_SHA256_{}", computer.replace('-', "_")));
        Self {
            version: number.into(),
            is_zip: address.ends_with(".zip"),
            address,
            sha256: (number == tested).then(|| sha256.into()),
        }
    }
}

/// A folder for one download, which is gone in the end. Nothing in it is used before its
/// checksum was right.
struct Work(PathBuf);

impl Work {
    fn new(home: &Path) -> Result<Self, Failure> {
        Self::in_folder(&home.join("tools"))
    }

    /// Only while this command has the lock.
    fn in_folder(tools: &Path) -> Result<Self, Failure> {
        const NAME: &str = ".download-";
        create(tools)?;
        // Left behind by one that was interrupted.
        for entry in fs::read_dir(tools).into_iter().flatten().flatten() {
            if entry.file_name().to_string_lossy().starts_with(NAME) {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
        let folder = tools.join(format!("{NAME}{}", std::process::id()));
        create(&folder)?;
        Ok(Self(folder))
    }

    /// Returns a program that can run.
    fn fetch(&self, download: &Download) -> Result<PathBuf, Failure> {
        let name = download.address.rsplit('/').next().unwrap_or_default();
        let file = self.0.join(name);
        let mut curl = Command::new("curl");
        curl.args(["--fail", "--location", "--retry", "3"]);
        // The tests have a server on this computer.
        let protocols = if cfg!(test) { "=http,https" } else { "=https" };
        curl.args(["--proto", protocols]);
        curl.args(if ui::live() {
            &["--progress-bar"][..]
        } else {
            &["--silent", "--show-error"]
        });
        curl.arg("--output").arg(&file).arg(&download.address);
        let status = curl.stdin(Stdio::null()).status();
        if !status.map_err(|e| no_start("curl", &e))?.success() {
            return Err(Failure::failed(format!(
                "cannot download {}. The message of curl is above",
                download.address
            )));
        }
        let bytes = fs::read(&file)
            .map_err(|e| Failure::failed(format!("cannot read {}: {e}", file.display())))?;
        let digest = Sha256::digest(&bytes);
        let found: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        if let Some(expected) = download.sha256.as_ref().filter(|sha256| **sha256 != found) {
            return Err(Failure::failed(format!(
                "{} is not the expected file, so it was deleted. Its SHA-256 is {found}, but should be {expected}",
                download.address
            )));
        }
        if !download.is_zip {
            allow_running(&file)?;
        }
        Ok(file)
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Puts a program in a folder of its own, which appears only when it is complete.
fn install_tool(home: &Path, name: &str, download: &Download) -> Result<(), Failure> {
    let work = Work::new(home)?;
    let file = work.fetch(download)?;
    let new = work.0.join("new");
    create(&new)?;
    let program = new.join(toolchain::exe(name));
    if download.is_zip {
        // The tar of macOS and Windows reads this format, the one of Linux does not.
        let mut unpack = Command::new(if cfg!(target_os = "linux") {
            "unzip"
        } else {
            "tar"
        });
        if cfg!(target_os = "linux") {
            unpack.arg("-q").arg(&file).arg("-d").arg(&new);
        } else {
            unpack.arg("-xf").arg(&file).arg("-C").arg(&new);
        }
        finish("unpacking", &mut unpack, "")?;
        allow_running(&program)?;
    } else {
        rename(&file, &program)?;
    }
    let folder = toolchain::tool_folder(home, name, &download.version);
    if folder.exists() {
        // A broken one, or it would not be installed again.
        fs::remove_dir_all(&folder)
            .map_err(|e| Failure::failed(format!("cannot delete {}: {e}", folder.display())))?;
    }
    rename(&new, &folder)
}

fn create(folder: &Path) -> Result<(), Failure> {
    fs::create_dir_all(folder)
        .map_err(|e| Failure::failed(format!("cannot create {}: {e}", folder.display())))
}

fn rename(from: &Path, to: &Path) -> Result<(), Failure> {
    fs::rename(from, to)
        .map_err(|e| Failure::failed(format!("cannot create {}: {e}", to.display())))
}

fn allow_running(file: &Path) -> Result<(), Failure> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(file, fs::Permissions::from_mode(0o755))
            .map_err(|e| Failure::failed(format!("cannot change {}: {e}", file.display())))?;
    }
    #[cfg(windows)]
    let _ = file;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMPUTERS: [&str; 4] = [
        "aarch64-apple-darwin",
        "x86_64-unknown-linux-gnu",
        "aarch64-unknown-linux-gnu",
        "x86_64-pc-windows-msvc",
    ];

    #[test]
    fn every_computer_has_every_file() {
        assert_eq!(computer("macos", "aarch64").ok(), Some(COMPUTERS[0]));
        assert!(computer("macos", "x86_64").is_err());
        assert!(computer("windows", "aarch64").is_err());
        for computer in COMPUTERS {
            for key in ["RUSTUP", "ESPUP", "ESPFLASH"] {
                let file = Download::new(key, None, computer);
                let sha256 = file.sha256.unwrap();
                assert_eq!(sha256.len(), 64, "{key} {computer}");
                let hex = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
                assert!(sha256.chars().all(hex));
                assert!(file.address.contains(computer) && file.address.contains(&file.version));
            }
        }
        // A version that nobody has compared yet.
        let other = Download::new("ESPFLASH", Some("4.8.0"), COMPUTERS[0]);
        assert!(other.sha256.is_none() && other.address.contains("/v4.8.0/"));
        for key in ["RUST_VERSION", "XTENSA_VERSION"] {
            assert!(version(key).starts_with("1."));
        }
    }
}

/// Installs from a server on this computer, into a folder for the test.
#[cfg(all(test, unix))]
mod downloads {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };

    use super::*;

    /// Prints a word when it runs.
    const PROGRAM: &[u8] = b"#!/bin/sh\necho works\n";

    /// A server on this computer, which answers every request with this file, or with an error if
    /// there is none. Returns its address.
    fn serve(file: Option<Vec<u8>>) -> String {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", server.local_addr().unwrap());
        thread::spawn(move || {
            for stream in server.incoming() {
                let mut stream = stream.unwrap();
                let _ = stream.read(&mut [0; 4096]);
                let (state, body) = match &file {
                    Some(file) => ("200 OK", file.as_slice()),
                    None => ("404 Not Found", &[][..]),
                };
                let length = body.len();
                let head = format!(
                    "HTTP/1.1 {state}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body);
            }
        });
        address
    }

    fn home(test: &str) -> PathBuf {
        let home = env::temp_dir().join(format!("auris-setup-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        home
    }

    fn download(address: String, name: &str, expected: &[u8]) -> Download {
        let digest = Sha256::digest(expected);
        Download {
            version: "1.2.3".into(),
            address: format!("{address}/{name}"),
            sha256: Some(digest.iter().map(|byte| format!("{byte:02x}")).collect()),
            is_zip: name.ends_with(".zip"),
        }
    }

    fn tools(home: &Path) -> Vec<String> {
        let entries = fs::read_dir(home.join("tools")).unwrap().flatten();
        entries
            .map(|entry| entry.file_name().into_string().unwrap())
            .collect()
    }

    fn run(home: &Path, name: &str) -> String {
        let program = tool_path(home, name);
        let output = Command::new(program).arg("--version").output().unwrap();
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    fn tool_path(home: &Path, name: &str) -> PathBuf {
        toolchain::tool_folder(home, name, "1.2.3").join(toolchain::exe(name))
    }

    #[test]
    fn a_tool_appears_only_when_it_is_right() {
        let home = home("tool");
        let file = download(serve(Some(PROGRAM.into())), "espup-x", PROGRAM);
        install_tool(&home, "espup", &file).unwrap();
        assert_eq!(run(&home, "espup"), "works");
        assert_eq!(tools(&home), ["espup-1.2.3"]);

        // Another file than expected, and none at all. What is there stays.
        let other = serve(Some(b"#!/bin/sh\necho bad\n".into()));
        let failure = install_tool(&home, "espup", &download(other, "espup-x", PROGRAM));
        let message = failure.unwrap_err().message().to_owned();
        assert!(
            message.contains("is not the expected file, so it was deleted"),
            "{message}"
        );
        let failure = install_tool(&home, "new", &download(serve(None), "new-x", PROGRAM));
        assert!(
            failure
                .unwrap_err()
                .message()
                .starts_with("cannot download http")
        );
        assert_eq!(tools(&home), ["espup-1.2.3"]);
        assert_eq!(run(&home, "espup"), "works");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn it_goes_on_after_an_interruption() {
        let home = home("again");
        // From a zip file, over what an interrupted run and a broken tool have left.
        let broken = toolchain::tool_folder(&home, "espflash", "1.2.3");
        for folder in [&home.join("tools/.download-1"), &broken] {
            fs::create_dir_all(folder).unwrap();
            fs::write(folder.join("part"), "x").unwrap();
        }
        fs::write(home.join("espflash"), PROGRAM).unwrap();
        let mut zip = Command::new("/usr/bin/python3");
        zip.args(["-I", "-m", "zipfile", "-c", "x.zip", "espflash"]);
        assert!(zip.current_dir(&home).status().unwrap().success());
        let zip = fs::read(home.join("x.zip")).unwrap();
        let file = download(serve(Some(zip.clone())), "x.zip", &zip);
        install_tool(&home, "espflash", &file).unwrap();
        assert_eq!(run(&home, "espflash"), "works");
        assert_eq!(tools(&home), ["espflash-1.2.3"]);
        assert!(!broken.join("part").exists());
        fs::remove_dir_all(&home).unwrap();
    }

    /// Downloads about 30 MB. Run it after a change of scripts/versions.env:
    /// `cargo test -p auris-cli --target-dir target/host -- --ignored`
    #[test]
    #[ignore = "uses the network"]
    fn the_real_files_are_right() {
        let home = home("real");
        let computer = computer(env::consts::OS, env::consts::ARCH).unwrap();
        for (name, key) in [("espup", "ESPUP"), ("espflash", "ESPFLASH")] {
            let file = Download::new(key, None, computer);
            install_tool(&home, name, &file).unwrap();
            let program = toolchain::tool_folder(&home, name, &file.version);
            let mut program = Command::new(program.join(toolchain::exe(name)));
            program.env("DYLD_FALLBACK_LIBRARY_PATH", "/usr/lib");
            let output = program.arg("--version").output().unwrap();
            let version = String::from_utf8(output.stdout).unwrap();
            assert_eq!(version.trim(), format!("{name} {}", file.version));
        }
        // Only the download. Nothing is installed.
        let work = Work::new(&home).unwrap();
        work.fetch(&Download::new("RUSTUP", None, computer))
            .unwrap();
        drop(work);
        fs::remove_dir_all(&home).unwrap();
    }
}
