//! `auris publish`: puts a package into the checkout of a private registry, which is a Git
//! repository of plain files that Cargo reads as they are. It never pushes. The format and the
//! reasons are in proposals/private-registry.md. `auris add` takes what it knows about the registry
//! from here.

use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use auris_board::{Problem, Refused};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::{
    commands::Options,
    doctor::new_folder,
    output::{Failure, array, object, print_error, string},
    project, prompt, toolchain, ui,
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
pub const CHECKOUT_HELP: &str =
    concat!("the checkout of the registry. Without it, ~/", checkout!());
/// The file in the checkout that holds the word before every package name.
const PREFIX_FILE: &str = "prefix";
/// How an index names crates.io. `cargo metadata` writes null for it, but in an index null means
/// the registry that the index belongs to.
const CRATES_IO: &str = "https://github.com/rust-lang/crates.io-index";
/// Cargo packs this file only if the package is in Git.
const FROM_GIT: &str = ".cargo_vcs_info.json";
/// Every package of the repository of Auris itself. Names in a registry can start with `auris-` too,
/// so this list keeps the two apart. A test compares it with the repository.
#[rustfmt::skip]
const AURIS: &[&str] = &[
    "auris", "auris-adc-voltage", "auris-async", "auris-bluetooth", "auris-board", "auris-boot",
    "auris-bootloader-esp32", "auris-c", "auris-chip-esp32", "auris-cli", "auris-crash",
    "auris-gpio-button", "auris-gpio-led", "auris-kernel", "auris-kernel-esp32", "auris-macros",
    "auris-mock-indicator", "auris-ota", "auris-ota-link", "auris-pack", "auris-power",
    "auris-radio-esp32", "auris-runtime-esp32", "auris-sht3x", "auris-signature",
    "auris-start-esp32", "auris-storage", "auris-supervisor", "auris-vl53l0x",
    "example-esp32-async-test", "example-esp32-bare-start", "example-esp32-bench",
    "example-esp32-benchmark", "example-esp32-bluetooth", "example-esp32-board-test",
    "example-esp32-bus-test", "example-esp32-buttons", "example-esp32-c-driver-test",
    "example-esp32-callback-test", "example-esp32-chip-test", "example-esp32-crash-test",
    "example-esp32-flash-test", "example-esp32-hello", "example-esp32-kernel-test",
    "example-esp32-onboard", "example-esp32-ota-test", "example-esp32-power",
    "example-esp32-radio-start", "example-esp32-signature-test", "example-esp32-start-test",
    "example-esp32-storage-test", "example-esp32-stress-test", "example-esp32-supervisor-test",
    "example-esp32-trial-test", "example-esp32-update-test", "radio-size-spike",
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
    let work = new_folder(&env::temp_dir(), "publish")?;
    let added = publish(folder, &checkout, &work);
    let _ = fs::remove_dir_all(&work);
    let added = added?;

    let push = format!(
        "git -C {} push",
        ui::quoted(&checkout.folder.display().to_string())
    );
    if json {
        return Ok(object(&[
            ("ok", "true".into()),
            ("name", string(&added.name)),
            ("version", string(&added.version)),
            ("registry", string(REGISTRY)),
            ("checkout", string(&checkout.folder.display().to_string())),
            ("file", string(&added.file)),
            ("bytes", added.bytes.to_string()),
            ("sha256", string(&added.sha256)),
            ("commit", string(&added.commit)),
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
        added.bytes,
        added.sha256,
        added.commit,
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
    Ok(match options.value("--checkout") {
        Some(folder) => here.join(folder),
        None => toolchain::home()?.join(checkout!()),
    })
}

/// What was added to the checkout.
struct Added {
    name: String,
    version: String,
    /// The package in the checkout.
    file: String,
    bytes: usize,
    sha256: String,
    commit: String,
    /// What is in the package.
    files: Vec<String>,
}

/// `work` is an empty folder. The checkout stays as it is until all checks have passed.
fn publish(folder: &Path, checkout: &Checkout, work: &Path) -> Result<Added, Failure> {
    // In a folder of its own, so that a `.cargo` folder beside the package has no say.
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
        // Then Cargo stumbled over the same.
        Err(_) if !(texts.is_empty() && problems.is_empty()) => Vec::new(),
        Err(said) => {
            print_error(said.trim_end());
            return Err(cannot_pack(name));
        }
    };
    if !files.is_empty() {
        texts.extend(check_files(&files));
    }
    problems.extend(texts.into_iter().map(|text| problem(&file, text)));
    refuse(problems)?;

    // Outside the package, so that nothing there changes and no workspace is above the copy.
    let out = work.join("target");
    let mut cargo = toolchain::cargo();
    cargo.current_dir(folder).stdout(Stdio::null());
    cargo.args(["package", "--package", name]);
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

    ui::step(3, 3, "the index");
    let crate_file = format!("{name}-{version}.crate");
    let from = out.join("package").join(&crate_file);
    let bytes = fs::read(&from)
        .map_err(|e| Failure::failed(format!("cannot read {}: {e}", from.display())))?;
    let sha256: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let line = index_line(&packed, &registry.address, &sha256);
    let commit = checkout.add(name, version, &crate_file, &bytes, &line)?;
    Ok(Added {
        name: name.into(),
        version: version.into(),
        file: crate_file,
        bytes: bytes.len(),
        sha256,
        commit,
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
        "Cargo cannot pack {name}. Its message is above. The registry was not changed. Commit all changes first, because `auris publish` has no --allow-dirty"
    ))
}

pub fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

pub fn list<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value[key].as_array().into_iter().flatten()
}

/// Lets Cargo put everything that it makes into this folder.
fn in_folder(cargo: &mut Command, out: &Path) {
    cargo.arg("--target-dir").arg(out);
    cargo.env("CARGO_BUILD_BUILD_DIR", out);
}

/// What Cargo knows about the package with this Cargo.toml, without what it depends on.
fn metadata(folder: &Path, manifest: &Path) -> Result<Value, Failure> {
    let mut cargo = toolchain::cargo();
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
    let output = toolchain::cargo()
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
        .current_dir(folder)
        // Uncommitted changes are refused later, by the real run.
        .args(["package", "--list", "--allow-dirty", "--package", name])
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let files = String::from_utf8_lossy(&output.stdout).into_owned();
    Ok(files.lines().map(str::to_owned).collect())
}

/// Whether the build script of the packed copy links C code or a finished library. Cargo has built
/// the copy already, so it only has to say again what it did.
fn links_c(copy: &Path, packed: &Value, out: &Path) -> Result<bool, Failure> {
    let has_script =
        list(packed, "targets").any(|t| list(t, "kind").any(|kind| kind == "custom-build"));
    if !has_script {
        return Ok(false);
    }
    let mut cargo = toolchain::cargo();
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
    read.err().into_iter().collect()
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
    if is_like_auris(name) {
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
        if is_auris(name) {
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

fn check_files(files: &[String]) -> Vec<String> {
    let mut found = Vec::new();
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
            "there is no checkout of {REGISTRY} in {}. Clone the repository of the registry there, or name its folder with --checkout",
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
                "{shown} has changes that are not committed. Commit them or take them back first:\n{changes}"
            )));
        }
        Ok(checkout)
    }

    fn git(&self, args: &[&str]) -> Result<Output, Failure> {
        let mut command = Command::new("git");
        command.arg("-C").arg(&self.folder).args(args);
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
        let _busy = ui::Busy::new("Pulling the checkout");
        // Stops if somebody rewrote the history, or if a commit here was never pushed.
        self.need(&["pull", "--ff-only"], "cannot pull with --ff-only")?;
        Ok(true)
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

    /// What the index says about a package. Empty if it does not have it.
    fn lines(&self, name: &str) -> Result<String, Failure> {
        let file = self.folder.join(index_path(name));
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
    fn add(
        &self,
        name: &str,
        version: &str,
        crate_file: &str,
        bytes: &[u8],
        line: &str,
    ) -> Result<String, Failure> {
        let before = self.lines(name)?;
        let index = index_path(name);
        let index_file = self.folder.join(&index);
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
        lines += line;
        lines.push('\n');
        let written = file.write_all(bytes).and_then(|()| {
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
                let message = format!("Add {name} {version}");
                self.need(
                    &["commit", "-q", "-m", &message, "--", paths[0], paths[1]],
                    "cannot make the commit",
                )
            });
        if let Err(failure) = committed {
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
            return Err(match undone {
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
                names: vec!["odd-one".into()],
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

    /// The names of all packages below this folder.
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
                let name = manifest
                    .get("package")
                    .and_then(|p| p.get("name")?.as_str());
                names.extend(name.map(str::to_owned));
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
