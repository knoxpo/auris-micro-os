//! The programs that Auris needs on this computer: Espressif's Rust compiler and linker, the
//! ordinary Rust, and espflash. `build` and `flash` stop at the first problem, `doctor` lists
//! all of them.

use std::{
    collections::HashSet,
    env,
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde_json::Value;

use crate::output::{Failure, string};

/// The same as in scripts/env.sh, for scripts/setup.sh to install. A test compares them.
pub const XTENSA_VERSION: &str = "1.100.0.0";
pub const RUST_VERSION: &str = "1.100.1";
pub const ESPFLASH_VERSION: &str = "4.7.0";
pub const TRIPLE: &str = "xtensa-esp32-none-elf";
const LINKER: &str = "xtensa-esp32-elf-gcc";
const METADATA: [&str; 4] = [
    "metadata",
    "--format-version=1",
    "--filter-platform",
    TRIPLE,
];
const ESP_COMPILER: &str = "the Rust compiler for the ESP32";
const INSTALL: &str = "Run scripts/setup.sh in the Auris repository, which installs it";

pub struct Toolchain {
    /// With the linker first.
    path: OsString,
}

/// What Cargo made.
pub struct Built {
    /// The IDs of all packages that Cargo compiled for the chip.
    pub for_chip: HashSet<String>,
    pub program: PathBuf,
}

impl Toolchain {
    pub fn find() -> Result<Self, Failure> {
        check_compiler()?;
        let folder = find_linker()?;
        let search = env::var_os("PATH").unwrap_or_default();
        let folders = [folder].into_iter().chain(env::split_paths(&search));
        let path = env::join_paths(folders)
            .map_err(|e| Failure::failed(format!("cannot add the linker to PATH: {e}")))?;
        check_espflash()?;
        Ok(Self { path })
    }

    fn cargo(&self, folder: &Path) -> Command {
        let mut command = run("esp", "cargo");
        // Errors and progress go straight to the screen.
        command.env("PATH", &self.path);
        command.current_dir(folder).stderr(Stdio::inherit());
        command
    }

    /// What Cargo knows about the package in this folder and everything it depends on.
    pub fn metadata(&self, folder: &Path, locked: bool) -> Result<Value, Failure> {
        let mut command = self.cargo(folder);
        command.args(METADATA).args(locked.then_some("--locked"));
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

    /// Runs `cargo build` for one program, with these arguments as well.
    pub fn build(
        &self,
        folder: &Path,
        program: &str,
        change: impl FnOnce(&mut Command),
    ) -> Result<Built, Failure> {
        let mut command = self.cargo(folder);
        command.args(["build", "--release", "--target", TRIPLE, "--bin", program]);
        command.arg("--message-format=json-render-diagnostics");
        change(&mut command);
        let output = command.output().map_err(|e| no_start("rustup", &e))?;
        if !output.status.success() {
            return Err(Failure::failed(format!(
                "{program} does not compile. The message of Cargo is above"
            )));
        }
        read_messages(&output.stdout)
            .ok_or_else(|| Failure::failed(format!("Cargo made no program {program}")))
    }

    /// Turns a compiled program into the format that the chip loads.
    pub fn save_image(
        &self,
        program: &Path,
        flash_size: &str,
        out: &Path,
    ) -> Result<Vec<u8>, Failure> {
        let mut command = Command::new("espflash");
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

fn parse_metadata(output: &[u8]) -> Result<Value, Failure> {
    serde_json::from_slice(output)
        .map_err(|e| Failure::failed(format!("cannot understand `cargo metadata`: {e}")))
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
    command.args(METADATA).arg("--config").arg(format!(
        "resolver.lockfile-path={}",
        string(&lock.to_string_lossy())
    ));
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
    let version = ask_rustc(RUST_VERSION, "Rust for this computer", "--version")?;
    if version.starts_with(&format!("rustc {RUST_VERSION} ")) {
        return Ok(());
    }
    Err(Failure::failed(format!(
        "Auris needs Rust {RUST_VERSION} for this computer, but rustup gives: {version}. {INSTALL}"
    )))
}

pub fn check_compiler() -> Result<(), Failure> {
    let version = ask_rustc("esp", ESP_COMPILER, "--version")?;
    if version.contains(&format!("({XTENSA_VERSION})")) {
        return Ok(());
    }
    Err(Failure::failed(format!(
        "Auris needs version {XTENSA_VERSION} of {ESP_COMPILER}, but the `esp` toolchain is: {version}. {INSTALL}"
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

/// What espflash writes and says can change between versions, so take only the tested one.
pub fn check_espflash() -> Result<(), Failure> {
    let output = Command::new("espflash")
        .arg("--version")
        .output()
        .map_err(|e| no_start("espflash", &e))?;
    let version = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if version == format!("espflash {ESPFLASH_VERSION}") {
        return Ok(());
    }
    Err(Failure::failed(format!(
        "Auris needs espflash {ESPFLASH_VERSION}, but the one in PATH says: {version}. {INSTALL}"
    )))
}

/// Every call of rustup goes through here, because even `rustup --version` installs the
/// toolchain that a rust-toolchain.toml names.
fn rustup() -> Command {
    let mut command = Command::new("rustup");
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

/// The installer puts the linker inside the toolchain, in a folder named after its version.
fn linker_folder(sysroot: &Path) -> Result<PathBuf, Failure> {
    let versions = sysroot.join("xtensa-esp-elf");
    let mut folders: Vec<_> = fs::read_dir(&versions)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path().join("xtensa-esp-elf/bin"))
        .filter(|folder| folder.join(LINKER).is_file())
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

fn read_messages(messages: &[u8]) -> Option<Built> {
    let mut for_chip = HashSet::new();
    let mut program = None;
    for line in messages.split(|b| *b == b'\n') {
        let Ok(message) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        let files = message["filenames"].as_array().into_iter().flatten();
        // Build scripts and macros run on this computer, so they are in another folder.
        let on_chip = files
            .filter_map(Value::as_str)
            .any(|file| Path::new(file).iter().any(|part| part == TRIPLE));
        if message["reason"] == "compiler-artifact" && on_chip {
            for_chip.extend(message["package_id"].as_str().map(str::to_owned));
            if let Some(file) = message["executable"].as_str() {
                program = Some(PathBuf::from(file));
            }
        }
    }
    Some(Built {
        for_chip,
        program: program?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_versions_are_the_ones_that_setup_installs() {
        let scripts = include_str!("../../../scripts/env.sh");
        assert!(scripts.contains(&format!("\nXTENSA_VERSION={XTENSA_VERSION}\n")));
        assert!(scripts.contains(&format!("\nRUST_VERSION={RUST_VERSION}\n")));
        assert!(scripts.contains(&format!("\nESPFLASH_VERSION={ESPFLASH_VERSION}\n")));
    }

    #[test]
    fn only_what_was_compiled_for_the_chip_counts() {
        let line = |id: &str, file: &str, executable: &str| {
            format!(
                r#"{{"reason":"compiler-artifact","package_id":"{id}","filenames":["{file}"],"executable":{executable}}}"#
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
            r#"{"reason":"build-finished","success":true}"#.into(),
        ];
        let built = read_messages(messages.join("\n").as_bytes()).unwrap();
        assert_eq!(built.program, Path::new(device));
        let expected = ["hal", "device"].map(str::to_owned);
        assert_eq!(built.for_chip, HashSet::from(expected));
        assert!(read_messages(messages[1].as_bytes()).is_none());
    }
}
