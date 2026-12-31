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
    doctor, emulator,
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
    if options.word.as_deref() == Some(EMULATOR) {
        return install_emulator(options, json);
    }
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
    // Offered, and not installed unasked: nothing needs it but `test --emulator`.
    if options.word.is_none() && has_emulator() && emulator::find().is_err() {
        text += "\nThe emulator, for `auris test --emulator`, is extra: `auris setup emulator`";
    }
    Ok(if json {
        object(&[("ok", "true".into()), parts])
    } else {
        text
    })
}

const EMULATOR: &str = "emulator";

/// Espressif's emulator is known to Auris for this computer only.
fn has_emulator() -> bool {
    cfg!(all(target_os = "macos", target_arch = "aarch64"))
}

fn emulator_download() -> Download {
    let number = version("QEMU_VERSION");
    let file = number.replacen('-', "_", 1);
    Download {
        version: number.into(),
        address: format!(
            "https://github.com/espressif/qemu/releases/download/esp-develop-{number}/qemu-xtensa-softmmu-esp_develop_{file}-aarch64-apple-darwin.tar.xz"
        ),
        sha256: Some(version("QEMU_SHA256_aarch64_apple_darwin").into()),
        // Unpacked here, so it needs no right to run.
        is_zip: true,
    }
}

fn install_emulator(options: &Options, json: bool) -> Result<String, Failure> {
    if !has_emulator() {
        return Err(Failure::failed(
            "Auris knows Espressif's emulator only for Macs with Apple silicon",
        ));
    }
    let folder = emulator::folder()?;
    let download = emulator_download();
    let there = emulator::find().is_ok();
    let done = |text: &str| {
        Ok(match json {
            true => object(&[
                ("ok", "true".into()),
                ("folder", string(&folder.display().to_string())),
            ]),
            false => text.to_owned(),
        })
    };
    if there {
        return done("The emulator is there already. Nothing to install");
    }
    if !json {
        output::print(&format!(
            "Espressif's emulator {}, about 5 MB\n    from {}\n    to   {}\nIts checksum is compared with the one in this command. It also uses libraries from Homebrew, and this installs none of them.",
            download.version,
            download.address,
            folder.display()
        ));
    }
    if options.has("--dry-run") {
        return done("This was only the plan. Nothing was installed");
    }
    if !options.has("--yes") {
        if !prompt::allowed() {
            return Err(Failure::usage(
                "nothing was installed. Add --yes to install this",
            ));
        }
        let answers = [
            (true, "Yes".into(), "install this now".into()),
            (false, "No".into(), "change nothing".into()),
        ];
        if !prompt::select("Install this?", &answers, None)? {
            return Err(Failure::failed("nothing was installed"));
        }
    }
    let _lock = lock(&toolchain::auris_home()?)?;
    unpack_emulator(&folder, &download)?;
    done("The emulator is installed. Next: auris test --emulator")
}

/// The program appears in `folder` only if it starts.
fn unpack_emulator(folder: &Path, download: &Download) -> Result<(), Failure> {
    let program = emulator::program_in(folder);
    let inside = folder.join("qemu");
    if inside.exists() {
        return Err(Failure::failed(format!(
            "{} is there, but {} does not run. It may need libraries from Homebrew: brew install libgcrypt glib pixman sdl2 libslirp. Or move the folder away",
            inside.display(),
            program.display()
        )));
    }
    create(folder)?;
    let work = Work::in_folder(folder)?;
    let archive = work.fetch(download)?;
    let new = work.0.join("new");
    create(&new)?;
    let mut tar = Command::new("tar");
    tar.arg("-xf").arg(&archive).arg("-C").arg(&new);
    finish("unpacking", &mut tar, "")?;
    if !emulator::is_right(&emulator::program_in(&new)) {
        return Err(Failure::failed(
            "the emulator does not start, so it was not installed. It needs libraries from Homebrew: brew install libgcrypt glib pixman sdl2 libslirp",
        ));
    }
    rename(&new.join("qemu"), &inside)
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
    // It keeps one link to its libclang for each person, ~/.espup/esp-clang, and replaces it each time.
    // In a home of its own, the link of another installation stays as it is.
    let espup_home = work.0.join("home");
    create(&espup_home)?;
    espup.env("HOME", espup_home);
    espup.env("CARGO_HOME", toolchain::cargo_home()?);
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
    let id = Tool::Compiler.id();
    links::mark(&new, id, &part.version, Some(gcc), &part.address)?;
    if folder.exists() {
        // One of ours that is broken, or it would not be installed again.
        links::delete(folder)?;
    }
    rename(&new, folder)
}

/// On Windows, espup writes into the settings of the user, where every other program sees them. It
/// saves them first, and afterwards takes back only what leads into the folder of the installation. So
/// whatever somebody else changes in the meantime stays. The saved file is in that folder, so the next
/// `setup` does the same after one that was stopped.
struct UserSettings(Option<PathBuf>);

impl UserSettings {
    const KEY: &str = r"HKCU\Environment";
    const FILE: &str = "environment.reg";

    fn save(folder: &Path) -> Result<Self, Failure> {
        if !cfg!(windows) {
            return Ok(Self(None));
        }
        Self::export(&folder.join(Self::FILE))?;
        Ok(Self(Some(folder.to_owned())))
    }

    fn export(file: &Path) -> Result<(), Failure> {
        let mut reg = Command::new("reg");
        finish(
            "reg",
            reg.args(["export", Self::KEY]).arg(file).arg("/y"),
            "",
        )
    }

    fn restore(&self) -> Result<(), Failure> {
        let Some(folder) = &self.0 else {
            return Ok(());
        };
        let now = folder.join("environment-now.reg");
        Self::export(&now)?;
        let read = |file: &Path| {
            fs::read(file)
                .map(|bytes| utf16(&bytes))
                .map_err(|e| Failure::failed(format!("cannot read {}: {e}", file.display())))
        };
        // What was in PATH of this command can be in the settings now, and nobody has added it there.
        let mut inherited = env::var("PATH").unwrap_or_default();
        if let Ok(cargo) = toolchain::cargo_home() {
            inherited += &format!(";{}", cargo.join("bin").display());
        }
        let back = restored(
            &read(&folder.join(Self::FILE))?,
            &read(&now)?,
            &folder.to_string_lossy(),
            &inherited,
        );
        let Some(back) = back else {
            return Ok(());
        };
        let file = folder.join("environment-back.reg");
        let bytes: Vec<u8> = std::iter::once(0xfeff)
            .chain(back.encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect();
        fs::write(&file, bytes)
            .map_err(|e| Failure::failed(format!("cannot write {}: {e}", file.display())))?;
        let mut reg = Command::new("reg");
        finish("reg", reg.arg("import").arg(&file), "")
    }
}

/// What `reg export` writes, or plain text.
fn utf16(bytes: &[u8]) -> String {
    let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]) else {
        return String::from_utf8_lossy(bytes).into_owned();
    };
    from_utf16le(rest)
}

fn from_utf16le(bytes: &[u8]) -> String {
    let units = bytes.as_chunks::<2>().0.iter();
    let units: Vec<u16> = units.map(|pair| u16::from_le_bytes(*pair)).collect();
    String::from_utf16_lossy(&units)
}

/// A value in a .reg file.
struct Value {
    text: String,
    /// `hex(2):`, for a text with names of variables in it, such as `%USERPROFILE%`.
    expands: bool,
    /// Its line as it was.
    line: String,
}

/// The value of one name in the text of a .reg file. A long one goes over several lines.
fn value_of(file: &str, name: &str) -> Option<Value> {
    let start = format!("\"{name}\"=").to_lowercase();
    let mut lines = file.lines().map(str::trim_end);
    let first = lines.find(|line| line.to_lowercase().starts_with(&start))?;
    let mut line = first.to_owned();
    while line.ends_with('\\') && line.contains("=hex") {
        line.pop();
        line.push_str(lines.next()?.trim_start());
    }
    let data = &line[start.len()..];
    let (text, expands) = match data.strip_prefix("hex(2):") {
        Some(hex) => {
            let bytes = hex.split(',').filter(|byte| !byte.is_empty());
            let bytes: Vec<u8> = bytes
                .map(|byte| u8::from_str_radix(byte.trim(), 16))
                .collect::<Result<_, _>>()
                .ok()?;
            let text = from_utf16le(&bytes);
            (text.trim_end_matches('\0').to_owned(), true)
        }
        None => {
            let quoted = data.strip_prefix('"')?.strip_suffix('"')?;
            let mut text = String::new();
            let mut chars = quoted.chars();
            while let Some(c) = chars.next() {
                text.push(if c == '\\' { chars.next()? } else { c });
            }
            (text, false)
        }
    };
    Some(Value {
        text,
        expands,
        line,
    })
}

fn line_of(name: &str, text: &str, expands: bool) -> String {
    if !expands {
        let text = text.replace('\\', "\\\\").replace('"', "\\\"");
        return format!("\"{name}\"=\"{text}\"");
    }
    let bytes = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes);
    let bytes: Vec<_> = bytes.map(|byte| format!("{byte:02x}")).collect();
    format!("\"{name}\"=hex(2):{}", bytes.join(","))
}

/// What to import so that nothing leads into `temporary` any more. `before` and `now` are exports of
/// the settings, and `inherited` is the PATH that the installer got. `None` if nothing has to change.
fn restored(before: &str, now: &str, temporary: &str, inherited: &str) -> Option<String> {
    let plain = |path: &str| {
        let path = path.replace('/', "\\").to_lowercase();
        path.trim_end_matches('\\').to_owned()
    };
    let temporary = plain(temporary);
    let inside = |path: &str| plain(path).starts_with(&temporary);
    let entries = |text: &str| -> Vec<String> {
        let entries = text.split(';').filter(|entry| !entry.is_empty());
        entries.map(str::to_owned).collect()
    };
    let mut lines = Vec::new();
    for name in ["LIBCLANG_PATH", "CLANG_PATH"] {
        if value_of(now, name).is_some_and(|value| inside(&value.text)) {
            lines.push(match value_of(before, name) {
                Some(old) => old.line,
                None => format!("\"{name}\"=-"),
            });
        }
    }
    let path = value_of(now, "PATH");
    if let Some(path) = path.filter(|path| entries(&path.text).iter().any(|e| inside(e))) {
        let old = value_of(before, "PATH");
        let mut kept = old.as_ref().map_or(Vec::new(), |old| entries(&old.text));
        let known: Vec<_> = kept
            .iter()
            .chain(&entries(inherited))
            .map(|e| plain(e))
            .collect();
        let added: Vec<_> = entries(&path.text)
            .into_iter()
            .filter(|entry| !inside(entry) && !known.contains(&plain(entry)))
            .collect();
        lines.push(match old {
            Some(old) if added.is_empty() => old.line,
            old => {
                let expands = old.map_or(path.expands, |old| old.expands);
                kept.extend(added);
                match kept.is_empty() {
                    true => "\"PATH\"=-".into(),
                    false => line_of("PATH", &kept.join(";"), expands),
                }
            }
        });
    }
    (!lines.is_empty()).then(|| {
        format!(
            "Windows Registry Editor Version 5.00\r\n\r\n[HKEY_CURRENT_USER\\Environment]\r\n{}\r\n",
            lines.join("\r\n")
        )
    })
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
                // One that was stopped while espup ran may have left changed settings.
                if cfg!(windows) && entry.path().join(UserSettings::FILE).is_file() {
                    UserSettings(Some(entry.path())).restore()?;
                }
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
    links::mark(&new, name, &download.version, None, &download.address)?;
    if folder.exists() {
        if !links::is_our_tool(&folder, name) {
            return Err(Failure::failed(format!(
                "{} is there, and Auris did not make it. Look what it is, and move it away",
                folder.display()
            )));
        }
        // A broken one, or it would not be installed again.
        links::delete(&folder)?;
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

    /// As `reg export` writes it, and as espup may leave it.
    #[test]
    fn only_settings_that_lead_into_the_installation_change_back() {
        const HEAD: &str =
            "Windows Registry Editor Version 5.00\r\n\r\n[HKEY_CURRENT_USER\\Environment]\r\n";
        let temporary = r"C:\Users\A\.auris\toolchains\.download-7";
        let file = |lines: &[&str]| format!("{HEAD}{}\r\n", lines.join("\r\n"));
        let back = |before: &str, now: &str| {
            restored(before, now, temporary, r"C:\Windows;C:\Users\A\.cargo\bin")
        };
        let mine = line_of("Path", r"%USERPROFILE%\bin;D:\tools", true);
        let old_clang = r#""LIBCLANG_PATH"="D:\\clang\\bin""#;
        let before = file(&[&mine, old_clang]);
        // Nothing of the installation is there, so whatever changed is somebody else's.
        assert_eq!(back(&before, &file(&[r#""Path"="E:\\new""#])), None);

        // espup has written the whole PATH of its own process, as plain text, and more.
        let path = format!(
            r"{temporary}\toolchains\auris\bin;%USERPROFILE%\bin;D:\tools;C:\Windows;C:\Users\A\.cargo\bin"
        );
        let clang = line_of("LIBCLANG_PATH", &format!(r"{temporary}\llvm"), false);
        let new_clang = line_of("CLANG_PATH", &format!(r"{temporary}\llvm\clang.exe"), false);
        let now = file(&[&line_of("PATH", &path, false), &clang, &new_clang]);
        let expected = file(&[old_clang, r#""CLANG_PATH"=-"#, &mine]);
        assert_eq!(back(&before, &now), Some(expected));

        // What another program added in the meantime stays.
        let now = file(&[
            &line_of("PATH", &format!(r"{path};E:\new"), false),
            old_clang,
        ]);
        let expected = file(&[&line_of("PATH", r"%USERPROFILE%\bin;D:\tools;E:\new", true)]);
        assert_eq!(back(&before, &now), Some(expected));
        let read = value_of(&before, "PATH").unwrap();
        assert!(read.expands && read.text == r"%USERPROFILE%\bin;D:\tools");
        // A long value goes over several lines.
        let long = mine.replacen(",00,", ",00,\\\r\n  ", 2);
        assert_eq!(value_of(&file(&[&long]), "path").unwrap().text, read.text);
    }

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
    fn the_emulator_appears_only_when_it_starts() {
        let home = home("emulator");
        let number = version("QEMU_VERSION").replacen('-', "_", 1);
        let archive = |says: &str| {
            let from = home.join("from");
            let _ = fs::remove_dir_all(&from);
            let program = emulator::program_in(&from);
            fs::create_dir_all(program.parent().unwrap()).unwrap();
            fs::write(&program, format!("#!/bin/sh\necho '{says}'\n")).unwrap();
            allow_running(&program).unwrap();
            let file = home.join("qemu.tar.xz");
            let mut tar = Command::new("tar");
            tar.arg("-cJf").arg(&file).arg("-C").arg(&from).arg("qemu");
            assert!(tar.status().unwrap().success());
            fs::read(file).unwrap()
        };
        fs::create_dir_all(&home).unwrap();
        let folder = home.join("to");

        let other = archive("QEMU emulator version 1 (other)");
        let file = download(serve(Some(other.clone())), "qemu.tar.xz.zip", &other);
        let failure = unpack_emulator(&folder, &file).unwrap_err();
        assert!(
            failure.message().contains("does not start"),
            "{}",
            failure.message()
        );
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);

        let right = archive(&format!("QEMU emulator version 9 (esp_develop_{number})"));
        let file = download(serve(Some(right.clone())), "qemu.tar.xz.zip", &right);
        unpack_emulator(&folder, &file).unwrap();
        assert!(emulator::is_right(&emulator::program_in(&folder)));
        assert!(unpack_emulator(&folder, &file).is_err());
        fs::remove_dir_all(&home).unwrap();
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
        // The mark says that it is one of Auris.
        fs::write(broken.join(links::MARK), "").unwrap();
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
        assert!(broken.join(links::MARK).is_file());
        // Without the mark and with other files in it, somebody else made it.
        fs::remove_file(broken.join(links::MARK)).unwrap();
        fs::write(broken.join("notes"), "x").unwrap();
        let file = download(serve(Some(zip.clone())), "x.zip", &zip);
        let failure = install_tool(&home, "espflash", &file).unwrap_err();
        assert!(failure.message().contains("Auris did not make it"));
        assert!(broken.join("notes").is_file());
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
