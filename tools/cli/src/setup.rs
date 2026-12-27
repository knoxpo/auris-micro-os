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
    commands::Options,
    doctor,
    output::{self, Failure, array, object, print_error, string},
    prompt,
    toolchain::{self, no_start, version},
    ui,
};

/// Something to install.
struct Part {
    name: &'static str,
    version: &'static str,
    there: bool,
    /// In MB, on an Apple silicon Mac. Others differ a little.
    size: u32,
    address: String,
    folder: PathBuf,
}

pub fn run(options: &Options, json: bool) -> Result<String, Failure> {
    let computer = computer(env::consts::OS, env::consts::ARCH)?;
    let home = toolchain::auris_home()?;
    let parts = plan(computer, &home)?;
    let wanted: Vec<_> = parts.iter().filter(|part| !part.there).collect();
    let needs = missing_programs(!wanted.is_empty());
    let fields = || vec![("parts", array(parts.iter().map(Part::json)))];
    let done = |text: &str| {
        let mut fields = fields();
        fields.insert(0, ("ok", "true".into()));
        if json { object(&fields) } else { text.into() }
    };
    if !json {
        output::print(&describe(&parts, needs.is_empty()));
    }
    if options.has("--dry-run") {
        for need in &needs {
            print_error(need);
        }
        return Ok(done("This was only the plan. Nothing was installed"));
    }
    if !needs.is_empty() {
        let message = format!("{}. Then run `auris setup` again", needs.join(". "));
        return Err(Failure::failed(message).with_fields(fields()));
    }
    if wanted.is_empty() {
        return Ok(done("Everything is there already. Nothing to install"));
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

    let count = wanted.len();
    for (i, part) in wanted.into_iter().enumerate() {
        let name = part.title();
        print_error(&format!("Installing {} of {count}: {name}", i + 1));
        install(part, computer, &home)
            .map_err(|failure| failure.with_hint("Run `auris setup` again to go on"))?;
    }
    doctor::after_setup(json)?;
    Ok(done("Everything is installed. Next: auris new"))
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
            ("version", string(self.version)),
            ("there", self.there.to_string()),
            ("download_mb", self.size.to_string()),
            ("address", string(&self.address)),
            ("folder", string(&self.folder.display().to_string())),
        ])
    }
}

fn plan(computer: &str, home: &Path) -> Result<Vec<Part>, Failure> {
    let cargo = toolchain::cargo_home()?;
    let rustup_home = env::var_os("RUSTUP_HOME").filter(|folder| !folder.is_empty());
    let rustup_home = match rustup_home {
        Some(folder) => PathBuf::from(folder),
        None => toolchain::home()?.join(".rustup"),
    };
    let rustup = toolchain::check_rustup().is_ok();
    let compiler =
        rustup && toolchain::find_linker().is_ok() && toolchain::check_compiler().is_ok();
    let tool = |name, key, there, size| {
        let download = Download::new(key, computer);
        Part {
            name,
            version: download.version,
            there,
            size,
            address: download.address,
            folder: toolchain::tool_folder(home, name, download.version),
        }
    };
    let mut parts = vec![Part {
        folder: cargo.join("bin"),
        ..tool("rustup", "RUSTUP", rustup, 11)
    }];
    // Only the repository needs it, to build this command. A project does not.
    if !IS_RELEASE {
        parts.push(Part {
            name: "Rust",
            version: version("RUST_VERSION"),
            there: rustup && toolchain::check_host_rust().is_ok(),
            size: 91,
            address: "https://static.rust-lang.org/dist".into(),
            folder: rustup_home.join("toolchains"),
        });
    }
    // It has no other use than to install the compiler.
    if !compiler {
        let there = espup(home).is_some();
        parts.push(tool("espup", "ESPUP", there, 11));
    }
    parts.push(Part {
        name: "ESP32 compiler",
        version: version("XTENSA_VERSION"),
        there: compiler,
        size: 289,
        address: "https://github.com/esp-rs/rust-build and Espressif's releases of GCC and LLVM"
            .into(),
        folder: rustup_home.join("toolchains/esp"),
    });
    let espflash = toolchain::check_espflash().is_ok();
    parts.push(tool("espflash", "ESPFLASH", espflash, 8));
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
    if parts.iter().any(|p| p.name == "ESP32 compiler" && !p.there) {
        text += " The compiler takes 1.4 GB on the disk.\nespup downloads the compiler. It trusts the address (HTTPS) and compares no checksum.";
        if toolchain::has_esp() {
            text += "\nThis replaces the toolchain `esp` that is there, which can affect other projects.";
        }
        if cfg!(windows) {
            text += "\nOn Windows, espup also adds the compiler to PATH.";
        }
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

fn install(part: &Part, computer: &str, home: &Path) -> Result<(), Failure> {
    match part.name {
        "rustup" => {
            let work = Work::new(home)?;
            let file = work.fetch(&Download::new("RUSTUP", computer))?;
            let mut rustup = Command::new(file);
            rustup.args(["-y", "--no-modify-path", "--profile", "minimal"]);
            rustup.args(["--default-toolchain", "none"]);
            finish("rustup-init", &mut rustup, "")
        }
        "Rust" => {
            let mut rustup = toolchain::rustup();
            rustup.args(["toolchain", "install", part.version, "--no-self-update"]);
            finish("rustup", rustup.args(["--profile", "minimal"]), "")
        }
        "ESP32 compiler" => install_compiler(home),
        "espup" => install_tool(home, part.name, &Download::new("ESPUP", computer)),
        _ => install_tool(home, part.name, &Download::new("ESPFLASH", computer)),
    }
}

fn install_compiler(home: &Path) -> Result<(), Failure> {
    let program = espup(home).ok_or_else(|| Failure::failed("espup is gone again"))?;
    let export = if cfg!(windows) {
        "export-esp.ps1"
    } else {
        "export-esp.sh"
    };
    // espup writes the export file there last, and does not make the folder.
    create(home)?;
    let mut espup = Command::new(program);
    espup.args(["install", "--targets", "esp32", "--name", "esp"]);
    espup.args(["--toolchain-version", version("XTENSA_VERSION")]);
    espup.args(["--stable-version", version("RUST_VERSION")]);
    espup.arg("--export-file").arg(home.join(export));
    // The released espup looks for liblzma in Homebrew. macOS has its own copy here.
    if cfg!(target_os = "macos") {
        espup.env("DYLD_FALLBACK_LIBRARY_PATH", "/usr/lib");
    }
    // It calls rustup, which can be new.
    let path = env::var_os("PATH").unwrap_or_default();
    let folders = [toolchain::cargo_home()?.join("bin")];
    let folders = folders.into_iter().chain(env::split_paths(&path));
    let path = env::join_paths(folders)
        .map_err(|e| Failure::failed(format!("cannot add Cargo's folder to PATH: {e}")))?;
    // Everybody behind one internet address shares this limit, such as in an office.
    let hint = ". If that is about a rate limit, GitHub takes no more requests from your internet address for up to an hour. Wait, or set GITHUB_TOKEN";
    finish("espup", espup.env("PATH", path), hint)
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

/// A file with a known checksum.
struct Download {
    version: &'static str,
    address: String,
    sha256: String,
    is_zip: bool,
}

impl Download {
    /// `key` is the start of the names in scripts/versions.env.
    fn new(key: &str, computer: &str) -> Self {
        let number = version(&format!("{key}_VERSION"));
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
            version: number,
            is_zip: address.ends_with(".zip"),
            address,
            sha256: sha256.into(),
        }
    }
}

/// A folder for one download, which is gone in the end. Nothing in it is used before its
/// checksum was right.
struct Work(PathBuf);

impl Work {
    fn new(home: &Path) -> Result<Self, Failure> {
        const NAME: &str = ".download-";
        let tools = home.join("tools");
        create(&tools)?;
        // Left behind by one that was interrupted.
        for entry in fs::read_dir(&tools).into_iter().flatten().flatten() {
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
        if found != download.sha256 {
            return Err(Failure::failed(format!(
                "{} is not the expected file, so it was deleted. Its SHA-256 is {found}, but should be {}",
                download.address, download.sha256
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
    let folder = toolchain::tool_folder(home, name, download.version);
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
                let file = Download::new(key, computer);
                assert_eq!(file.sha256.len(), 64, "{key} {computer}");
                let hex = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
                assert!(file.sha256.chars().all(hex));
                assert!(file.address.contains(computer) && file.address.contains(file.version));
            }
        }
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
            version: "1.2.3",
            address: format!("{address}/{name}"),
            sha256: digest.iter().map(|byte| format!("{byte:02x}")).collect(),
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
            let file = Download::new(key, computer);
            install_tool(&home, name, &file).unwrap();
            let program = toolchain::tool_folder(&home, name, file.version);
            let mut program = Command::new(program.join(toolchain::exe(name)));
            program.env("DYLD_FALLBACK_LIBRARY_PATH", "/usr/lib");
            let output = program.arg("--version").output().unwrap();
            let version = String::from_utf8(output.stdout).unwrap();
            assert_eq!(version.trim(), format!("{name} {}", file.version));
        }
        // Only the download. Nothing is installed.
        let work = Work::new(&home).unwrap();
        work.fetch(&Download::new("RUSTUP", computer)).unwrap();
        drop(work);
        fs::remove_dir_all(&home).unwrap();
    }
}
