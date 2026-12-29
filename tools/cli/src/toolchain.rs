//! The programs that Auris needs on this computer: Espressif's Rust compiler and linker, the
//! ordinary Rust, and espflash. `build` and `flash` stop at the first problem, `doctor` lists
//! all of them.

use std::{
    collections::HashSet,
    env,
    ffi::OsString,
    fs,
    io::{self, BufRead, BufReader, IsTerminal, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::OnceLock,
    thread,
};

use serde_json::Value;

use crate::{
    compiler,
    output::{Failure, array, object, print_error, string},
};

/// scripts/setup.sh uses the same versions.
const VERSIONS: &str = include_str!("../../../scripts/versions.env");
pub const TRIPLE: &str = "xtensa-esp32-none-elf";
const LINKER: &str = "xtensa-esp32-elf-gcc";
/// Names in the linker script, and for people.
pub const REGIONS: [(&str, &str); 4] = [
    ("main_data", "main data RAM"),
    ("upper", "upper data RAM"),
    ("iram", "instruction RAM"),
    ("rtc_slow", "RTC memory"),
];
/// What programs mark with `#[auris::kept]`, for people. It is a part of the RTC memory.
pub const KEPT: &str = "data kept in sleep";
/// The linker script has it too.
pub const KEPT_LIMIT: usize = 4096;
const METADATA: [&str; 4] = [
    "metadata",
    "--format-version=1",
    "--filter-platform",
    TRIPLE,
];
const ESP_COMPILER: &str = "the Rust compiler for the ESP32";
const INSTALL: &str = "Run `auris setup`, which installs it";

/// A version or checksum in scripts/versions.env. A test asks for all of them.
pub fn version(key: &str) -> &'static str {
    VERSIONS
        .lines()
        .filter_map(|line| line.split_once('='))
        .find(|(known, _)| *known == key)
        .map(|(_, value)| value)
        .unwrap_or_else(|| panic!("scripts/versions.env has no {key}"))
}

pub fn home() -> Result<PathBuf, Failure> {
    env::home_dir()
        .filter(|home| !home.as_os_str().is_empty())
        .ok_or_else(|| Failure::failed("cannot find your home folder. Set HOME"))
}

/// Where Auris keeps its own tools.
pub fn auris_home() -> Result<PathBuf, Failure> {
    folder_from("AURIS_HOME", ".auris")
}

/// Where rustup is, even if PATH does not have it yet.
pub fn cargo_home() -> Result<PathBuf, Failure> {
    folder_from("CARGO_HOME", ".cargo")
}

fn folder_from(variable: &str, default: &str) -> Result<PathBuf, Failure> {
    let folder = match env::var_os(variable).filter(|folder| !folder.is_empty()) {
        Some(folder) => PathBuf::from(folder),
        None => home()?.join(default),
    };
    std::path::absolute(&folder)
        .map_err(|e| Failure::failed(format!("cannot use {}: {e}", folder.display())))
}

pub fn tool_folder(auris_home: &Path, name: &str, version: &str) -> PathBuf {
    auris_home.join("tools").join(format!("{name}-{version}"))
}

/// The file name of a program on this computer.
pub fn exe(name: &str) -> String {
    format!("{name}{}", env::consts::EXE_SUFFIX)
}

pub fn in_path(name: &str) -> Option<PathBuf> {
    let folders = env::var_os("PATH")?;
    let files = env::split_paths(&folders).map(|folder| folder.join(exe(name)));
    let file = files.into_iter().find(|file| file.is_file())?;
    // Some programs run in another folder.
    std::path::absolute(file).ok()
}

pub struct Toolchain {
    /// With the linker first.
    path: OsString,
    /// Holds the linker.
    folder: PathBuf,
}

/// What Cargo made.
pub struct Built {
    /// The IDs of all packages that Cargo compiled for the chip.
    pub for_chip: HashSet<String>,
    /// The IDs of those whose build script links C code or a finished library.
    pub with_c: HashSet<String>,
    pub program: PathBuf,
}

impl Toolchain {
    pub fn find() -> Result<Self, Failure> {
        check_compiler()?;
        let folder = find_linker()?;
        let search = env::var_os("PATH").unwrap_or_default();
        let folders = [folder.clone()]
            .into_iter()
            .chain(env::split_paths(&search));
        let path = env::join_paths(folders)
            .map_err(|e| Failure::failed(format!("cannot add the linker to PATH: {e}")))?;
        check_espflash()?;
        Ok(Self { path, folder })
    }

    fn cargo(&self, folder: &Path) -> Command {
        let mut command = run("esp", "cargo");
        // Errors and progress go straight to the screen.
        command.env("PATH", &self.path);
        command.current_dir(folder).stderr(Stdio::inherit());
        command
    }

    /// What Cargo knows about the package in this folder and everything it depends on.
    /// `features` are arguments for Cargo.
    pub fn metadata(
        &self,
        folder: &Path,
        locked: bool,
        features: &[String],
    ) -> Result<Value, Failure> {
        let mut command = self.cargo(folder);
        command.args(METADATA).args(features);
        command.args(locked.then_some("--locked"));
        let output = command.output().map_err(|e| no_start("rustup", &e))?;
        if !output.status.success() {
            let hint = if locked {
                ". If Cargo.lock is out of date, run `auris build` once without --locked and commit the file"
            } else {
                ""
            };
            return Err(Failure::failed(format!(
                "Cargo cannot read the project in {}. Its message is above{hint}",
                folder.display()
            )));
        }
        parse_metadata(&output.stdout)
    }

    /// The program that links also compiles C, but only with `cc1` beside it. `packages` contain C.
    pub fn check_c_compiler(&self, packages: &[&str]) -> Result<(), Failure> {
        if packages.is_empty() {
            return Ok(());
        }
        const PART: &str = "cc1";
        let output = Command::new(self.folder.join(exe(LINKER)))
            .arg(format!("-print-prog-name={PART}"))
            .output()
            .map_err(|e| no_start(LINKER, &e))?;
        // Only the name if it is not there.
        let found = String::from_utf8_lossy(&output.stdout);
        let found = Path::new(found.trim());
        if output.status.success() && found.is_absolute() && found.is_file() {
            return Ok(());
        }
        Err(Failure::failed(format!(
            "the program uses C code, in {}, but the C compiler is missing: {LINKER} has no {PART}. {INSTALL}",
            packages.join(", ")
        )))
    }

    fn cargo_build(
        &self,
        folder: &Path,
        program: &str,
        change: impl FnOnce(&mut Command),
    ) -> Result<Command, Failure> {
        let mut command = self.cargo(folder);
        command.args(["build", "--release", "--target", TRIPLE, "--bin", program]);
        change(&mut command);
        compiler::wrap(&mut command)
            .map_err(|e| Failure::failed(format!("cannot find the auris command: {e}")))?;
        Ok(command)
    }

    /// What `build` would compile and run with the same arguments, which Cargo calls units. It only
    /// lists them, with all settings and compiler flags of the real build.
    pub fn units(
        &self,
        folder: &Path,
        program: &str,
        change: impl FnOnce(&mut Command),
    ) -> Result<Value, Failure> {
        let mut command = self.cargo_build(folder, program, change)?;
        command.args(["--unit-graph", "-Zunstable-options"]);
        let output = command.output().map_err(|e| no_start("rustup", &e))?;
        if !output.status.success() {
            return Err(Failure::failed(
                "Cargo cannot say what this build would compile. Its message is above",
            ));
        }
        let units: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
        if units["version"] != 1 || !units["units"].is_array() {
            return Err(Failure::failed(format!(
                "cannot understand which packages this Cargo would compile. {INSTALL}"
            )));
        }
        Ok(units)
    }

    /// Runs `cargo build` for one program, with these arguments as well.
    pub fn build(
        &self,
        folder: &Path,
        program: &str,
        change: impl FnOnce(&mut Command),
    ) -> Result<Built, Failure> {
        let mut command = self.cargo_build(folder, program, change)?;
        // The messages come here first, to find out whether the program is too big.
        command.arg(if io::stderr().is_terminal() {
            "--message-format=json-diagnostic-rendered-ansi"
        } else {
            "--message-format=json"
        });
        command.stdout(Stdio::piped());
        let mut child = command.spawn().map_err(|e| no_start("rustup", &e))?;
        let mut messages = Vec::new();
        let mut shown = String::new();
        for line in BufReader::new(child.stdout.take().expect("is piped")).lines() {
            let line = line.map_err(|e| Failure::failed(format!("cannot read from Cargo: {e}")))?;
            // Anything else is what a build script or macro has printed.
            let Ok(message) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if let Some(text) = message["message"]["rendered"].as_str() {
                print_error(text.trim_end());
                shown += text;
            }
            messages.push(message);
        }
        let status = child.wait().map_err(|e| no_start("rustup", &e))?;
        if !status.success() {
            return Err(too_big(program, &shown).unwrap_or_else(|| {
                Failure::failed(format!(
                    "{program} does not compile. The message of Cargo is above"
                ))
            }));
        }
        read_messages(&messages)
            .ok_or_else(|| Failure::failed(format!("Cargo made no program {program}")))
    }

    /// Runs one of the tools beside the linker, such as `nm`, on a program, and hands over each
    /// line that it prints.
    pub fn inspect(
        &self,
        tool: &str,
        args: &[&str],
        program: &Path,
        input: &str,
        mut each: impl FnMut(&str),
    ) -> Result<(), Failure> {
        let mut command = Command::new(self.folder.join(exe(&format!("xtensa-esp32-elf-{tool}"))));
        // This one takes addresses as arguments, so the program needs an option.
        command
            .args(args)
            .args((tool == "addr2line").then_some("-e"));
        command.arg(program).env("LC_ALL", "C");
        command.stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut child = command.spawn().map_err(|e| no_start(tool, &e))?;
        let mut stdin = child.stdin.take().expect("is piped");
        let stdout = child.stdout.take().expect("is piped");
        let read = thread::scope(|scope| {
            // Beside the reading, because neither side can hold everything. A tool that stops
            // early says so with its exit code.
            scope.spawn(move || drop(stdin.write_all(input.as_bytes())));
            let mut lines = BufReader::new(stdout).split(b'\n');
            lines.try_for_each(|line| {
                each(&String::from_utf8_lossy(&line?));
                Ok::<_, io::Error>(())
            })
        });
        let status = child.wait();
        match (read, status) {
            (Ok(()), Ok(status)) if status.success() => Ok(()),
            (read, _) => Err(Failure::failed(format!(
                "{tool} cannot read {}{}",
                program.display(),
                read.err().map(|e| format!(": {e}")).unwrap_or_default()
            ))),
        }
    }

    /// Turns a compiled program into the format that the chip loads.
    pub fn save_image(
        &self,
        program: &Path,
        flash_size: &str,
        out: &Path,
    ) -> Result<Vec<u8>, Failure> {
        let mut command = Command::new(check_espflash()?);
        // It also reads settings from the folder it runs in. There are none in this one.
        command.current_dir(out.parent().unwrap_or(Path::new(".")));
        command.args(["save-image", "--skip-update-check", "--chip", "esp32"]);
        command.args(["--flash-mode", "dio", "--flash-freq", "40mhz"]);
        command.args(["--flash-size", &flash_size.to_lowercase()]);
        // The descriptor is for Espressif's bootloader.
        command.arg("--ignore-app-descriptor");
        let output = command
            .args([program, out])
            .output()
            .map_err(|e| no_start("espflash", &e))?;
        if !output.status.success() {
            return Err(Failure::failed(format!(
                "espflash cannot make an image of {}: {}",
                program.display(),
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        fs::read(out).map_err(|e| Failure::failed(format!("cannot read {}: {e}", out.display())))
    }
}

pub fn parse_metadata(output: &[u8]) -> Result<Value, Failure> {
    serde_json::from_slice(output)
        .map_err(|e| Failure::failed(format!("cannot understand `cargo metadata`: {e}")))
}

/// Makes Cargo use this Cargo.lock, whatever its settings say.
pub fn use_lockfile(file: &Path) -> [String; 2] {
    let file = string(&file.to_string_lossy());
    ["--config".into(), format!("resolver.lockfile-path={file}")]
}

/// The same as `Toolchain::metadata`, for `doctor`: it needs no linker, asks nothing, and
/// leaves Cargo.lock as it is. Cargo works on the copy in `lock_folder` instead. An `Err`
/// inside holds what Cargo said.
pub fn quiet_metadata(folder: &Path, lock_folder: &Path) -> Result<Result<Value, String>, Failure> {
    let lock = lock_folder.join("Cargo.lock");
    match fs::copy(folder.join("Cargo.lock"), &lock) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            return Err(Failure::failed(format!("cannot copy Cargo.lock: {e}")));
        }
        _ => {}
    }
    let mut command = run("esp", "cargo");
    command.current_dir(folder).stdin(Stdio::null());
    command.args(METADATA).args(use_lockfile(&lock));
    // Cargo can use git and ssh for the source of Auris. They ask for passwords through
    // these programs, and this one gives no answer.
    command.env("GIT_TERMINAL_PROMPT", "0");
    command.env("SSH_ASKPASS_REQUIRE", "force");
    for asks in ["GIT_ASKPASS", "SSH_ASKPASS"] {
        command.env(asks, "false");
    }
    let output = command.output().map_err(|e| no_start("rustup", &e))?;
    if output.status.success() {
        return parse_metadata(&output.stdout).map(Ok);
    }
    Ok(Err(String::from_utf8_lossy(&output.stderr).into_owned()))
}

pub fn check_rustup() -> Result<(), Failure> {
    let output = rustup().arg("--version").output();
    let output = output.map_err(|e| no_start("rustup", &e))?;
    if output.status.success() {
        return Ok(());
    }
    Err(Failure::failed(format!(
        "rustup does not run: {}. {INSTALL}",
        first_line(&output.stderr)
    )))
}

/// The Rust for this computer, which builds the `auris` command.
pub fn check_host_rust() -> Result<(), Failure> {
    let needed = version("RUST_VERSION");
    let version = ask_rustc(needed, "Rust for this computer", "--version")?;
    if version.starts_with(&format!("rustc {needed} ")) {
        return Ok(());
    }
    Err(Failure::failed(format!(
        "Auris needs Rust {needed} for this computer, but rustup gives: {version}. {INSTALL}"
    )))
}

pub fn check_compiler() -> Result<(), Failure> {
    let needed = version("XTENSA_VERSION");
    let version = ask_rustc("esp", ESP_COMPILER, "--version")?;
    if version.contains(&format!("({needed})")) {
        return Ok(());
    }
    Err(Failure::failed(format!(
        "Auris needs version {needed} of {ESP_COMPILER}, but the `esp` toolchain is: {version}. {INSTALL}"
    )))
}

/// Returns the folder of the linker.
pub fn find_linker() -> Result<PathBuf, Failure> {
    linker_folder(Path::new(&ask_rustc(
        "esp",
        ESP_COMPILER,
        "--print=sysroot",
    )?))
}

/// Whether there is a toolchain of this name, of any version.
pub fn has_esp() -> bool {
    let output = rustup().args(["toolchain", "list"]).output();
    output.is_ok_and(|output| {
        let list = String::from_utf8_lossy(&output.stdout).into_owned();
        list.lines()
            .any(|line| line.split(' ').next() == Some("esp"))
    })
}

/// Returns espflash: the one in PATH, or else the one that `auris setup` installed. What it
/// writes and says can change between versions, so take only the tested one.
pub fn check_espflash() -> Result<&'static Path, Failure> {
    static FOUND: OnceLock<PathBuf> = OnceLock::new();
    if let Some(found) = FOUND.get() {
        return Ok(found);
    }
    let needed = version("ESPFLASH_VERSION");
    let own = tool_folder(&auris_home()?, "espflash", needed).join(exe("espflash"));
    let in_path = in_path("espflash");
    let mut problem = None;
    for program in in_path.into_iter().chain(own.is_file().then_some(own)) {
        // One that is wrong or cannot start must not hide the next one.
        let found = match Command::new(&program).arg("--version").output() {
            Ok(output) => {
                let version = String::from_utf8_lossy(&output.stdout).trim().to_owned();
                if version == format!("espflash {needed}") {
                    return Ok(FOUND.get_or_init(|| program));
                }
                Failure::failed(format!(
                    "Auris needs espflash {needed}, but the one in PATH says: {version}. {INSTALL}"
                ))
            }
            Err(e) => no_start("espflash", &e),
        };
        problem.get_or_insert(found);
    }
    Err(problem.unwrap_or_else(|| no_start("espflash", &io::ErrorKind::NotFound.into())))
}

/// Cargo links build scripts and macros for this computer with it. Only the system's own
/// installer brings it.
pub fn check_c_linker() -> Result<(), Failure> {
    let (found, message) = if cfg!(target_os = "macos") {
        // `cc` itself would open a window that asks to install it.
        let found = succeeds(Command::new("/usr/bin/xcode-select").arg("-p"));
        (
            found,
            "Apple's command line tools are missing. Run `xcode-select --install`",
        )
    } else if cfg!(windows) {
        (
            has_visual_studio(),
            "the C++ build tools of Visual Studio are missing. Run `winget install Microsoft.VisualStudio.2022.BuildTools --override \"--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended\"`",
        )
    } else {
        let found = succeeds(Command::new("cc").arg("--version"));
        (
            found,
            "a C compiler is missing. Install one, such as with `sudo apt install gcc`",
        )
    };
    found.then_some(()).ok_or_else(|| Failure::failed(message))
}

fn succeeds(command: &mut Command) -> bool {
    command.output().is_ok_and(|output| output.status.success())
}

/// Asks the program that every installer of Visual Studio leaves in this place.
fn has_visual_studio() -> bool {
    let programs = env::var_os("ProgramFiles(x86)").unwrap_or_default();
    let ask = Path::new(&programs).join("Microsoft Visual Studio/Installer/vswhere.exe");
    let mut command = Command::new(ask);
    command.args(["-latest", "-products", "*", "-property", "installationPath"]);
    command.args([
        "-requires",
        "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
    ]);
    let output = command.output();
    output.is_ok_and(|output| !output.stdout.trim_ascii().is_empty())
}

/// Every call of rustup goes through here, because even `rustup --version` installs the
/// toolchain that a rust-toolchain.toml names.
pub fn rustup() -> Command {
    let in_cargo = || {
        let file = cargo_home().ok()?.join("bin").join(exe("rustup"));
        file.is_file().then_some(file)
    };
    let program = in_path("rustup").or_else(in_cargo);
    let mut command = Command::new(program.unwrap_or_else(|| "rustup".into()));
    command.env("RUSTUP_AUTO_INSTALL", "0");
    command
}

/// A program of this toolchain. `rustup run` chooses it even if RUSTUP_TOOLCHAIN or a
/// rust-toolchain.toml says something else.
fn run(toolchain: &str, program: &str) -> Command {
    let mut command = rustup();
    command.args(["run", toolchain, program]);
    command
}

/// The Cargo that builds projects, for a package that needs no linker for the chip.
pub fn cargo() -> Command {
    run("esp", "cargo")
}

/// A Cargo that only looks at packages, in the folder of a project that can be from somebody else.
/// Cargo asks a compiler about this computer even for that, and the settings of the project can
/// name any program for it, or a library that it loads. What is set here wins over them.
pub fn cargo_to_look() -> Result<Command, Failure> {
    static COMPILER: OnceLock<PathBuf> = OnceLock::new();
    let compiler = match COMPILER.get() {
        Some(compiler) => compiler,
        None => {
            let folder = ask_rustc("esp", ESP_COMPILER, "--print=sysroot")?;
            // In full, because the settings can change PATH too.
            COMPILER.get_or_init(|| Path::new(&folder).join("bin").join(exe("rustc")))
        }
    };
    let mut command = cargo();
    command.env("RUSTC", compiler);
    for name in [
        "RUSTC_WRAPPER",
        "RUSTC_WORKSPACE_WRAPPER",
        "CARGO_ENCODED_RUSTFLAGS",
    ] {
        command.env(name, "");
    }
    Ok(command)
}

fn ask_rustc(toolchain: &str, name: &str, question: &str) -> Result<String, Failure> {
    let output = run(toolchain, "rustc")
        .arg(question)
        .output()
        .map_err(|e| no_start("rustup", &e))?;
    if !output.status.success() {
        return Err(Failure::failed(format!(
            "{name} does not run: {}. {INSTALL}",
            first_line(&output.stderr)
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Without the advice of rustup in the next lines, which installs another version.
fn first_line(output: &[u8]) -> String {
    let text = String::from_utf8_lossy(output);
    text.trim().lines().next().unwrap_or_default().to_owned()
}

/// The installer puts the linker inside the toolchain, in a folder named after its version. On
/// Windows it leaves that folder out.
fn linker_folder(sysroot: &Path) -> Result<PathBuf, Failure> {
    let versions = sysroot.join("xtensa-esp-elf");
    let mut folders: Vec<_> = fs::read_dir(&versions)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path().join("xtensa-esp-elf").join("bin"))
        .chain([versions.join("bin")])
        .filter(|folder| folder.join(exe(LINKER)).is_file())
        .collect();
    // The newest, if an update left an old one behind.
    folders.sort();
    folders.pop().ok_or_else(|| {
        Failure::failed(format!(
            "the linker {LINKER} is not in {}. {INSTALL}",
            versions.display()
        ))
    })
}

pub fn no_start(program: &str, error: &io::Error) -> Failure {
    Failure::failed(match error.kind() {
        io::ErrorKind::NotFound => {
            format!("{program} is not installed, or its folder is not in PATH. {INSTALL}")
        }
        _ => format!("cannot run {program}: {error}"),
    })
}

/// If the linker found no room for a program, says where. It stops then, so there is no program to
/// measure.
fn too_big(program: &str, messages: &str) -> Option<Failure> {
    let mut over = Vec::new();
    // region `iram' overflowed by 4 bytes
    for rest in messages.split("region `").skip(1) {
        let Some((name, rest)) = rest.split_once("' overflowed by ") else {
            continue;
        };
        let known = REGIONS.iter().find(|(known, _)| *known == name);
        let bytes = rest.split(' ').next().and_then(|n| n.parse::<usize>().ok());
        over.push((known.map_or(name, |(_, name)| name), bytes));
    }
    // From the linker script.
    if messages.contains("of the main data RAM is left for the stack") {
        over.push(("main data RAM", None));
    }
    if messages.contains("for data that is kept in sleep") {
        over.push((KEPT, None));
    }
    if over.is_empty() {
        return None;
    }
    let list: Vec<_> = over
        .iter()
        .map(|(name, bytes)| match bytes {
            Some(bytes) => format!("{name} is {bytes} bytes over its limit"),
            None if *name == KEPT => {
                format!(
                    "{name} takes more than {KEPT_LIMIT} bytes, and each value takes two copies"
                )
            }
            None => format!("{name} has less than 8 KiB left for the main stack"),
        })
        .collect();
    let json = over.iter().map(|(name, bytes)| {
        object(&[
            ("name", string(name)),
            ("bytes_over", bytes.map_or("null".into(), |n| n.to_string())),
        ])
    });
    Some(
        Failure::budget(format!(
            "{program} does not fit: {}. Make stacks, buffers or code in RAM smaller",
            list.join(", ")
        ))
        .with_field("over_budget", array(json)),
    )
}

fn read_messages(messages: &[Value]) -> Option<Built> {
    let mut for_chip = HashSet::new();
    let mut with_c = HashSet::new();
    let mut program = None;
    for message in messages {
        let files = message["filenames"].as_array().into_iter().flatten();
        // Build scripts and macros run on this computer, so they are in another folder.
        let for_target = |file: &str| Path::new(file).iter().any(|part| part == TRIPLE);
        let on_chip = files.filter_map(Value::as_str).any(for_target);
        if message["reason"] == "build-script-executed"
            && message["out_dir"].as_str().is_some_and(for_target)
            && message["linked_libs"]
                .as_array()
                .is_some_and(|l| !l.is_empty())
        {
            with_c.extend(message["package_id"].as_str().map(str::to_owned));
        }
        if message["reason"] == "compiler-artifact" && on_chip {
            for_chip.extend(message["package_id"].as_str().map(str::to_owned));
            if let Some(file) = message["executable"].as_str() {
                program = Some(PathBuf::from(file));
            }
        }
    }
    Some(Built {
        for_chip,
        with_c,
        program: program?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_linker_is_found_as_on_every_system() {
        let sysroot = env::temp_dir().join(format!("auris-test-linker-{}", std::process::id()));
        let versions = sysroot.join("xtensa-esp-elf");
        let mut found = Vec::new();
        for folder in [
            "bin",
            "esp-1/xtensa-esp-elf/bin",
            "esp-2/xtensa-esp-elf/bin",
        ] {
            let folder = versions.join(folder);
            fs::create_dir_all(&folder).unwrap();
            found.push(linker_folder(&sysroot).ok());
            fs::write(folder.join(exe(LINKER)), "").unwrap();
            found.push(linker_folder(&sysroot).ok());
        }
        fs::remove_dir_all(&sysroot).unwrap();
        let windows = Some(versions.join("bin"));
        let first = Some(versions.join("esp-1").join("xtensa-esp-elf").join("bin"));
        let second = Some(versions.join("esp-2").join("xtensa-esp-elf").join("bin"));
        assert_eq!(
            found,
            [None, windows.clone(), windows, first.clone(), first, second]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_linker_without_a_c_compiler_is_enough_only_without_c() {
        use std::os::unix::fs::PermissionsExt;
        let folder = env::temp_dir().join(format!("auris-test-cc1-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let linker = folder.join(LINKER);
        fs::write(&linker, "#!/bin/sh\ncat \"$0.answer\"\n").unwrap();
        fs::set_permissions(&linker, fs::Permissions::from_mode(0o755)).unwrap();
        let toolchain = Toolchain {
            path: OsString::new(),
            folder: folder.clone(),
        };
        let part = folder.join("cc1");
        let mut found = Vec::new();
        // gcc says only the name of a part that it does not find.
        for answer in ["cc1", part.to_str().unwrap()] {
            fs::write(folder.join(format!("{LINKER}.answer")), answer).unwrap();
            found.push(toolchain.check_c_compiler(&["sensor"]).is_ok());
            assert!(toolchain.check_c_compiler(&[]).is_ok());
        }
        let error = toolchain.check_c_compiler(&["sensor", "motor"]);
        let error = format!("{:?}", error.unwrap_err());
        fs::write(&part, "").unwrap();
        found.push(toolchain.check_c_compiler(&["sensor"]).is_ok());
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(found, [false, false, true]);
        assert!(
            error.contains("the program uses C code, in sensor, motor, but the C compiler is missing: xtensa-esp32-elf-gcc has no cc1. Run `auris setup`"),
            "{error}"
        );
    }

    #[test]
    fn only_what_was_compiled_for_the_chip_counts() {
        let line = |id: &str, file: &str, executable: &str| {
            format!(
                r#"{{"reason":"compiler-artifact","package_id":"{id}","filenames":["{file}"],"executable":{executable}}}"#
            )
        };
        let script = |id: &str, folder: &str, libraries: &str| {
            format!(
                r#"{{"reason":"build-script-executed","package_id":"{id}","out_dir":"{folder}","linked_libs":[{libraries}]}}"#
            )
        };
        let device = "/t/xtensa-esp32-none-elf/release/device";
        let messages = [
            line("macros", "/t/release/libmacros.dylib", "null"),
            line(
                "hal",
                "/t/xtensa-esp32-none-elf/release/libhal.rlib",
                "null",
            ),
            line("device", device, &format!("{device:?}")),
            script(
                "driver",
                "/t/xtensa-esp32-none-elf/release/build/driver/out",
                r#""static=c""#,
            ),
            script(
                "other",
                "/t/xtensa-esp32-none-elf/release/build/other/out",
                "",
            ),
            script("macros", "/t/release/build/macros/out", r#""static=c""#),
            r#"{"reason":"build-finished","success":true}"#.into(),
        ]
        .map(|line: String| serde_json::from_str(&line).unwrap());
        let built = read_messages(&messages).unwrap();
        assert_eq!(built.program, Path::new(device));
        let expected = ["hal", "device"].map(str::to_owned);
        assert_eq!(built.for_chip, HashSet::from(expected));
        assert_eq!(built.with_c, HashSet::from(["driver".to_owned()]));
        assert!(read_messages(&messages[1..2]).is_none());
    }

    #[test]
    fn a_region_without_room_is_over_budget() {
        let text =
            "ld: address 0x3ffe0004 of device section `.bss' is not within region `main_data'
ld: region `iram' overflowed by 4 bytes
ld: region `code' overflowed by 12 bytes
ld: less than 8 KiB of the main data RAM is left for the stack";
        let error = format!("{:?}", too_big("device", text).unwrap());
        assert!(error.contains("code: 4"), "{error}");
        assert!(
            error.contains("device does not fit: instruction RAM is 4 bytes over its limit, code is 12 bytes over its limit, main data RAM has less than 8 KiB left for the main stack."),
            "{error}"
        );
        let text = "ld: more than 4096 bytes for data that is kept in sleep";
        let error = format!("{:?}", too_big("device", text).unwrap());
        assert!(
            error.contains("device does not fit: data kept in sleep takes more than 4096 bytes"),
            "{error}"
        );
        assert!(too_big("device", "error: mismatched types").is_none());
    }
}
