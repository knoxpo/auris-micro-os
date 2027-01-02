//! `auris setup`: installs what `build` and `flash` need, in the home folder and without a
//! password. It shows everything first, and installs nothing without a yes.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::Duration,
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
const SOURCE: &str = "source of its standard library";
const GCC: &str = "its GCC";
const LINK: &str = "name in rustup";

/// Something to install.
pub struct Part {
    name: &'static str,
    version: String,
    there: bool,
    /// In MB. Of a small one on an Apple silicon Mac, because others differ only a little.
    size: u32,
    address: String,
    folder: PathBuf,
    /// What of it has no checksum in this command.
    unknown: Vec<String>,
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
        is_archive: true,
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
    unpack(&archive, &new)?;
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
    let compiler = parts
        .iter()
        .any(|part| !part.there && part.name == COMPILER);
    let needs = missing_programs(downloads, compiler);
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

/// The name that rustup, the ESP32 compiler and espflash use for this computer. This program can have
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
            (
                "without_checksum",
                array(self.unknown.iter().map(|name| string(name))),
            ),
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
            unknown: download.unknown(name),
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
                unknown: Vec::new(),
            });
        }
        parts.extend(plan_compiler(choice, rustup, computer)?);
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

/// The compiler, and its name in rustup.
fn plan_compiler(choice: &Choice, rustup: bool, computer: &str) -> Result<Vec<Part>, Failure> {
    let part = |version: String, there, folder| Part {
        name: COMPILER,
        version,
        there,
        size: compiler_size(computer),
        address:
            "https://github.com/esp-rs/rust-build and https://github.com/espressif/crosstool-NG"
                .into(),
        folder,
        unknown: Vec::new(),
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
    let mut compiler = part(number.into(), found.is_ok(), folder.clone());
    for (name, download) in compiler_files(number, &gcc, computer) {
        compiler.unknown.extend(download.unknown(name));
    }
    let name_in_rustup = Part {
        name: LINK,
        version: name,
        there: link == State::Right,
        size: 0,
        address: String::new(),
        folder,
        unknown: Vec::new(),
    };
    Ok(vec![compiler, name_in_rustup])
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
        text += " The compiler takes 1.2 GB on the disk.";
        text += "\nIt gets a folder of its own. No toolchain that is there already changes.";
    }
    let unknown = parts.iter().filter(|p| !p.there).flat_map(|p| &p.unknown);
    let unknown: Vec<_> = unknown.map(String::as_str).collect();
    let mut each = "Each";
    if !unknown.is_empty() {
        text += &format!(
            "\nThis command knows no checksum for {}, so it trusts the address (HTTPS).",
            unknown.join(" and ")
        );
        each = "Each other";
    }
    text += &format!(
        "\n{each} file that `auris` downloads is compared with a checksum in this command. No password is needed."
    );
    if !complete {
        text += "\nSomething has to be installed by hand first:";
    }
    text
}

/// What only the system's own installer can bring, and how.
fn missing_programs(downloads: bool, compiler: bool) -> Vec<String> {
    let mut missing: Vec<_> = toolchain::check_c_linker()
        .err()
        .map(|failure| failure.message().to_owned())
        .into_iter()
        .collect();
    // The tar of Linux leaves this format to the program xz, and the script in the archives needs bash.
    let programs: &[&str] = match (cfg!(target_os = "linux"), compiler) {
        (true, true) => &["curl", "unzip", "tar", "xz", "bash"],
        (true, false) => &["curl", "unzip"],
        (false, _) => &["curl", "tar"],
    };
    for program in programs {
        if downloads && toolchain::in_path(program).is_none() {
            let hint = if cfg!(target_os = "linux") {
                ". Install it, such as with `sudo apt install curl unzip tar xz-utils bash`"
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
            finish("rustup-init", &mut rustup)
        }
        "Rust" => {
            let mut rustup = toolchain::rustup();
            rustup.args(["toolchain", "install", &part.version, "--no-self-update"]);
            finish("rustup", rustup.args(["--profile", "minimal"]))
        }
        COMPILER => install_compiler(home, choices, part, computer),
        LINK => links::make(&part.version, &part.folder),
        _ => get("ESPFLASH", Some(&part.version)),
    }
}

/// The files that make the compiler, each with what it is for people.
fn compiler_files(number: &str, gcc: &str, computer: &str) -> Vec<(&'static str, Download)> {
    let mut files = vec![(COMPILER, Download::new("XTENSA", Some(number), computer))];
    // The archive for Windows has it already.
    if !computer.contains("windows") {
        files.push((SOURCE, Download::new("XTENSA_SRC", Some(number), computer)));
    }
    files.push((GCC, Download::new("XTENSA_GCC", Some(gcc), computer)));
    files
}

/// In MB, from the sizes of the files.
fn compiler_size(computer: &str) -> u32 {
    match computer {
        "aarch64-apple-darwin" => 237,
        "aarch64-unknown-linux-gnu" => 272,
        "x86_64-unknown-linux-gnu" => 282,
        _ => 422,
    }
}

/// Puts the compiler and its GCC together beside the others. The folder gets its name only when both
/// work and have the right versions. rustup has no part in this.
fn install_compiler(
    home: &Path,
    choices: &[Choice],
    part: &Part,
    computer: &str,
) -> Result<(), Failure> {
    let folder = &part.folder;
    if folder.exists() && !links::is_ours(folder) {
        return Err(Failure::failed(format!(
            "{} is there, and Auris did not finish or make it. Look what it is, and move it away",
            folder.display()
        )));
    }
    let work = Work::in_folder(&home.join("toolchains"))?;
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    let (_, gcc) = name
        .split_once("-gcc-")
        .expect("the plan has both in the name");
    let new = work.0.join("new");
    for (kind, download) in compiler_files(&part.version, gcc, computer) {
        let archive = work.fetch(&download)?;
        if kind == GCC {
            // Without one more folder, because Windows has a limit for the length of a path.
            let place = match cfg!(windows) {
                true => new.clone(),
                false => new.join("xtensa-esp-elf").join(format!("esp-{gcc}")),
            };
            unpack(&archive, &place)?;
        } else {
            unpack_rust(&archive, &work.0, kind)?;
        }
        // They are large.
        let _ = fs::remove_file(&archive);
    }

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
        Failure::failed(format!("the downloaded compiler does not work: {message}"))
    };
    let found = Compiler::look(&choice).map_err(failed)?;
    let its_gcc = found.gcc.map_err(failed)?.version;
    if found.number != part.version || its_gcc != gcc {
        return Err(Failure::failed(format!(
            "the downloaded compiler is {}, and not {}",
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

/// Adds one archive of Rust to the folder `new` in `work`.
fn unpack_rust(archive: &Path, work: &Path, kind: &str) -> Result<(), Failure> {
    let from = &work.join("from");
    unpack(archive, from)?;
    // For Windows, this folder is the compiler. Elsewhere there is one with parts, and a script that
    // joins them.
    if cfg!(windows) {
        return rename(&from.join("esp"), &work.join("new"));
    }
    let inside = fs::read_dir(from).ok().and_then(|mut all| all.next());
    let Some(Ok(inside)) = inside else {
        return Err(Failure::failed(format!("{} is empty", archive.display())));
    };
    // It takes a space or a `=` in a path for its own, so it gets only names in the current folder.
    let mut script = Command::new("bash");
    script.current_dir(work);
    script.arg(
        Path::new("from")
            .join(inside.file_name())
            .join("install.sh"),
    );
    script.arg("--prefix=new");
    script.arg("--disable-ldconfig");
    if kind == COMPILER {
        script.arg("--without=rust-docs-json-preview,rust-docs");
    }
    finish("the script in the archive", &mut script)?;
    fs::remove_dir_all(from)
        .map_err(|e| Failure::failed(format!("cannot delete {}: {e}", from.display())))
}

/// Unpacks into this folder, and makes it if it is not there.
fn unpack(archive: &Path, folder: &Path) -> Result<(), Failure> {
    create(folder)?;
    // The tar of macOS and Windows reads a zip file too, the one of Linux does not.
    let is_zip = archive.extension().is_some_and(|end| end == "zip");
    let mut program;
    if cfg!(target_os = "linux") && is_zip {
        program = Command::new("unzip");
        program.arg("-q").arg(archive).arg("-d").arg(folder);
    } else {
        program = Command::new("tar");
        // For root, the files would belong to a number that means somebody else here.
        program.arg("--no-same-owner");
        program.arg("-xf").arg(archive).arg("-C").arg(folder);
    }
    finish("unpacking", &mut program)
}

/// Runs an installer. What it prints goes to the error output, so that JSON stays alone.
fn finish(name: &str, command: &mut Command) -> Result<(), Failure> {
    let status = command
        .stdin(Stdio::null())
        .stdout(io::stderr())
        .status()
        .map_err(|e| no_start(name, &e))?;
    if status.success() {
        return Ok(());
    }
    Err(Failure::failed(format!(
        "{name} failed. Its message is above"
    )))
}

/// A file, with its checksum if this command knows it.
struct Download {
    version: String,
    address: String,
    sha256: Option<String>,
    /// Otherwise it is a program.
    is_archive: bool,
}

impl Download {
    /// `key` is the start of the names in scripts/versions.env. Without a number, it is the one there.
    fn new(key: &str, number: Option<&str>, computer: &str) -> Self {
        // The source belongs to the compiler, and is the same for every computer.
        let is_source = key == "XTENSA_SRC";
        let tested = match is_source {
            true => version("XTENSA_VERSION"),
            false => version(&format!("{key}_VERSION")),
        };
        let number = number.unwrap_or(tested);
        let (exe, archive) = match computer.contains("windows") {
            true => (".exe", "zip"),
            false => ("", "tar.xz"),
        };
        let address = match key {
            "RUSTUP" => format!(
                "https://static.rust-lang.org/rustup/archive/{number}/{computer}/rustup-init{exe}"
            ),
            "XTENSA" => format!(
                "https://github.com/esp-rs/rust-build/releases/download/v{number}/rust-{number}-{computer}.{archive}"
            ),
            "XTENSA_SRC" => format!(
                "https://github.com/esp-rs/rust-build/releases/download/v{number}/rust-src-{number}.tar.xz"
            ),
            "XTENSA_GCC" => {
                let computer = computer
                    .replace("-unknown", "")
                    .replace("pc-windows-msvc", "w64-mingw32");
                format!(
                    "https://github.com/espressif/crosstool-NG/releases/download/esp-{number}/xtensa-esp-elf-{number}-{computer}.{archive}"
                )
            }
            _ => format!(
                "https://github.com/esp-rs/espflash/releases/download/v{number}/espflash-{computer}.zip"
            ),
        };
        let sha256 = match is_source {
            true => version("XTENSA_SRC_SHA256"),
            false => version(&format!("{key}_SHA256_{}", computer.replace('-', "_"))),
        };
        Self {
            version: number.into(),
            is_archive: key != "RUSTUP",
            address,
            sha256: (number == tested).then(|| sha256.into()),
        }
    }

    /// What to call it if it has no checksum.
    fn unknown(&self, name: &str) -> Vec<String> {
        let unknown = self.sha256.is_none();
        unknown
            .then(|| format!("{name} {}", self.version))
            .into_iter()
            .collect()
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
        // Gives up on a server that says nothing for a minute.
        curl.args(["--connect-timeout", "30"]);
        curl.args(["--speed-limit", "1000", "--speed-time", "60"]);
        // After a break in the middle, it goes on where that was. The checksum shows if that went wrong.
        curl.args(["--continue-at", "-"]).stdin(Stdio::null());
        let mut pauses = [1, 2, 4, 8, 16].into_iter();
        loop {
            let status = curl.status().map_err(|e| no_start("curl", &e))?;
            if status.success() {
                break;
            }
            let code = status.code();
            // The server cannot send a part only, so from the start.
            if code == Some(33) {
                let _ = fs::remove_file(&file);
            }
            // Only what a part of the file came before: no network, a lost connection, and too slow.
            let is_break = code == Some(33)
                || file.is_file()
                    && matches!(code, Some(6 | 7 | 16 | 18 | 28 | 35 | 52 | 55 | 56 | 92));
            let Some(pause) = pauses.next().filter(|_| is_break) else {
                return Err(Failure::failed(format!(
                    "cannot download {}. The message of curl is above",
                    download.address
                )));
            };
            thread::sleep(Duration::from_secs(pause));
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
        if !download.is_archive {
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
    if download.is_archive {
        unpack(&file, &new)?;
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

    #[test]
    fn every_computer_has_every_file() {
        assert_eq!(computer("macos", "aarch64").ok(), Some(COMPUTERS[0]));
        assert!(computer("macos", "x86_64").is_err());
        assert!(computer("windows", "aarch64").is_err());
        for computer in COMPUTERS {
            let keys = ["RUSTUP", "XTENSA", "XTENSA_GCC", "ESPFLASH"];
            for key in keys {
                let file = Download::new(key, None, computer);
                let sha256 = file.sha256.unwrap();
                assert_eq!(sha256.len(), 64, "{key} {computer}");
                let hex = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
                assert!(sha256.chars().all(hex));
                assert!(file.address.contains(&file.version));
                // Espressif has its own names for the computers.
                assert!(key == "XTENSA_GCC" || file.address.contains(computer));
            }
        }
        // As the files in the two releases are called.
        let names = |computer| {
            let files = compiler_files("1.100.0.0", "16.1.0_20260609", computer);
            let names = files.iter().map(|(_, file)| {
                assert!(file.sha256.is_some() && file.is_archive);
                file.address.rsplit('/').next().unwrap().to_owned()
            });
            names.collect::<Vec<_>>()
        };
        for (computer, gcc) in [
            (COMPUTERS[0], "aarch64-apple-darwin"),
            (COMPUTERS[1], "x86_64-linux-gnu"),
            (COMPUTERS[2], "aarch64-linux-gnu"),
        ] {
            let expected = [
                format!("rust-1.100.0.0-{computer}.tar.xz"),
                "rust-src-1.100.0.0.tar.xz".into(),
                format!("xtensa-esp-elf-16.1.0_20260609-{gcc}.tar.xz"),
            ];
            assert_eq!(names(computer), expected);
        }
        let expected = [
            "rust-1.100.0.0-x86_64-pc-windows-msvc.zip",
            "xtensa-esp-elf-16.1.0_20260609-x86_64-w64-mingw32.zip",
        ];
        assert_eq!(names(COMPUTERS[3]), expected);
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
        iter,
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
            is_archive: name.contains('.'),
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
        let file = download(serve(Some(other.clone())), "qemu.tar.xz", &other);
        let failure = unpack_emulator(&folder, &file).unwrap_err();
        assert!(
            failure.message().contains("does not start"),
            "{}",
            failure.message()
        );
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);

        let right = archive(&format!("QEMU emulator version 9 (esp_develop_{number})"));
        let file = download(serve(Some(right.clone())), "qemu.tar.xz", &right);
        unpack_emulator(&folder, &file).unwrap();
        assert!(emulator::is_right(&emulator::program_in(&folder)));
        assert!(unpack_emulator(&folder, &file).is_err());
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_tool_appears_only_when_it_is_right() {
        let home = home("tool");
        let file = download(serve(Some(PROGRAM.into())), "tool-x", PROGRAM);
        install_tool(&home, "tool", &file).unwrap();
        assert_eq!(run(&home, "tool"), "works");
        assert_eq!(tools(&home), ["tool-1.2.3"]);

        // Another file than expected, and none at all. What is there stays.
        let other = serve(Some(b"#!/bin/sh\necho bad\n".into()));
        let failure = install_tool(&home, "tool", &download(other, "tool-x", PROGRAM));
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
        assert_eq!(tools(&home), ["tool-1.2.3"]);
        assert_eq!(run(&home, "tool"), "works");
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

    #[test]
    fn a_download_goes_on_after_a_break() {
        let home = home("break");
        let whole: Vec<u8> = (0..100_000).map(|i| (i % 251) as u8).collect();
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", server.local_addr().unwrap());
        let file = download(address, "file.tar.xz", &whole);
        let sent = whole.clone();
        let server = thread::spawn(move || {
            let (total, half) = (sent.len(), sent.len() / 2);
            // The first answer stops in the middle of what it has promised.
            let first = format!("HTTP/1.1 200 OK\r\nContent-Length: {total}\r\n\r\n");
            let rest = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {half}-{}/{total}\r\nConnection: close\r\n\r\n",
                total - half,
                total - 1
            );
            for (head, body) in [(first, &sent[..half]), (rest, &sent[half..])] {
                let (mut stream, _) = server.accept().unwrap();
                let mut asked = [0; 4096];
                let length = stream.read(&mut asked).unwrap();
                let asked = String::from_utf8_lossy(&asked[..length]).to_lowercase();
                let is_rest = asked.contains(&format!("range: bytes={half}-"));
                assert_eq!(is_rest, head.contains("206"), "{asked}");
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(body).unwrap();
            }
        });
        let work = Work::new(&home).unwrap();
        let fetched = work.fetch(&file).unwrap();
        assert!(fs::read(fetched).unwrap() == whole);
        server.join().unwrap();

        // This one always sends the whole file, and breaks off the first time.
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", server.local_addr().unwrap());
        let file = download(address, "other.tar.xz", &whole);
        let sent = whole.clone();
        // How often it is asked depends on the version of curl, so it goes on until the tests end.
        thread::spawn(move || {
            for length in [sent.len() / 2, 0]
                .into_iter()
                .chain(iter::repeat(sent.len()))
            {
                let (mut stream, _) = server.accept().unwrap();
                let _ = stream.read(&mut [0; 4096]);
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", sent.len());
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&sent[..length]);
            }
        });
        let fetched = work.fetch(&file).unwrap();
        assert!(fs::read(fetched).unwrap() == whole);
        drop(work);
        fs::remove_dir_all(&home).unwrap();
    }

    /// Downloads up to 440 MB. Run it after a change of scripts/versions.env:
    /// `cargo test -p auris-cli --target-dir target/host -- --ignored`
    #[test]
    #[ignore = "uses the network"]
    fn the_real_files_are_right() {
        let home = home("real");
        let computer = computer(env::consts::OS, env::consts::ARCH).unwrap();
        let file = Download::new("ESPFLASH", None, computer);
        install_tool(&home, "espflash", &file).unwrap();
        let program = toolchain::tool_folder(&home, "espflash", &file.version);
        let mut program = Command::new(program.join(toolchain::exe("espflash")));
        let output = program.arg("--version").output().unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        assert_eq!(text.trim(), format!("espflash {}", file.version));
        // Only the downloads. None of these is installed.
        let work = Work::new(&home).unwrap();
        work.fetch(&Download::new("RUSTUP", None, computer))
            .unwrap();
        let (rust, gcc) = (version("XTENSA_VERSION"), version("XTENSA_GCC_VERSION"));
        for (_, file) in compiler_files(rust, gcc, computer) {
            work.fetch(&file).unwrap();
        }
        drop(work);
        fs::remove_dir_all(&home).unwrap();
    }
}
