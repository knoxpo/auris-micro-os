//! `auris publish`: puts a package into the checkout of a private registry, which is a Git
//! repository of plain files that Cargo reads as they are. It never pushes. The format and the
//! reasons are in proposals/private-registry.md. `auris add` takes what it knows about the registry
//! from here.

use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use auris_board::{Problem, Refused};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::{
    commands::Options,
    device_crate,
    doctor::new_folder,
    output::{CANCELLED, Failure, array, object, print_error, string},
    project, prompt, serial, toolchain, ui,
};

/// The name of the registry in Cargo's settings and in every Cargo.toml. A working name. A macro,
/// because the help needs it too.
macro_rules! registry {
    () => {
        "auris-private"
    };
}
pub const REGISTRY: &str = registry!();
pub const REGISTRY_HELP: &str = concat!(
    "where to take it from. Without it, ",
    registry!(),
    ". For crates.io, crates-io"
);
/// The folder of the checkout in the home folder. A macro, because the help needs it too.
macro_rules! checkout {
    () => {
        "auris-packages"
    };
}
/// It counts for `auris build` and all commands that build too, so that one place is enough.
const CHECKOUT_VARIABLE: &str = "AURIS_CHECKOUT";
pub const CHECKOUT_HELP: &str = concat!(
    "the registry's checkout. Without it, AURIS_CHECKOUT or ~/",
    checkout!()
);
/// The file in the checkout that holds the word before every package name.
const PREFIX_FILE: &str = "prefix";
/// How an index names crates.io. `cargo metadata` writes null for it, but in an index null means
/// the registry that the index belongs to.
const CRATES_IO: &str = "https://github.com/rust-lang/crates.io-index";
/// Cargo packs this file only if the package is in Git.
const FROM_GIT: &str = ".cargo_vcs_info.json";
/// Cargo makes these itself, so they do not have to be in the folder of the package.
const FROM_CARGO: [&str; 3] = [FROM_GIT, "Cargo.toml.orig", "Cargo.lock"];
/// Somebody pressed Ctrl-C.
static STOP: AtomicBool = AtomicBool::new(false);
/// Every package of the repository of Auris itself. Names in a registry can start with `auris-` too,
/// so this list keeps the two apart. A test compares it with the repository.
#[rustfmt::skip]
const AURIS: &[&str] = &[
    "auris", "auris-adc-voltage", "auris-async", "auris-bluetooth", "auris-board", "auris-boot",
    "auris-bootloader-esp32", "auris-c", "auris-chip-esp32", "auris-cli", "auris-clock", "auris-crash",
    "auris-device", "auris-ds18b20", "auris-gpio-button", "auris-gpio-led", "auris-kernel",
    "auris-kernel-esp32", "auris-link", "auris-log", "auris-macros", "auris-mock-indicator", "auris-one-wire",
    "auris-ota", "auris-ota-link", "auris-pack", "auris-power", "auris-pwm-led", "auris-radio-esp32",
    "auris-runtime-esp32", "auris-shell", "auris-sht3x", "auris-signature", "auris-sleep",
    "auris-start-esp32", "auris-storage", "auris-supervisor", "auris-vl53l0x", "example-esp32-apps",
    "example-esp32-async-test", "example-esp32-bare-start", "example-esp32-bench", "example-esp32-benchmark",
    "example-esp32-bluetooth", "example-esp32-board-test", "example-esp32-bus-test", "example-esp32-buttons",
    "example-esp32-c-driver-test", "example-esp32-callback-test", "example-esp32-chip-test",
    "example-esp32-clock-test", "example-esp32-crash-test", "example-esp32-flash-test", "example-esp32-hello",
    "example-esp32-io-test", "example-esp32-kernel-test", "example-esp32-light-bh1750", "example-esp32-light-sleep-test", "example-esp32-light-veml7700",
    "example-esp32-log-test", "example-esp32-onboard", "example-esp32-ota-test",
    "example-esp32-page-examples", "example-esp32-panic-test", "example-esp32-power",
    "example-esp32-pulse-test", "example-esp32-radio-io-test", "example-esp32-radio-start",
    "example-esp32-schedule-test", "example-esp32-shell-test", "example-esp32-signature-test",
    "example-esp32-sleep-after", "example-esp32-sleep-every", "example-esp32-sleep-night",
    "example-esp32-sleep-test", "example-esp32-spi-test", "example-esp32-start-test",
    "example-esp32-stay-awake", "example-esp32-storage-test", "example-esp32-stress-test",
    "example-esp32-supervisor-test", "example-esp32-trial-test", "example-esp32-uart-test",
    "example-esp32-update-power", "example-esp32-update-power-mains", "example-esp32-update-test",
    "radio-size-spike",
];

/// Returns what to print.
pub fn run(options: &Options, json: bool) -> Result<String, Failure> {
    let here = project::here()?;
    let is_package = |f: &&Path| f.join("Cargo.toml").is_file();
    let folder = here.ancestors().find(is_package).ok_or_else(|| {
        Failure::usage(format!(
            "there is no Cargo.toml in {} or above it. Go to the folder of a package",
            here.display()
        ))
    })?;
    let checkout = checkout_folder(options, &here)?;
    toolchain::check_compiler()?;
    let checkout = Checkout::open(checkout)?;
    ui::step(1, 3, "the checkout of the registry");
    let pulled = checkout.pull()?;
    if !pulled && !json {
        print_error("The checkout has no remote, so nothing was pulled.");
    }
    let work = work_folder("publish")?;
    // From here on, Ctrl-C ends only Cargo or Git. Then everything is taken back.
    serial::on_ctrl_c(&STOP);
    let packed = pack(folder, &checkout, &work);
    let _ = fs::remove_dir_all(&work);
    let added = match packed {
        _ if stopped() => return Err(cancelled()),
        packed => packed?,
    };
    ui::step(3, 3, "the index");
    let commit = checkout.add(&added)?;

    let push = format!("{} push", checkout.command());
    if json {
        return Ok(object(&[
            ("ok", "true".into()),
            ("name", string(&added.name)),
            ("version", string(&added.version)),
            ("registry", string(REGISTRY)),
            ("checkout", string(&checkout.folder.display().to_string())),
            ("file", string(&added.file)),
            ("bytes", added.content.len().to_string()),
            ("sha256", string(&added.sha256)),
            ("commit", string(&commit)),
            ("files", array(added.files.iter().map(|f| string(f)))),
            ("pulled", pulled.to_string()),
            ("pushed", "false".into()),
            ("next", if pulled { string(&push) } else { "null".into() }),
        ]));
    }
    let text = format!(
        "Added {} {} to {REGISTRY}\n  checkout  {}\n  file      {}, {} bytes\n  SHA-256   {}\n  commit    {}\n  packed    {}",
        added.name,
        added.version,
        checkout.folder.display(),
        added.file,
        added.content.len(),
        added.sha256,
        commit,
        added.files.join("\n            "),
    );
    let next = if pulled {
        format!("Nobody else has it yet. Look at the packed files, and then push:\n  {push}")
    } else {
        "Nobody else has it yet. The checkout has no remote to push to.".into()
    };
    Ok(format!("{}\n\n{next}", ui::result(&text)))
}

/// Where the checkout is, or would be.
pub fn checkout_folder(options: &Options, here: &Path) -> Result<PathBuf, Failure> {
    let named = options.value("--checkout").map(|folder| here.join(folder));
    match named.or_else(|| checkout_in_variable(here)) {
        Some(folder) => Ok(folder),
        None => Ok(toolchain::home()?.join(checkout!())),
    }
}

pub fn checkout_in_variable(here: &Path) -> Option<PathBuf> {
    let folder = env::var_os(CHECKOUT_VARIABLE).filter(|folder| !folder.is_empty())?;
    Some(here.join(folder))
}

/// The checkout for a command that has no option for it. Most people have none, and that is no
/// failure. But one that somebody has named has to be there.
pub fn checkout(here: &Path) -> Result<Option<Checkout>, Failure> {
    match checkout_in_variable(here) {
        Some(folder) => Checkout::find(folder).map(Some),
        None => Ok(toolchain::home()
            .and_then(|home| Checkout::find(home.join(checkout!())))
            .ok()),
    }
}

fn stopped() -> bool {
    STOP.load(Ordering::Relaxed)
}

fn cancelled() -> Failure {
    print_error(CANCELLED);
    Failure::cancelled()
}

/// An empty folder for one run. It is in the Auris home and not in the one for temporary files,
/// because Cargo takes settings from every folder above it too, and on some systems everybody can
/// write there.
pub fn work_folder(name: &str) -> Result<PathBuf, Failure> {
    let parent = toolchain::auris_home()?.join("work");
    fs::create_dir_all(&parent)
        .map_err(|e| Failure::failed(format!("cannot create {}: {e}", parent.display())))?;
    // A run that was killed leaves its folder, and nobody else cleans up here.
    const DAY: Duration = Duration::from_secs(24 * 60 * 60);
    for entry in fs::read_dir(&parent).into_iter().flatten().flatten() {
        let changed = entry.metadata().and_then(|m| m.modified()).ok();
        let age = changed.and_then(|time| time.elapsed().ok());
        if age.is_some_and(|age| age > DAY) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
    new_folder(&parent, name)
}

/// A package that has passed all checks.
struct Packed {
    name: String,
    version: String,
    /// The name of its file in the checkout.
    file: String,
    content: Vec<u8>,
    sha256: String,
    /// For the index.
    line: String,
    /// What is in the package.
    files: Vec<String>,
}

/// `work` is an empty folder. Changes nothing in the checkout and nothing in the package.
fn pack(folder: &Path, checkout: &Checkout, work: &Path) -> Result<Packed, Failure> {
    // In a folder of its own, so that a `.cargo` folder beside the package or above it has no say.
    let registry = Registry {
        address: address(work, work)??,
        owner: checkout.owner()?,
    };
    let manifest = folder.join("Cargo.toml");
    let package = metadata(folder, &manifest)?;
    let (name, version) = (text(&package, "name"), text(&package, "version"));
    let file = manifest.display().to_string();
    let source = fs::read_to_string(&manifest)
        .map_err(|e| Failure::failed(format!("cannot read {file}: {e}")))?;

    ui::step(2, 3, "the package");
    let mut problems = check_metadata(&package, &file, source.clone());
    let mut texts = check_name(name, &registry.owner.prefix);
    if checkout.has(name, version)? {
        texts.push(format!(
            "{name} {version} is in {REGISTRY} already, and a version is never replaced. Raise the version"
        ));
    }
    if package["publish"] != json!([REGISTRY]) {
        texts.push(format!(
            "the package can go to another registry. Write publish = [\"{REGISTRY}\"] in [package], and nothing else. Then Cargo itself refuses to send it to crates.io"
        ));
    }
    texts.extend(check_dependencies(&package, &registry));
    let files = match packed_files(folder, name) {
        Ok(files) => files,
        Err(said) if said.contains("--locked") => {
            texts.push(
                "Cargo.lock does not fit Cargo.toml. After a new version or another dependency, both have to be committed. Run `cargo update --workspace`, and commit Cargo.lock".into(),
            );
            Vec::new()
        }
        // Then Cargo stumbled over the same.
        Err(_) if !(texts.is_empty() && problems.is_empty()) => Vec::new(),
        Err(said) => {
            print_error(said.trim_end());
            return Err(cannot_pack(name));
        }
    };
    if !files.is_empty() {
        texts.extend(check_files(folder, &files));
    }
    problems.extend(texts.into_iter().map(|text| problem(&file, text)));
    refuse(problems)?;
    check_committed(folder, name)?;
    let problems = check_workspace_files(folder)?;
    refuse(problems.into_iter().map(|t| problem(&file, t)).collect())?;

    // Outside the package, and with the Cargo.lock that is there, so that nothing there changes.
    let out = work.join("target");
    let mut cargo = toolchain::cargo()?;
    cargo.current_dir(folder).stdout(Stdio::null());
    cargo.args(["package", "--locked", "--package", name]);
    in_folder(&mut cargo, &out);
    let status = cargo
        .status()
        .map_err(|e| toolchain::no_start("rustup", &e))?;
    if !status.success() {
        return Err(cannot_pack(name));
    }
    // What Cargo wrote into the package counts, and not what stands in the source.
    let copy = out.join("package").join(format!("{name}-{version}"));
    let packed = metadata(&copy, &copy.join("Cargo.toml"))?;
    let mut problems: Vec<_> = check_packed(&package, &packed)
        .into_iter()
        .chain(check_dependencies(&packed, &registry))
        .map(|text| problem(&file, text))
        .collect();
    if links_c(&copy, &packed, &out)? {
        problems.extend(auris_board::check_c_code(&file, source));
    }
    refuse(problems)?;
    check_board_module(&copy, &packed, &registry, work, &out)?;

    let crate_file = format!("{name}-{version}.crate");
    let from = out.join("package").join(&crate_file);
    let content = fs::read(&from)
        .map_err(|e| Failure::failed(format!("cannot read {}: {e}", from.display())))?;
    let sha256: String = Sha256::digest(&content)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok(Packed {
        name: name.into(),
        version: version.into(),
        file: crate_file,
        line: index_line(&packed, &registry.address, &sha256),
        content,
        sha256,
        files,
    })
}

pub fn problem(file: &str, text: String) -> Problem {
    Problem {
        file: file.into(),
        line: None,
        code: None,
        text,
    }
}

pub fn refuse(problems: Vec<Problem>) -> Result<(), Failure> {
    if problems.is_empty() {
        return Ok(());
    }
    Err(project::refused(Refused {
        problems,
        warnings: Vec::new(),
    }))
}

fn cannot_pack(name: &str) -> Failure {
    Failure::failed(format!(
        "Cargo cannot pack {name}. Its message is above. The registry was not changed"
    ))
}

/// Text of somebody else for a screen. Characters that move the cursor, hide text or turn its
/// direction become visible, so that nobody can write lines of their own into a list.
pub fn visible(text: &str) -> String {
    let hides = |c: char| {
        let more = [
            '\u{ad}'..='\u{ad}',
            '\u{61c}'..='\u{61c}',
            '\u{180e}'..='\u{180e}',
            '\u{200b}'..='\u{200f}',
            '\u{2028}'..='\u{202e}',
            '\u{2060}'..='\u{206f}',
            '\u{feff}'..='\u{feff}',
            '\u{e0000}'..='\u{e007f}',
        ];
        c.is_control() || more.iter().any(|range| range.contains(&c))
    };
    let mut out = String::new();
    for c in text.chars() {
        if hides(c) {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    out
}

pub fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

pub fn list<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value[key].as_array().into_iter().flatten()
}

/// As [`visible`], but keeps the ends of the lines.
fn visible_lines(text: &str) -> String {
    let lines: Vec<_> = text.lines().map(visible).collect();
    lines.join("\n")
}

/// Lets Cargo put everything that it makes into this folder.
fn in_folder(cargo: &mut Command, out: &Path) {
    cargo.arg("--target-dir").arg(out);
    cargo.env("CARGO_BUILD_BUILD_DIR", out);
}

/// What Cargo knows about the package with this Cargo.toml, without what it depends on.
fn metadata(folder: &Path, manifest: &Path) -> Result<Value, Failure> {
    let mut cargo = toolchain::cargo()?;
    cargo.current_dir(folder).stderr(Stdio::inherit());
    cargo.args(["metadata", "--format-version=1", "--no-deps"]);
    let output = cargo
        .output()
        .map_err(|e| toolchain::no_start("rustup", &e))?;
    if !output.status.success() {
        return Err(Failure::failed(format!(
            "Cargo cannot read {}. Its message is above",
            manifest.display()
        )));
    }
    let all: Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| Failure::failed(format!("cannot understand `cargo metadata`: {e}")))?;
    let real = |path: &Path| path.canonicalize().ok();
    let wanted = real(manifest);
    list(&all, "packages")
        .find(|p| real(Path::new(text(p, "manifest_path"))) == wanted)
        .cloned()
        .ok_or_else(|| {
            Failure::failed(format!(
                "{} has no [package]. Go to the folder of one package",
                manifest.display()
            ))
        })
}

/// The address of the registry in the settings that Cargo has in the folder `from`. Asks Cargo about
/// a package that uses the registry, which it makes in `work`. The `Err` inside says that Cargo does
/// not know the address.
pub fn address(work: &Path, from: &Path) -> Result<Result<String, Failure>, Failure> {
    let folder = work.join("address");
    let manifest = format!(
        "[package]\nname = \"address\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[workspace]\n[lib]\npath = \"lib.rs\"\n[dependencies]\nx = {{ version = \"1\", registry = \"{REGISTRY}\" }}\n"
    );
    let write = || {
        fs::create_dir_all(&folder)?;
        fs::write(folder.join("lib.rs"), "")?;
        fs::write(folder.join("Cargo.toml"), manifest)
    };
    write().map_err(|e| Failure::failed(format!("cannot write to {}: {e}", folder.display())))?;
    let output = toolchain::cargo_to_look()?
        .current_dir(from)
        .args(["metadata", "--format-version=1", "--no-deps"])
        .arg("--manifest-path")
        .arg(folder.join("Cargo.toml"))
        .output()
        .map_err(|e| toolchain::no_start("rustup", &e))?;
    let found: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
    let address = found["packages"][0]["dependencies"][0]["registry"].as_str();
    Ok(address.map(str::to_owned).ok_or_else(|| {
        let said = String::from_utf8_lossy(&output.stderr).trim_end().to_owned();
        Failure::failed(format!(
            "Cargo does not know the address of {REGISTRY}. Its message is above. Set index in [registries.{REGISTRY}] in the config.toml of your Cargo folder"
        ))
        .with_list(said)
    }))
}

/// The paths of the files that Cargo would pack, or what Cargo said.
fn packed_files(folder: &Path, name: &str) -> Result<Vec<String>, String> {
    let output = toolchain::cargo()
        .map_err(|failure| failure.message().to_owned())?
        .current_dir(folder)
        // Without --locked, this would already change Cargo.lock.
        .args(["package", "--list", "--locked"])
        // Changes that are not committed are refused later.
        .args(["--allow-dirty", "--package", name])
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let files = String::from_utf8_lossy(&output.stdout).into_owned();
    Ok(files.lines().map(str::to_owned).collect())
}

/// Cargo itself knows which files count: those that it packs.
fn check_committed(folder: &Path, name: &str) -> Result<(), Failure> {
    let output = toolchain::cargo()?
        .current_dir(folder)
        .args(["package", "--list", "--locked", "--package", name])
        .output()
        .map_err(|e| toolchain::no_start("rustup", &e))?;
    if output.status.success() {
        return Ok(());
    }
    print_error(String::from_utf8_lossy(&output.stderr).trim_end());
    let hint = "Commit all changes first, because `auris publish` has no --allow-dirty";
    Err(cannot_pack(name).with_hint(hint))
}

/// The Cargo.toml of the workspace that this folder belongs to. Without a workspace, its own.
pub fn workspace_manifest(folder: &Path) -> Result<Option<PathBuf>, Failure> {
    let output = toolchain::cargo()?
        .current_dir(folder)
        .stderr(Stdio::inherit())
        .args(["locate-project", "--workspace", "--message-format=plain"])
        .output()
        .map_err(|e| toolchain::no_start("rustup", &e))?;
    let path = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    Ok(output.status.success().then(|| path.into()))
}

/// A package can take its version, its dependencies and more from the Cargo.toml of its workspace,
/// and Cargo makes the packed Cargo.lock from the one there. Cargo does not look whether these two
/// are committed.
fn check_workspace_files(folder: &Path) -> Result<Vec<String>, Failure> {
    let manifest = workspace_manifest(folder)?.ok_or_else(|| {
        Failure::failed(format!(
            "Cargo cannot find the workspace of {}. Its message is above",
            folder.display()
        ))
    })?;
    let mut found = Vec::new();
    for file in [manifest.with_file_name("Cargo.lock"), manifest] {
        let shown = file.display();
        let path = file
            .to_str()
            .ok_or_else(|| Failure::failed(format!("the path {shown} is not valid UTF-8 text")))?;
        if file.is_symlink() {
            found.push(format!("{shown} is a link. Put the file itself there"));
        } else if !git(folder, &["ls-files", "--error-unmatch", "--", path])?
            .status
            .success()
        {
            found.push(format!(
                "{shown} is not in the Git repository of the package, so nobody could make the same package again. Commit it first, also if .gitignore names it. `cargo generate-lockfile` makes a missing Cargo.lock"
            ));
        } else {
            let status = git(folder, &["status", "--porcelain", "--", path])?;
            if !status.status.success() || !status.stdout.is_empty() {
                found.push(format!(
                    "{shown} has changes that are not committed. Commit them first"
                ));
            }
        }
    }
    Ok(found)
}

/// Compiles the call that a board module makes for this driver, against the packed copy, so that a driver
/// whose type, names or classes do not fit its Cargo.toml is noticed by its author and not in a project.
fn check_board_module(
    copy: &Path,
    packed: &Value,
    registry: &Registry,
    work: &Path,
    out: &Path,
) -> Result<(), Failure> {
    let manifest = copy.join("Cargo.toml");
    let file = manifest.display().to_string();
    let source = fs::read_to_string(&manifest)
        .map_err(|e| Failure::failed(format!("cannot read {file}: {e}")))?;
    let library = list(packed, "targets")
        .find(|t| list(t, "kind").any(|kind| kind.as_str().is_some_and(|k| k.ends_with("lib"))));
    let Some(library) = library else {
        return Ok(());
    };
    let crate_name = text(library, "name").replace('-', "_");
    let read = auris_board::Package::read(&file, source);
    let read = read.map_err(|problem| {
        project::refused(Refused {
            problems: vec![problem],
            warnings: Vec::new(),
        })
    })?;
    let Some(code) = read.board_module_check(&crate_name) else {
        return Ok(());
    };
    let name = text(packed, "name");
    let device = list(packed, "dependencies")
        .find(|d| d["name"] == device_crate::NAME && d["kind"].is_null());
    let Some(device) = device else {
        return Err(Failure::failed(format!(
            "{name} is a driver of version 2 of the driver interface and does not depend on {}. The registry was not changed",
            device_crate::NAME
        )));
    };
    let quoted = |text: &str| string(text);
    let text_of_check = format!(
        "[package]\nname = \"board-module\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[workspace]\n[lib]\npath = \"lib.rs\"\n[dependencies]\n{name} = {{ path = {} }}\nauris-device = {{ version = {}, registry-index = {} }}\nembedded-hal = \"1\"\nembedded-hal-async = \"1\"\n",
        quoted(&copy.display().to_string()),
        quoted(text(device, "req")),
        quoted(&registry.address),
    );
    let folder = work.join("board-module");
    let write = || {
        fs::create_dir(&folder)?;
        fs::write(folder.join("lib.rs"), code)?;
        fs::write(folder.join("Cargo.toml"), text_of_check)
    };
    write().map_err(|e| Failure::failed(format!("cannot write to {}: {e}", folder.display())))?;
    let mut cargo = toolchain::cargo()?;
    cargo.current_dir(&folder).stdout(Stdio::null());
    cargo.arg("check");
    in_folder(&mut cargo, out);
    let status = cargo
        .status()
        .map_err(|e| toolchain::no_start("rustup", &e))?;
    if status.success() {
        return Ok(());
    }
    Err(Failure::failed(format!(
        "a board module of {name} does not compile. The messages of the compiler are above. Compare the type, Bind, Options and the classes of the driver with [package.metadata.auris]. The registry was not changed"
    )))
}

/// Whether the build script of the packed copy links C code or a finished library. Cargo has built
/// the copy already, so it only has to say again what it did.
fn links_c(copy: &Path, packed: &Value, out: &Path) -> Result<bool, Failure> {
    let has_script =
        list(packed, "targets").any(|t| list(t, "kind").any(|kind| kind == "custom-build"));
    if !has_script {
        return Ok(false);
    }
    let mut cargo = toolchain::cargo()?;
    cargo.current_dir(copy);
    cargo.args(["build", "--message-format=json"]);
    in_folder(&mut cargo, out);
    let output = cargo
        .output()
        .map_err(|e| toolchain::no_start("rustup", &e))?;
    if !output.status.success() {
        print_error(String::from_utf8_lossy(&output.stderr).trim_end());
        return Err(cannot_pack(text(packed, "name")));
    }
    let output = String::from_utf8_lossy(&output.stdout).into_owned();
    let messages = output
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok());
    Ok(messages
        .filter(|m| m["reason"] == "build-script-executed" && m["package_id"] == packed["id"])
        .any(|m| list(&m, "linked_libs").next().is_some()))
}

/// What the rules need to know about the registry.
struct Registry {
    address: String,
    owner: Owner,
}

/// Which names can only be packages of the owner of the registry.
pub struct Owner {
    /// With the `-` at its end.
    pub prefix: String,
    /// The packages that it has, as [`plain`] writes them.
    pub names: Vec<String>,
}

impl Registry {
    fn has(&self, dependency: &Value) -> bool {
        dependency["registry"] == *self.address
    }
}

impl Owner {
    pub fn owns(&self, name: &str) -> bool {
        let name = plain(name);
        name.starts_with(&self.prefix) || self.names.contains(&name)
    }
}

/// `-` and `_` count as the same in a name, and so do small and capital letters.
pub fn plain(name: &str) -> String {
    name.to_lowercase().replace('_', "-")
}

fn is_small(c: char) -> bool {
    matches!(c, 'a'..='z' | '0'..='9' | '-')
}

fn check_metadata(package: &Value, file: &str, source: String) -> Vec<Problem> {
    if package["metadata"]["auris"].is_null() {
        let text = "there is no [package.metadata.auris], which says what the package is and what it needs. docs/packages.md in the repository of Auris describes it";
        return vec![problem(file, text.into())];
    }
    let read = auris_board::Package::read(file, source);
    if let Err(problem) = read {
        return vec![problem];
    }
    check_versions(package)
        .into_iter()
        .map(|text| problem(file, text))
        .collect()
}

/// A driver for a newer version of a class has the first one too, so that it works in a program that exists.
fn check_versions(package: &Value) -> Vec<String> {
    let provides: Vec<_> = list(&package["metadata"]["auris"], "provides")
        .filter_map(Value::as_str)
        .collect();
    let newer = provides.iter().filter_map(|interface| {
        let (class, version) = interface.rsplit_once(".v")?;
        let first = format!("{class}.v1");
        (version != "1" && !provides.contains(&first.as_str())).then(|| {
            format!("provides has {interface} without {first}. A driver for a newer version of a class has the first one too")
        })
    });
    newer.collect()
}

/// Whether the name is one of Auris itself.
pub fn is_auris(name: &str) -> bool {
    AURIS.contains(&plain(name).as_str())
}

/// Whether the name is one of Auris itself, or would be with or without `auris-`.
fn is_like_auris(name: &str) -> bool {
    let name = plain(name);
    is_auris(&name)
        || is_auris(&format!("auris-{name}"))
        || name.strip_prefix("auris-").is_some_and(is_auris)
}

fn check_name(name: &str, prefix: &str) -> Vec<String> {
    let mut found = Vec::new();
    // Auris publishes this one, so that drivers from the registry can depend on it.
    if is_like_auris(name) && name != device_crate::NAME {
        found.push(format!(
            "the name {name} belongs to Auris itself. Choose another one"
        ));
    }
    if !name.chars().all(is_small) {
        found.push(format!(
            "the name {name} may have only small letters, digits and -"
        ));
    }
    let rest = plain(name);
    if rest.strip_prefix(prefix).is_none_or(str::is_empty) {
        found.push(format!(
            "the name {name} has to start with {prefix}, as every name in {REGISTRY}, and go on after it"
        ));
    }
    found
}

/// A dependency without a version that is only for tests. Cargo leaves it out of the package.
fn is_left_out(dependency: &Value) -> bool {
    dependency["kind"] == "dev" && dependency["req"] == "*" && is_elsewhere(dependency)
}

/// From Git or from a folder.
fn is_elsewhere(dependency: &Value) -> bool {
    dependency["path"].is_string() || text(dependency, "source").starts_with("git+")
}

fn check_dependencies(package: &Value, registry: &Registry) -> Vec<String> {
    let mut found = Vec::new();
    for dependency in list(package, "dependencies").filter(|d| !is_left_out(d)) {
        let name = text(dependency, "name");
        let ours = registry.has(dependency);
        if name == device_crate::NAME && !ours {
            found.push(format!(
                "the dependency {name} has to come from {REGISTRY}. Write registry = \"{REGISTRY}\" or registry-index beside its version"
            ));
        } else if is_auris(name) && name != device_crate::NAME {
            // Any other package of that name is not from Auris.
            found.push(format!(
                "the dependency {name} belongs to Auris itself, which is in no registry. A package that needs it stays a Git package"
            ));
        } else if text(dependency, "source").starts_with("git+") {
            found.push(format!(
                "the dependency {name} comes from Git. Cargo would drop its address and take a package of that name from crates.io. Use one from a registry"
            ));
        } else if dependency["path"].is_string() && (!ours || dependency["req"] == "*") {
            found.push(format!(
                "the dependency {name} comes from a folder. Cargo would drop the path and take a package of that name from crates.io. Publish {name} first, and write version = \"...\" and registry = \"{REGISTRY}\" beside its path"
            ));
        } else if !ours && registry.owner.owns(name) {
            found.push(format!(
                "the dependency {name} does not come from {REGISTRY}, but its name belongs there. Write registry = \"{REGISTRY}\" beside its version"
            ));
        } else if ours && !registry.owner.names.contains(&plain(name)) {
            found.push(format!(
                "the dependency {name} is not in {REGISTRY} yet. Publish it first"
            ));
        }
    }
    found
}

/// Finds a dependency for tests that Cargo has not left out after all: with version = "*", which
/// `cargo metadata` does not tell from no version.
fn check_packed(package: &Value, packed: &Value) -> Vec<String> {
    let left_out = list(package, "dependencies").filter(|d| is_left_out(d));
    let stayed = left_out.filter(|d| {
        list(packed, "dependencies").any(|p| {
            ["name", "rename", "kind", "target"]
                .iter()
                .all(|key| p[key] == d[key])
        })
    });
    stayed
        .map(|d| {
            format!(
                "the dependency {} for tests has a path or a Git address, and a version. Cargo would take a package of that name from a registry. Leave out the version",
                text(d, "name")
            )
        })
        .collect()
}

/// `files` are the paths in the package. Cargo follows links, and takes a readme or a licence from
/// any folder, so the content of a file can come from outside the package.
fn check_files(folder: &Path, files: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    if let Some(file) = files.iter().find(|file| visible(file) != **file) {
        found.push(format!(
            "the package would contain {}, a name with characters that a screen does not show. Give the file another name",
            visible(file)
        ));
    }
    let is_link = |file: &&String| {
        let path = folder.join(file);
        path.ancestors()
            .take_while(|path| *path != folder)
            .any(Path::is_symlink)
    };
    if let Some(file) = files.iter().find(is_link) {
        found.push(format!(
            "the package would contain {}, which is a link or in a linked folder. It can lead to a private file. Put the file itself there, or name it in exclude in [package]",
            visible(file)
        ));
    }
    let is_elsewhere = |file: &&String| {
        !FROM_CARGO.contains(&file.as_str()) && folder.join(file).symlink_metadata().is_err()
    };
    if let Some(file) = files.iter().find(is_elsewhere) {
        found.push(format!(
            "the package would contain {}, which is not in its folder. readme or license-file in Cargo.toml can lead out of it. Copy the file into the package",
            visible(file)
        ));
    }
    let is_settings = |file: &&String| {
        let mut parts = file.split(['/', '\\']);
        parts.any(|part| part.eq_ignore_ascii_case(".cargo"))
    };
    if let Some(file) = files.iter().find(is_settings) {
        found.push(format!(
            "the package would contain {file}, and a .cargo folder can hold a token. Move it out of the package, or name it in exclude in [package]"
        ));
    }
    if !files.iter().any(|file| file == FROM_GIT) {
        found.push(
            "the Cargo.toml is not committed in a Git repository, so nobody could compare the package with its source. Commit it first".into(),
        );
    }
    found
}

/// One version in the index, without the end of the line. `packed` is what `cargo metadata` says
/// about the packed copy.
fn index_line(packed: &Value, address: &str, sha256: &str) -> String {
    let dependencies: Vec<_> = list(packed, "dependencies")
        .map(|d| {
            // In an index, `name` is the one in the code, and `package` the real one.
            let (name, package) = match &d["rename"] {
                Value::Null => (&d["name"], &Value::Null),
                rename => (rename, &d["name"]),
            };
            let registry = match d["registry"].as_str() {
                None => json!(CRATES_IO),
                Some(own) if own == address => Value::Null,
                Some(other) => json!(other),
            };
            json!({
                "name": name,
                "req": d["req"],
                "features": d["features"],
                "optional": d["optional"],
                "default_features": d["uses_default_features"],
                "target": d["target"],
                "kind": d["kind"].as_str().unwrap_or("normal"),
                "registry": registry,
                "package": package,
            })
        })
        .collect();
    // Features with the newer way of writing have a place of their own, as on crates.io.
    let is_new = |values: &Value| {
        let mut values = values.as_array().into_iter().flatten();
        values.any(|v| {
            v.as_str()
                .is_some_and(|v| v.starts_with("dep:") || v.contains("?/"))
        })
    };
    let features = packed["features"].as_object().cloned().unwrap_or_default();
    let (new, old): (Map<_, _>, Map<_, _>) = features.into_iter().partition(|(_, v)| is_new(v));
    let mut line = json!({
        "name": packed["name"],
        "vers": packed["version"],
        "deps": dependencies,
        "cksum": sha256,
        "features": old,
        "yanked": false,
        "links": packed["links"],
    });
    if !new.is_empty() {
        line["features2"] = new.into();
        line["v"] = json!(2);
    }
    if !packed["rust_version"].is_null() {
        line["rust_version"] = packed["rust_version"].clone();
    }
    line.to_string()
}

/// The place of a package below `index`, as Cargo looks for it. The name is ASCII.
fn index_path(name: &str) -> PathBuf {
    let place = match name.len() {
        1 => "1".into(),
        2 => "2".into(),
        3 => format!("3/{}", &name[..1]),
        _ => format!("{}/{}", &name[..2], &name[2..4]),
    };
    Path::new("index").join(place).join(name)
}

/// Whether one of these lines has the version. What follows a `+` does not count for Cargo.
fn has_version(lines: &str, version: &str) -> bool {
    let core = |version: &str| version.split('+').next().unwrap_or_default().to_owned();
    lines
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .any(|line| core(text(&line, "vers")) == core(version))
}

fn git(folder: &Path, args: &[&str]) -> Result<Output, Failure> {
    let mut command = Command::new("git");
    command.arg("-C").arg(folder).args(args);
    // A hook of another repository sets these, and they win over the folder.
    for name in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_COMMON_DIR",
        "GIT_NAMESPACE",
    ] {
        command.env_remove(name);
    }
    if !prompt::allowed() {
        command.env("GIT_TERMINAL_PROMPT", "0");
        command.env("SSH_ASKPASS_REQUIRE", "force");
        for asks in ["GIT_ASKPASS", "SSH_ASKPASS"] {
            command.env(asks, "false");
        }
    }
    command.output().map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => {
            Failure::failed("git is not installed, or its folder is not in PATH")
        }
        _ => Failure::failed(format!("cannot run git: {e}")),
    })
}

/// The Git repository that holds the registry.
pub struct Checkout {
    folder: PathBuf,
}

impl Checkout {
    /// For reading only.
    pub fn find(folder: PathBuf) -> Result<Self, Failure> {
        if folder.join("index").is_dir() {
            return Ok(Self { folder });
        }
        Err(Failure::failed(format!(
            "there is no checkout of {REGISTRY} in {}. Clone the repository of the registry there, or name its folder with --checkout or in {CHECKOUT_VARIABLE}",
            folder.display()
        )))
    }

    /// Makes sure that it is one, and that it has no changes of somebody else that could end up in
    /// the commit.
    fn open(folder: PathBuf) -> Result<Self, Failure> {
        let shown = folder.display().to_string();
        let checkout = Self::find(folder)?;
        // Not a folder inside another repository, which would get the commit then.
        let above = checkout.git(&["rev-parse", "--show-prefix"])?;
        if !above.status.success() || !above.stdout.trim_ascii().is_empty() {
            return Err(Failure::failed(format!(
                "{shown} is not the top folder of a Git repository"
            )));
        }
        let changes = checkout.need(&["status", "--porcelain"], "cannot read its state")?;
        if !changes.is_empty() {
            return Err(Failure::failed(format!(
                "{shown} has changes that are not committed:\n{changes}\nIf `auris publish` was killed there, they are half a package, so do not commit them. This puts all of them aside, where `git stash` keeps them:\n  {} stash --include-untracked",
                checkout.command()
            )));
        }
        Ok(checkout)
    }

    fn git(&self, args: &[&str]) -> Result<Output, Failure> {
        git(&self.folder, args)
    }

    /// The start of a command for the person, which works in the checkout.
    fn command(&self) -> String {
        format!("git -C {}", ui::quoted(&self.folder.display().to_string()))
    }

    /// Runs git and returns what it printed, or fails with what it said.
    fn need(&self, args: &[&str], problem: &str) -> Result<String, Failure> {
        let output = self.git(args)?;
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout);
            return Ok(text.trim_end().to_owned());
        }
        let said = [&output.stderr, &output.stdout]
            .map(|text| String::from_utf8_lossy(text).trim().to_owned())
            .join("\n");
        Err(Failure::failed(format!(
            "{}: {problem}. Git says:\n{}",
            self.folder.display(),
            said.trim()
        )))
    }

    /// Takes what others have published. Returns false if there is no remote.
    fn pull(&self) -> Result<bool, Failure> {
        if self
            .need(&["remote"], "cannot read its remotes")?
            .is_empty()
        {
            return Ok(false);
        }
        let busy = ui::Busy::new("Pulling the checkout");
        // Stops if somebody rewrote the history, or published while a commit here was not pushed.
        let pulled = self.need(&["pull", "--ff-only"], "cannot pull with --ff-only");
        drop(busy);
        match pulled {
            Ok(_) => Ok(true),
            Err(failure) => Err(self.has_split()?.unwrap_or(failure)),
        }
    }

    /// Says what to do if both the checkout and its remote have commits that the other one does not
    /// have. Git itself advises a merge or a rebase, which is wrong for a registry.
    fn has_split(&self) -> Result<Option<Failure>, Failure> {
        let ask = |args: &[&str]| -> Result<Option<String>, Failure> {
            let output = self.git(args)?;
            let text = String::from_utf8_lossy(&output.stdout)
                .trim_end()
                .to_owned();
            Ok(output.status.success().then_some(text))
        };
        let commits = |range: &str| ask(&["log", "--format=  %h %s", range]);
        let (Some(mine), Some(theirs)) =
            (commits("@{upstream}..HEAD")?, commits("HEAD..@{upstream}")?)
        else {
            return Ok(None);
        };
        // The last state of the remote that this checkout knew and built on.
        let Some(known) = ask(&["merge-base", "--fork-point", "@{upstream}", "HEAD"])? else {
            return Ok(None);
        };
        let is_kept = ask(&["merge-base", "--is-ancestor", &known, "@{upstream}"])?.is_some();
        let shown = self.folder.display();
        if !is_kept {
            return Ok(Some(Failure::failed(format!(
                "{shown}: somebody has rewritten the history of the remote, so a package that was published can be gone or another one now. Nothing was pulled into the files. Find out why before you publish or build anything with it"
            ))));
        }
        if mine.is_empty() || theirs.is_empty() {
            return Ok(None);
        }
        Ok(Some(Failure::failed(format!(
            "{shown}: somebody else has published in the meantime, and these commits here were never pushed:\n{}\nThrow them away, and then publish these packages again. This deletes everything in the checkout that is not pushed:\n  {} reset --hard '@{{upstream}}'",
            visible_lines(&mine),
            self.command()
        ))))
    }

    pub fn owner(&self) -> Result<Owner, Failure> {
        Ok(Owner {
            prefix: self.prefix()?,
            names: self.names()?,
        })
    }

    /// The word before every name, with the `-` at its end.
    fn prefix(&self) -> Result<String, Failure> {
        let file = self.folder.join(PREFIX_FILE);
        let shown = file.display();
        let text = fs::read_to_string(&file).map_err(|e| {
            Failure::failed(format!(
                "cannot read {shown}: {e}. It has to hold the word that every package name in {REGISTRY} starts with, such as acme"
            ))
        })?;
        let word = text.trim();
        let word = word.strip_suffix('-').unwrap_or(word);
        let starts_well = word.starts_with(|c: char| c.is_ascii_lowercase());
        if !starts_well || word.ends_with('-') || !word.chars().all(is_small) {
            return Err(Failure::failed(format!(
                "{shown} has to hold one word of small letters, digits and -, such as acme"
            )));
        }
        Ok(format!("{word}-"))
    }

    /// Every package that is in the index, as [`plain`] writes it.
    fn names(&self) -> Result<Vec<String>, Failure> {
        let mut names = Vec::new();
        let index = self.folder.join("index");
        let mut open = vec![index.clone()];
        while let Some(folder) = open.pop() {
            let mut read = || {
                for entry in fs::read_dir(&folder)? {
                    let entry = entry?;
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if entry.file_type()?.is_dir() {
                        open.push(entry.path());
                    } else if folder != index && !name.starts_with('.') {
                        names.push(plain(&name));
                    }
                }
                Ok::<_, io::Error>(())
            };
            read()
                .map_err(|e| Failure::failed(format!("cannot read {}: {e}", folder.display())))?;
        }
        Ok(names)
    }

    /// Everybody who can push could put a link there, and writing would follow it out of the checkout.
    fn index_file(&self, name: &str) -> Result<PathBuf, Failure> {
        let file = self.folder.join(index_path(name));
        let mut parts = file.ancestors().take_while(|path| *path != self.folder);
        if let Some(link) = parts.find(|path| path.is_symlink()) {
            return Err(Failure::failed(format!(
                "{} is a link, which has no place in a registry. Find out who put it there, and take it out",
                link.display()
            )));
        }
        Ok(file)
    }

    /// Whether the index has this version. Names that no index can have are not there.
    pub fn lists(&self, name: &str, version: &str) -> Result<bool, Failure> {
        let name = name.to_lowercase();
        Ok(name.is_ascii() && !name.is_empty() && has_version(&self.lines(&name)?, version))
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// What the index says about a package. Empty if it does not have it.
    fn lines(&self, name: &str) -> Result<String, Failure> {
        let file = self.index_file(name)?;
        match fs::read_to_string(&file) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
            read => {
                read.map_err(|e| Failure::failed(format!("cannot read {}: {e}", file.display())))
            }
        }
    }

    fn has(&self, name: &str, version: &str) -> Result<bool, Failure> {
        let file = self.folder.join(format!("{name}-{version}.crate"));
        Ok(file.exists() || has_version(&self.lines(name)?, version))
    }

    /// Writes the package and its line, and makes one commit of them. Returns its short ID. If
    /// anything fails, both are gone again.
    fn add(&self, packed: &Packed) -> Result<String, Failure> {
        let (name, crate_file) = (packed.name.as_str(), packed.file.as_str());
        let before = self.lines(name)?;
        let head = self.need(&["rev-parse", "HEAD"], "cannot read its last commit")?;
        let index = index_path(name);
        let index_file = self.index_file(name)?;
        let was_there = index_file.exists();
        let package = self.folder.join(crate_file);
        let folders: Vec<_> = index_file
            .ancestors()
            .skip(1)
            .take_while(|f| !f.exists())
            .map(Path::to_owned)
            .collect();
        // Never replaces one, even if another `auris publish` was faster.
        let mut file = fs::File::create_new(&package)
            .map_err(|e| Failure::failed(format!("cannot create {}: {e}", package.display())))?;
        let mut lines = before.clone();
        if !lines.is_empty() && !lines.ends_with('\n') {
            lines.push('\n');
        }
        lines += &packed.line;
        lines.push('\n');
        let written = file.write_all(&packed.content).and_then(|()| {
            drop(file);
            fs::create_dir_all(index_file.parent().expect("it is in a folder"))?;
            fs::write(&index_file, lines)
        });
        let index = index.to_string_lossy().replace('\\', "/");
        let paths = [index.as_str(), crate_file];
        let committed = written
            .map_err(|e| Failure::failed(format!("cannot write to {}: {e}", self.folder.display())))
            .and_then(|()| {
                self.need(&["add", "--", paths[0], paths[1]], "cannot add the package")?;
                let message = format!("Add {name} {}", packed.version);
                self.need(
                    &["commit", "-q", "-m", &message, "--", paths[0], paths[1]],
                    "cannot make the commit",
                )
            });
        if let Err(failure) = committed {
            // Ctrl-C can end Git after it has made the commit.
            let _ = self.git(&["reset", "-q", "--soft", &head]);
            // A file that is not in the last commit makes git complain, which does not matter.
            let _ = self.git(&["reset", "-q", "--", paths[0], paths[1]]);
            let mut undone = fs::remove_file(&package);
            if !was_there {
                if index_file.exists() {
                    undone = undone.and(fs::remove_file(&index_file));
                }
            } else if self.lines(name).ok().as_ref() != Some(&before) {
                undone = undone.and(fs::write(&index_file, before));
            }
            for folder in folders.iter().filter(|f| f.exists()) {
                undone = undone.and(fs::remove_dir(folder));
            }
            let left = self.need(&["status", "--porcelain"], "cannot read its state");
            let undone = undone.map_err(|e| e.to_string()).and_then(|()| match left {
                Ok(left) if left.is_empty() => Ok(()),
                Ok(left) => Err(format!("these are left:\n{left}")),
                Err(failure) => Err(failure.message().to_owned()),
            });
            return Err(match undone {
                Ok(()) if stopped() => cancelled(),
                Ok(()) => failure.with_hint("The checkout is as it was before"),
                Err(e) => failure.with_hint(&format!(
                    "The checkout could not be cleaned up: {e}. `git status` there shows what is left"
                )),
            });
        }
        // The commit is there, so nothing may fail any more.
        let id = self.need(&["rev-parse", "--short", "HEAD"], "");
        Ok(id.unwrap_or_else(|_| "unknown".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADDRESS: &str = "sparse+https://packages.example.com/index/";

    fn registry() -> Registry {
        Registry {
            address: ADDRESS.into(),
            owner: Owner {
                prefix: "acme-".into(),
                names: vec!["odd-one".into(), "acme-bus".into()],
            },
        }
    }

    #[test]
    fn a_name_starts_with_the_prefix() {
        for (name, right) in [
            ("acme-pressure", true),
            ("acme-2", true),
            ("acme", false),
            ("acme-", false),
            ("acmepressure", false),
            ("pressure", false),
            ("auris-pressure", false),
            ("Acme-pressure", false),
            ("acme_pressure", false),
            ("acme-pressure_2", false),
        ] {
            assert_eq!(check_name(name, "acme-").is_empty(), right, "{name}");
        }
    }

    #[test]
    fn auris_device_is_the_one_name_of_auris_that_a_registry_has() {
        assert!(check_name("auris-device", "auris-").is_empty());
        assert_eq!(check_name("auris_device", "auris-").len(), 2);
        assert!(!check_name("auris-device", "acme-").is_empty());
        let mut registry = registry();
        registry.owner.names.push("auris-device".into());
        let found = |change: Value, registry: &Registry| {
            let package = json!({"dependencies": [dependency("auris-device", change)]});
            check_dependencies(&package, registry)
        };
        assert!(found(json!({"registry": ADDRESS}), &registry).is_empty());
        for change in [json!({}), json!({"registry": "https://example.com/index"})] {
            let said = found(change, &registry).concat();
            assert!(said.contains("has to come from auris-private"), "{said}");
        }
        registry.owner.names.pop();
        let said = found(json!({"registry": ADDRESS}), &registry).concat();
        assert!(said.contains("Publish it first"), "{said}");
    }

    #[test]
    fn a_newer_class_comes_with_its_first_version() {
        for (provides, right) in [
            (json!(["sensor.light.v1"]), true),
            (json!(["sensor.light.v2", "sensor.light.v1"]), true),
            (json!(["sensor.light.v2"]), false),
            (json!(["sensor.light.v2", "light.v1"]), false),
            (Value::Null, true),
        ] {
            let package = json!({"metadata": {"auris": {"provides": provides}}});
            assert_eq!(check_versions(&package).is_empty(), right, "{provides}");
        }
    }

    /// The names of all packages of Auris below this folder. One that is made for the registry is not part
    /// of Auris, and has to have a name that the registry takes.
    fn packages(folder: &Path, names: &mut Vec<String>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let file = path.file_name().unwrap().to_string_lossy().into_owned();
            // What Cargo and other tools make is not part of the repository.
            if path.is_dir() && !file.starts_with('.') && file != "target" && file != "node_modules"
            {
                packages(&path, names);
            } else if file == "Cargo.toml" {
                let manifest = fs::read_to_string(&path).unwrap();
                let manifest: toml_edit::DocumentMut = manifest.parse().unwrap();
                let Some(package) = manifest.get("package") else {
                    continue;
                };
                let name = package["name"].as_str().unwrap();
                let publish = package.get("publish").and_then(|p| p.as_array());
                // Auris itself publishes auris-device, and it stays a package of Auris.
                let registry =
                    publish.is_some_and(|p| p.iter().any(|r| r.as_str() == Some(REGISTRY)));
                if registry && name != device_crate::NAME {
                    assert_eq!(check_name(name, "auris-"), [""; 0]);
                } else {
                    names.push(name.to_owned());
                }
            }
        }
    }

    #[test]
    fn every_package_of_auris_is_in_the_list() {
        let mut names = Vec::new();
        packages(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
            &mut names,
        );
        names.sort();
        assert!(names.contains(&"auris-cli".into()), "{names:?}");
        assert_eq!(
            names, AURIS,
            "write the packages of this repository into AURIS, sorted"
        );
    }

    #[test]
    fn a_name_of_auris_itself_is_refused_with_and_without_its_prefix() {
        for (name, right) in [
            ("auris-pressure", true),
            ("auris-kernel-tools", true),
            ("auris-kernel", false),
            ("auris-auris", false),
            ("auris-auris-kernel", false),
            ("auris-example-esp32-hello", false),
            ("auris-radio-size-spike", false),
        ] {
            assert_eq!(check_name(name, "auris-").is_empty(), right, "{name}");
        }
        for name in AURIS {
            let bare = name.strip_prefix("auris-").unwrap_or(name);
            for name in [
                bare.to_owned(),
                format!("auris-{bare}"),
                bare.replace('-', "_"),
            ] {
                assert!(is_like_auris(&name), "{name}");
            }
        }
        // With another prefix, the same word is no name of Auris.
        assert!(check_name("acme-kernel", "acme-").is_empty());
    }

    #[test]
    fn a_name_of_the_owner_is_known_in_every_way_of_writing() {
        let owner = registry().owner;
        for name in ["acme-x", "acme_x", "Acme-X", "odd-one", "odd_one", "acme-"] {
            assert!(owner.owns(name), "{name}");
        }
        for name in ["acme", "acmex", "odd", "odd-one-more", "embedded-hal"] {
            assert!(!owner.owns(name), "{name}");
        }
    }

    #[test]
    fn what_a_screen_would_hide_becomes_visible() {
        assert_eq!(visible("src/é ü.rs"), "src/é ü.rs");
        assert_eq!(
            visible("a\nb\rc\u{1b}[8md\u{9b}e\u{202e}f\u{200b}"),
            "a\\u{a}b\\u{d}c\\u{1b}[8md\\u{9b}e\\u{202e}f\\u{200b}"
        );
    }

    #[test]
    fn a_package_is_where_cargo_looks_for_it() {
        for (name, path) in [
            ("a", "index/1/a"),
            ("ab", "index/2/ab"),
            ("abc", "index/3/a/abc"),
            ("abcd", "index/ab/cd/abcd"),
            ("acme-pressure", "index/ac/me/acme-pressure"),
        ] {
            assert_eq!(index_path(name), Path::new(path));
        }
    }

    #[test]
    fn a_version_is_there_once() {
        let lines = "{\"vers\":\"1.0.0\"}\n{\"vers\":\"1.1.0+a\",\"yanked\":true}\n";
        for (version, there) in [
            ("1.0.0", true),
            ("1.0.0+b", true),
            ("1.1.0", true),
            ("1.0.0-rc.1", false),
            ("1.0", false),
        ] {
            assert_eq!(has_version(lines, version), there, "{version}");
        }
    }

    fn dependency(name: &str, change: Value) -> Value {
        let mut all = json!({
            "name": name, "req": "^1", "kind": null, "rename": null, "optional": false,
            "uses_default_features": true, "features": [], "target": null, "registry": null,
            "source": "registry+https://github.com/rust-lang/crates.io-index",
        });
        for (key, value) in change.as_object().unwrap() {
            all[key] = value.clone();
        }
        all
    }

    #[test]
    fn the_index_line_translates_where_a_dependency_comes_from() {
        let packed = json!({
            "name": "acme-pressure", "version": "1.0.0", "links": null, "rust_version": "1.90",
            "features": {"default": ["a"], "a": ["dep:hal"], "b": ["hal?/x"]},
            "dependencies": [
                dependency("embedded-hal", json!({"rename": "hal", "optional": true})),
                dependency("acme-bus", json!({"registry": ADDRESS, "features": ["fast"]})),
                dependency("other", json!({
                    "registry": "https://example.com/index", "kind": "dev",
                    "target": "cfg(unix)", "uses_default_features": false,
                })),
            ],
        });
        let line = index_line(&packed, ADDRESS, "00ff");
        assert!(!line.contains('\n'));
        let dep = |name: &str, change: Value| {
            let mut all = json!({
                "name": name, "req": "^1", "features": [], "optional": false,
                "default_features": true, "target": null, "kind": "normal", "registry": null,
                "package": null,
            });
            for (key, value) in change.as_object().unwrap() {
                all[key] = value.clone();
            }
            all
        };
        assert_eq!(
            serde_json::from_str::<Value>(&line).unwrap(),
            json!({
                "name": "acme-pressure", "vers": "1.0.0", "cksum": "00ff", "yanked": false,
                "links": null, "rust_version": "1.90", "v": 2,
                "features": {"default": ["a"]},
                "features2": {"a": ["dep:hal"], "b": ["hal?/x"]},
                "deps": [
                    dep("hal", json!({
                        "package": "embedded-hal", "optional": true, "registry": CRATES_IO,
                    })),
                    dep("acme-bus", json!({"features": ["fast"]})),
                    dep("other", json!({
                        "registry": "https://example.com/index", "kind": "dev",
                        "target": "cfg(unix)", "default_features": false,
                    })),
                ],
            })
        );
    }

    #[test]
    fn dependencies_are_refused_by_where_they_come_from() {
        let path = json!({"source": null, "path": "/x"});
        let git = json!({"source": "git+https://example.com/x"});
        let with = |base: &Value, change: Value| {
            let mut all = base.clone();
            for (key, value) in change.as_object().unwrap() {
                all[key] = value.clone();
            }
            all
        };
        for (name, change, expected) in [
            ("embedded-hal", json!({}), ""),
            ("acme-bus", json!({"registry": ADDRESS}), ""),
            ("acme_bus", json!({"registry": ADDRESS}), ""),
            ("acme-new", json!({"registry": ADDRESS}), "Publish it first"),
            ("acme-bus", json!({}), "its name belongs there"),
            ("acme_bus", json!({"kind": "dev"}), "its name belongs there"),
            (
                "odd_one",
                json!({"kind": "build"}),
                "its name belongs there",
            ),
            (
                "acme-bus",
                json!({"registry": "https://example.com/index"}),
                "its name belongs there",
            ),
            // Auris itself is in no registry, and a common word is not Auris.
            ("auris", json!({}), "belongs to Auris itself"),
            ("auris_kernel", path.clone(), "belongs to Auris itself"),
            ("auris-kernel", git.clone(), "belongs to Auris itself"),
            ("kernel", json!({}), ""),
            ("x", git.clone(), "comes from Git"),
            ("x", with(&git, json!({"kind": "dev"})), "comes from Git"),
            ("x", with(&git, json!({"kind": "dev", "req": "*"})), ""),
            ("x", path.clone(), "comes from a folder"),
            ("x", with(&path, json!({"req": "*"})), "comes from a folder"),
            (
                "x",
                with(&path, json!({"kind": "dev"})),
                "comes from a folder",
            ),
            ("x", with(&path, json!({"kind": "dev", "req": "*"})), ""),
            ("acme-bus", with(&path, json!({"registry": ADDRESS})), ""),
            (
                "acme-bus",
                with(&path, json!({"registry": ADDRESS, "req": "*"})),
                "comes from a folder",
            ),
        ] {
            let package = json!({"dependencies": [dependency(name, change.clone())]});
            let found = check_dependencies(&package, &registry());
            assert_eq!(found.is_empty(), expected.is_empty(), "{name} {change}");
            assert!(found.join("").contains(expected), "{found:?}");
        }
    }
}
