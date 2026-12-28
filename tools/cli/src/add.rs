//! `auris add`: adds a package to the project, but looks first in a copy of the project what comes
//! along with it, and which packages run code on this computer when they are built. Cargo runs
//! nothing of a package while it only adds and lists it. The reasons are in
//! proposals/private-registry.md.

use std::{
    collections::HashSet,
    env, fs, io,
    path::{Path, PathBuf},
};

use auris_board::{Kind, Part};
use serde_json::Value;
use toml_edit::{DocumentMut, Item, Table, TableLike, value};

use crate::{
    build,
    commands::Options,
    doctor::new_folder,
    output::{Failure, array, object, print_error, string},
    packages::Packages,
    project::{self, Project},
    prompt,
    publish::{self, Checkout, Owner, REGISTRY, list, plain, text},
    toolchain, ui,
};

const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";
const MANIFEST: &str = "Cargo.toml";
const LOCKFILE: &str = "Cargo.lock";
const ALLOW: &str = "--allow-build-scripts";
/// These go on to Cargo as they are.
const FOR_CARGO: [&str; 4] = ["--git", "--tag", "--rev", "--features"];

/// Returns what to print.
pub fn run(options: &Options, json: bool) -> Result<String, Failure> {
    let word = options.word.as_deref().ok_or_else(|| {
        Failure::usage("the package is missing, such as `auris add acme-pressure`")
    })?;
    let name = check_word(word)?;
    let here = project::here()?;
    let request = Request {
        name,
        args: cargo_arguments(word, options, &here)?,
        private: is_private(options),
    };
    let project = project::find(&here)?;
    let checkout = publish::checkout_folder(options, &here)?;
    // Without a checkout, packages from elsewhere can still be added.
    let needs_checkout = request.private || options.has("--checkout");
    let owner = match Checkout::find(checkout) {
        Ok(checkout) => Some(checkout.owner()?),
        Err(failure) if needs_checkout => return Err(failure),
        Err(_) => {
            if !json {
                print_error(&format!(
                    "There is no checkout of {REGISTRY}, so no name was compared with it."
                ));
            }
            None
        }
    };
    toolchain::check_compiler()?;
    let work = new_folder(&env::temp_dir(), "add")?;
    let done = add(&project, &request, owner.as_ref(), options, json, &work);
    let _ = fs::remove_dir_all(&work);
    done
}

/// What the person asked for.
struct Request<'a> {
    /// Without a version.
    name: &'a str,
    /// For `cargo add`.
    args: Vec<String>,
    private: bool,
}

/// The name in `name` or `name@version`.
fn check_word(word: &str) -> Result<&str, Failure> {
    let (name, version) = word.split_once('@').unwrap_or((word, "*"));
    let is_name = |c: char| c.is_ascii_alphanumeric() || "-_".contains(c);
    if name.is_empty() || version.is_empty() || !name.chars().all(is_name) {
        return Err(Failure::usage(format!(
            "{word} is no package name. Write a name, or a name with a version, such as acme-pressure@1.2. A Git address goes behind --git, and a folder behind --path"
        )));
    }
    Ok(name)
}

fn is_private(options: &Options) -> bool {
    let elsewhere = ["--git", "--path"].iter().any(|name| options.has(name));
    !elsewhere
        && options
            .value("--registry")
            .is_none_or(|name| name == REGISTRY)
}

fn cargo_arguments(word: &str, options: &Options, here: &Path) -> Result<Vec<String>, Failure> {
    let places = ["--registry", "--git", "--path"];
    let given: Vec<_> = places.into_iter().filter(|p| options.has(p)).collect();
    if let [first, second, ..] = given[..] {
        return Err(Failure::usage(format!(
            "{first} and {second} do not go together. A package comes from one place"
        )));
    }
    for name in ["--tag", "--rev"] {
        if options.has(name) && !options.has("--git") {
            return Err(Failure::usage(format!("{name} needs --git as well")));
        }
    }
    let mut args = vec![word.to_owned()];
    let mut add = |name: &str, value: &str| args.extend([name.to_owned(), value.to_owned()]);
    if given.is_empty() {
        add("--registry", REGISTRY);
    }
    if let Some(name) = options.value("--registry") {
        add("--registry", name);
    }
    if let Some(folder) = options.value("--path") {
        // The copy of the project is in another folder. Cargo itself writes a short path.
        let full = std::path::absolute(here.join(folder))
            .map_err(|e| Failure::usage(format!("cannot open --path {folder}: {e}")))?;
        let full = full.to_str().ok_or_else(|| {
            Failure::usage(format!("the path of {folder} is not valid UTF-8 text"))
        })?;
        add("--path", full);
    }
    for name in FOR_CARGO {
        if let Some(value) = options.value(name) {
            add(name, value);
        }
    }
    if options.has("--no-default-features") {
        args.push("--no-default-features".into());
    }
    Ok(args)
}

/// `work` is an empty folder. The project changes only after everything was shown and allowed.
fn add(
    project: &Project,
    request: &Request,
    owner: Option<&Owner>,
    options: &Options,
    json: bool,
    work: &Path,
) -> Result<String, Failure> {
    let folder = &project.folder;
    let address = match publish::address(work, folder)? {
        Err(failure) if request.private => return Err(failure),
        address => address.ok(),
    };
    // Otherwise a project of somebody else could show its own packages under this name.
    if let (Some(address), Ok(own)) = (&address, publish::address(work, work)?)
        && *address != own
    {
        return Err(Failure::failed(format!(
            "the settings for Cargo in this project give {REGISTRY} the address {address}, but yours is {own}. Nothing was added. Look at .cargo/config.toml in the project"
        )));
    }
    let before = Files::read(folder)?;
    let copy = Copy::new(folder, &before, work)?;

    ui::step(1, 2, "what comes along, in a copy of the project");
    let known = metadata(folder, &copy.manifest)?;
    let known: HashSet<_> = list(&known, "packages").map(|p| text(p, "id")).collect();
    let manifest = read(&copy.manifest)?;
    let unchanged = "The project was not changed";
    cargo_add(folder, &copy.manifest, request).map_err(|f| f.with_hint(unchanged))?;
    let all = metadata(folder, &copy.manifest)?;
    let found = Found::new(&all, &known, request.name, address)?;
    if read(&copy.manifest)? == manifest {
        let text = format!(
            "{} is in {MANIFEST} already, just like this. Nothing was changed",
            label(found.wanted)
        );
        return Ok(if json {
            object(&found.fields(false))
        } else {
            text
        });
    }
    let fields = || found.fields(false).split_off(1);
    let manifest_of_project = folder.join(MANIFEST).display().to_string();
    let names = check_names(&found, owner);
    let names = names.into_iter();
    publish::refuse(
        names
            .map(|text| publish::problem(&manifest_of_project, text))
            .collect(),
    )?;
    check_metadata(&all, &copy.manifest, &manifest_of_project, project)?;

    if !json {
        print_error(&found.text(project)?);
    }
    if !options.has(ALLOW) {
        if prompt::allowed() {
            ask(&found)?;
        } else if found.runs_code().next().is_some() {
            let message = format!(
                "nothing was added, because packages run code on this computer when they are built. Look at them first. {ALLOW} adds them without a question"
            );
            return Err(Failure::usage(message).with_fields(fields()));
        }
    }

    ui::step(2, 2, "the project");
    if Files::read(folder)? != before {
        return Err(Failure::failed(format!(
            "{MANIFEST} or {LOCKFILE} was changed in the meantime, by an editor or another program. Nothing was added. Run it again"
        )));
    }
    let done = cargo_add(folder, &folder.join(MANIFEST), request)
        .and_then(|()| check_lock(folder, &before, &copy));
    if let Err(failure) = done {
        return Err(match before.put_back(folder) {
            Ok(()) => failure.with_hint(&format!("{MANIFEST} and {LOCKFILE} are as before")),
            Err(e) => failure.with_hint(&format!(
                "{MANIFEST} and {LOCKFILE} could not be put back: {e}. Look at both"
            )),
        });
    }
    if json {
        return Ok(object(&found.fields(true)));
    }
    let text = format!(
        "Added {} to {}\n  from     {}\n  changed  {MANIFEST} and {LOCKFILE}",
        label(found.wanted),
        project::name(folder),
        found.origin(found.wanted),
    );
    Ok(format!(
        "{}\n\nNext: {}",
        ui::result(&text),
        ui::command(&["build"])
    ))
}

fn ask(found: &Found) -> Result<(), Failure> {
    let runs_code = found.runs_code().next().is_some();
    let yes = if runs_code {
        "change the project. The next build runs this code"
    } else {
        "change Cargo.toml and Cargo.lock"
    };
    let answers = [
        (true, "Yes".into(), yes.into()),
        (false, "No".into(), "change nothing".into()),
    ];
    if prompt::select("Add it?", &answers, Some(!runs_code))? {
        return Ok(());
    }
    Err(Failure::failed("nothing was added"))
}

fn read(file: &Path) -> Result<String, Failure> {
    fs::read_to_string(file)
        .map_err(|e| Failure::failed(format!("cannot read {}: {e}", file.display())))
}

/// The two files that Cargo changes, as they were.
#[derive(PartialEq)]
struct Files {
    manifest: String,
    /// A project does not have to have one.
    lock: Option<String>,
}

impl Files {
    fn read(folder: &Path) -> Result<Self, Failure> {
        let lock = folder.join(LOCKFILE);
        Ok(Self {
            manifest: read(&folder.join(MANIFEST))?,
            lock: match fs::read_to_string(&lock) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                _ => Some(read(&lock)?),
            },
        })
    }

    fn put_back(&self, folder: &Path) -> io::Result<()> {
        // Cargo.toml last, because editors look at it, and then find the right Cargo.lock.
        let lock = folder.join(LOCKFILE);
        match &self.lock {
            Some(text) => fs::write(&lock, text)?,
            None if lock.exists() => fs::remove_file(&lock)?,
            None => {}
        }
        fs::write(folder.join(MANIFEST), &self.manifest)
    }
}

/// A copy of the project in another folder, where no editor builds anything. It has only what
/// Cargo needs to choose packages.
struct Copy {
    manifest: PathBuf,
    /// The project has other packages in its workspace, which the copy leaves out.
    has_members: bool,
}

impl Copy {
    fn new(project: &Path, files: &Files, work: &Path) -> Result<Self, Failure> {
        check_workspace(project)?;
        let shown = project.join(MANIFEST);
        let mut manifest: DocumentMut = files
            .manifest
            .parse()
            .map_err(|e| Failure::failed(format!("cannot read {}: {e}", shown.display())))?;
        let has_members = change_for_copy(&mut manifest, project);
        let folder = work.join("project");
        let write = || {
            fs::create_dir(&folder)?;
            fs::write(folder.join("lib.rs"), "")?;
            fs::write(folder.join(MANIFEST), toml(&manifest))?;
            match &files.lock {
                Some(lock) => fs::write(folder.join(LOCKFILE), lock),
                None => Ok(()),
            }
        };
        write()
            .map_err(|e| Failure::failed(format!("cannot write to {}: {e}", folder.display())))?;
        Ok(Self {
            manifest: folder.join(MANIFEST),
            has_members,
        })
    }
}

/// Leaves out the code of the project and its settings for the compiler, and writes paths in full.
/// Returns whether the workspace has other packages.
fn change_for_copy(manifest: &mut DocumentMut, project: &Path) -> bool {
    for name in ["bin", "example", "test", "bench", "profile"] {
        manifest.remove(name);
    }
    if let Some(package) = manifest
        .get_mut("package")
        .and_then(Item::as_table_like_mut)
    {
        for name in ["build", "links", "default-run"] {
            package.remove(name);
        }
    }
    let mut library = Table::new();
    library["path"] = value("lib.rs");
    manifest["lib"] = Item::Table(library);

    let tables = manifest.as_table_mut();
    dependencies_in_full(tables, project);
    if let Some(targets) = tables.get_mut("target").and_then(Item::as_table_like_mut) {
        for (_, target) in targets.iter_mut() {
            if let Some(target) = target.as_table_like_mut() {
                dependencies_in_full(target, project);
            }
        }
    }
    if let Some(sources) = tables.get_mut("patch").and_then(Item::as_table_like_mut) {
        for (_, source) in sources.iter_mut() {
            paths_in_full(source, project);
        }
    }
    let workspace = tables
        .entry("workspace")
        .or_insert(Item::Table(Table::new()));
    let Some(workspace) = workspace.as_table_like_mut() else {
        return false;
    };
    for name in ["default-members", "exclude"] {
        workspace.remove(name);
    }
    if let Some(dependencies) = workspace.get_mut("dependencies") {
        paths_in_full(dependencies, project);
    }
    workspace.remove("members").is_some()
}

fn dependencies_in_full(table: &mut dyn TableLike, project: &Path) {
    for name in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(dependencies) = table.get_mut(name) {
            paths_in_full(dependencies, project);
        }
    }
}

/// `dependencies` has a name and where it comes from in each line.
fn paths_in_full(dependencies: &mut Item, project: &Path) {
    let Some(dependencies) = dependencies.as_table_like_mut() else {
        return;
    };
    for (_, dependency) in dependencies.iter_mut() {
        let path = dependency
            .as_table_like_mut()
            .and_then(|dependency| dependency.get_mut("path"));
        if let Some(path) = path
            && let Some(old) = path.as_str()
        {
            *path = value(project.join(old).to_string_lossy().into_owned());
        }
    }
}

/// Writes a Cargo.toml in the plainest way: a table for each part, and one line for each entry.
/// toml_edit could do it too, but only with one more package.
fn toml(manifest: &DocumentMut) -> String {
    let (parts, values): (Vec<_>, Vec<_>) = manifest.iter().partition(|(_, item)| item.is_table());
    let line = |(key, item): (&str, &Item)| format!("{} = {}\n", string(key), in_line(item));
    // What stands below a table belongs to it.
    let mut out: String = values.into_iter().map(line).collect();
    for (name, part) in parts {
        out += &format!("[{}]\n", string(name));
        let entries = part.as_table_like().into_iter().flat_map(TableLike::iter);
        out.extend(entries.map(line));
    }
    out
}

fn in_line(item: &Item) -> String {
    if let Some(table) = item.as_table_like() {
        let entries: Vec<_> = table
            .iter()
            .map(|(key, item)| format!("{} = {}", string(key), in_line(item)))
            .collect();
        return format!("{{ {} }}", entries.join(", "));
    }
    if let Some(tables) = item.as_array_of_tables() {
        return array(tables.iter().map(|t| in_line(&Item::Table(t.clone()))));
    }
    match item.as_value() {
        Some(toml_edit::Value::String(text)) => string(text.value()),
        Some(toml_edit::Value::Integer(number)) => number.value().to_string(),
        // Such as 1.0, inf or nan.
        Some(toml_edit::Value::Float(number)) => format!("{:?}", number.value()).to_lowercase(),
        Some(toml_edit::Value::Boolean(is)) => is.value().to_string(),
        Some(toml_edit::Value::Datetime(time)) => time.value().to_string(),
        Some(toml_edit::Value::Array(values)) => {
            array(values.iter().map(|v| in_line(&Item::Value(v.clone()))))
        }
        Some(toml_edit::Value::InlineTable(_)) | None => String::new(),
    }
}

/// The copy needs everything that the Cargo.toml of the workspace says, so this has to be the one.
fn check_workspace(project: &Path) -> Result<(), Failure> {
    let mut cargo = toolchain::cargo();
    cargo
        .current_dir(project)
        .stderr(std::process::Stdio::inherit());
    cargo.args(["locate-project", "--workspace", "--message-format=plain"]);
    let output = cargo
        .output()
        .map_err(|e| toolchain::no_start("rustup", &e))?;
    if !output.status.success() {
        return Err(cannot_read(project));
    }
    let root = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let real = |path: &Path| path.canonicalize().ok();
    if real(Path::new(&root)) == real(&project.join(MANIFEST)) {
        return Ok(());
    }
    Err(Failure::failed(format!(
        "the project belongs to the Cargo workspace of {root}. `auris add` only works if the project has its own [workspace], as after `auris new`"
    )))
}

fn cannot_read(project: &Path) -> Failure {
    Failure::failed(format!(
        "Cargo cannot read the project in {}. Its message is above. Nothing was changed",
        project.display()
    ))
}

/// Runs in the folder of the project, so that its settings for Cargo count for the copy too.
fn cargo_add(project: &Path, manifest: &Path, request: &Request) -> Result<(), Failure> {
    let mut cargo = toolchain::cargo();
    cargo.current_dir(project).args(["add", "--quiet"]);
    cargo.arg("--manifest-path").arg(manifest);
    let status = cargo
        .args(&request.args)
        .status()
        .map_err(|e| toolchain::no_start("rustup", &e))?;
    if status.success() {
        return Ok(());
    }
    let hint = if request.private {
        format!(
            ". It was looked for in {REGISTRY}. If it is new there, pull the checkout first. For one from crates.io, add --registry crates-io"
        )
    } else {
        String::new()
    };
    Err(Failure::failed(format!(
        "Cargo cannot add {}. Its message is above{hint}",
        request.name
    )))
}

/// Everything that a build for the ESP32 on this computer can need. This downloads packages, but
/// runs nothing of them.
fn metadata(project: &Path, manifest: &Path) -> Result<Value, Failure> {
    let mut cargo = toolchain::cargo();
    let output = cargo
        .current_dir(project)
        .arg("-vV")
        .output()
        .map_err(|e| toolchain::no_start("rustup", &e))?;
    let version = String::from_utf8_lossy(&output.stdout).into_owned();
    let host = version.lines().find_map(|line| line.strip_prefix("host: "));
    let mut cargo = toolchain::cargo();
    cargo
        .current_dir(project)
        .args(["metadata", "--quiet", "--format-version=1"]);
    cargo.arg("--manifest-path").arg(manifest);
    // Build scripts and macros need the packages for this computer. Without its name, Cargo lists
    // the packages for all systems, which is too much, but never too little.
    if let Some(host) = host {
        cargo.args(["--filter-platform", toolchain::TRIPLE]);
        cargo.args(["--filter-platform", host]);
    }
    let output = cargo
        .stderr(std::process::Stdio::inherit())
        .output()
        .map_err(|e| toolchain::no_start("rustup", &e))?;
    if !output.status.success() {
        return Err(cannot_read(project));
    }
    toolchain::parse_metadata(&output.stdout)
}

fn label(package: &Value) -> String {
    format!("{} {}", text(package, "name"), text(package, "version"))
}

/// What of a package runs on this computer when Cargo builds it.
fn code_of(package: &Value) -> Option<&'static str> {
    let has = |wanted: &str| {
        list(package, "targets").any(|target| list(target, "kind").any(|kind| kind == wanted))
    };
    match (has("custom-build"), has("proc-macro")) {
        (true, true) => Some("a build script and macros"),
        (true, false) => Some("a build script"),
        (false, true) => Some("macros"),
        (false, false) => None,
    }
}

/// The package that was asked for, and what else is new in the copy of the project.
struct Found<'a> {
    wanted: &'a Value,
    /// Without `wanted`.
    others: Vec<&'a Value>,
    /// Of the private registry, if Cargo knows it.
    address: Option<String>,
}

impl<'a> Found<'a> {
    fn new(
        metadata: &'a Value,
        known: &HashSet<&str>,
        name: &str,
        address: Option<String>,
    ) -> Result<Self, Failure> {
        let root = text(&metadata["resolve"], "root");
        let by_id = |id: &str| list(metadata, "packages").find(|p| text(p, "id") == id);
        let is_wanted = |p: &&Value| plain(text(p, "name")) == plain(name);
        let node = list(&metadata["resolve"], "nodes").find(|n| text(n, "id") == root);
        let direct: Vec<_> = node
            .into_iter()
            .flat_map(|node| list(node, "deps"))
            .filter_map(|d| by_id(text(d, "pkg")))
            .filter(is_wanted)
            .collect();
        // One name can be there twice, in two versions.
        let new = direct.iter().find(|p| !known.contains(text(p, "id")));
        let wanted = new.or(direct.first()).copied().ok_or_else(|| {
            Failure::failed(format!(
                "Cargo does not use {name}, although it is in {MANIFEST}. It may be optional there. Nothing was changed"
            ))
        })?;
        let others = list(metadata, "packages").filter(|p| {
            let id = text(p, "id");
            id != text(wanted, "id") && !known.contains(id)
        });
        Ok(Self {
            wanted,
            others: others.collect(),
            address,
        })
    }

    fn all(&self) -> impl Iterator<Item = &'a Value> {
        [self.wanted].into_iter().chain(self.others.iter().copied())
    }

    fn runs_code(&self) -> impl Iterator<Item = (&'a Value, &'static str)> {
        self.all().filter_map(|p| Some((p, code_of(p)?)))
    }

    /// Where a package comes from, for people.
    fn origin(&self, package: &Value) -> String {
        match package["source"].as_str() {
            None => {
                let folder = Path::new(text(package, "manifest_path")).parent();
                format!("the folder {}", folder.unwrap_or(Path::new("")).display())
            }
            Some(CRATES_IO) => "crates.io".into(),
            Some(source) if self.is_private(source) => REGISTRY.into(),
            Some(source) => match source.strip_prefix("git+") {
                Some(address) => format!("Git, {address}"),
                None => source.into(),
            },
        }
    }

    /// Cargo writes `registry+` before the address of a registry with a Git index.
    fn is_private(&self, source: &str) -> bool {
        self.address.as_deref().is_some_and(|address| {
            source == address || source.strip_prefix("registry+") == Some(address)
        })
    }

    fn text(&self, project: &Project) -> Result<String, Failure> {
        let mut lines = vec![
            format!("{}, from {}", label(self.wanted), self.origin(self.wanted)),
            format!("  {}", describe(self.wanted, project)?),
        ];
        let others = self
            .others
            .iter()
            .map(|p| format!("{}, from {}", label(p), self.origin(p)));
        lines.push(titled("Also new", others));
        let code = self
            .runs_code()
            .map(|(p, what)| format!("{}, with {what}", label(p)));
        lines.push(titled("Runs code on this computer when it is built", code));
        let with_c = self
            .all()
            .filter(|p| p["metadata"]["auris"]["c_code"] == true)
            .map(label);
        let with_c: Vec<_> = with_c.collect();
        if !with_c.is_empty() {
            lines.push(titled(
                "Contains C code, which shares the memory of the firmware and can corrupt it",
                with_c.into_iter(),
            ));
        }
        Ok(lines.join("\n"))
    }

    fn fields(&self, added: bool) -> Vec<(&'static str, String)> {
        let row = |package: &Value| {
            vec![
                ("name", string(text(package, "name"))),
                ("version", string(text(package, "version"))),
                ("from", string(&self.origin(package))),
            ]
        };
        let code = self.runs_code().map(|(package, what)| {
            let mut row = row(package);
            row.push(("what", string(what)));
            object(&row)
        });
        let mut fields = vec![("ok", "true".into())];
        fields.extend(row(self.wanted));
        fields.extend([
            ("added", added.to_string()),
            (
                "also_new",
                array(self.others.iter().map(|p| object(&row(p)))),
            ),
            ("runs_code", array(code)),
        ]);
        fields
    }
}

/// One line if there is nothing or one thing, and otherwise one for each.
fn titled(title: &str, rows: impl Iterator<Item = String>) -> String {
    let rows: Vec<_> = rows.collect();
    match &rows[..] {
        [] => format!("  {title}: nothing"),
        [one] => format!("  {title}: {one}"),
        rows => format!("  {title}:\n    {}", rows.join("\n    ")),
    }
}

/// What the metadata of a package says. The checks have passed, so it fits the project.
fn describe(package: &Value, project: &Project) -> Result<String, Failure> {
    if package["metadata"]["auris"].is_null() {
        return Ok(
            "It has no metadata for Auris, so nothing says whether it fits the project".into(),
        );
    }
    let file = text(package, "manifest_path");
    let read = auris_board::Package::read(file, read(Path::new(file))?);
    let read = match read {
        Ok(read) => read,
        Err(problem) => {
            publish::refuse(vec![problem])?;
            unreachable!("one problem is refused")
        }
    };
    let kind = match read.kind {
        Kind::Driver { bind, .. } => {
            let mut needs = Vec::new();
            for part in bind.iter().filter(|b| !b.optional).map(|b| b.part) {
                let part = match part {
                    Part::Input => "an input pin",
                    Part::Output => "an output pin",
                    Part::Analog => "an analog input",
                    Part::I2c => "an I2C bus",
                    Part::Uart => "a UART",
                };
                if !needs.contains(&part) {
                    needs.push(part);
                }
            }
            if needs.is_empty() {
                "driver".into()
            } else {
                format!("driver, needs {}", needs.join(" and "))
            }
        }
        Kind::Service => "service".into(),
        Kind::Library => "library".into(),
        Kind::Board { target } => format!("board for {target}"),
    };
    let files = &project.files;
    Ok(format!(
        "{kind}, fits {} and {}",
        files.target.chip, files.profile.id
    ))
}

/// What must not come from a registry of somebody else. The project's own packages are not new, so
/// the ones of Auris that it has from Git or a folder are no fault.
fn check_names(found: &Found, owner: Option<&Owner>) -> Vec<String> {
    let mut problems = Vec::new();
    for package in found.all() {
        let name = text(package, "name");
        // From a folder or from Git, somebody has chosen the place by hand.
        let from_registry = package["source"]
            .as_str()
            .filter(|source| !source.starts_with("git+") && !found.is_private(source));
        if from_registry.is_none() {
            continue;
        }
        let origin = found.origin(package);
        if publish::is_auris(name) {
            problems.push(format!(
                "the package {name} from {origin} has the name of a package of Auris itself, which is in no registry"
            ));
        } else if owner.is_some_and(|owner| owner.owns(name)) {
            problems.push(format!(
                "the package {name} comes from {origin}, but its name belongs to {REGISTRY}. Somebody else can have made it"
            ));
        }
    }
    problems
}

/// The same checks as in `auris build`. A message about the project itself names its real file.
fn check_metadata(
    metadata: &Value,
    copy: &Path,
    manifest: &str,
    project: &Project,
) -> Result<(), Failure> {
    let packages = Packages::new(metadata);
    let root = packages.root()?;
    let is_root = |file: &str| Path::new(file).canonicalize().ok() == copy.canonicalize().ok();
    let manifests: Vec<_> = packages
        .with_metadata(root)
        .into_iter()
        .map(|file| if is_root(file) { manifest } else { file })
        .collect();
    build::check_packages(&manifests, project)
}

/// Whether Cargo chose for the project what it chose for the copy.
fn check_lock(project: &Path, before: &Files, copy: &Copy) -> Result<(), Failure> {
    let shown = locked(&read(&copy.manifest.with_file_name(LOCKFILE))?)?;
    let now = locked(&read(&project.join(LOCKFILE))?)?;
    // The copy does not know what the other packages of the workspace use.
    let old = match &before.lock {
        Some(lock) if copy.has_members => locked(lock)?,
        _ => HashSet::new(),
    };
    let mut other: Vec<_> = now
        .iter()
        .filter(|package| !shown.contains(*package) && !old.contains(*package))
        .map(|[name, version, ..]| format!("{name} {version}"))
        .collect();
    if other.is_empty() {
        return Ok(());
    }
    other.sort();
    Err(Failure::failed(format!(
        "Cargo chose something else for the project than what was shown: {}. A registry has changed in the meantime. Nothing was added. Run it again",
        other.join(", ")
    )))
}

/// Name, version, source and checksum of every package in a Cargo.lock.
fn locked(text: &str) -> Result<HashSet<[String; 4]>, Failure> {
    let lock: DocumentMut = text
        .parse()
        .map_err(|e| Failure::failed(format!("cannot read {LOCKFILE}: {e}")))?;
    let packages = lock.get("package").and_then(Item::as_array_of_tables);
    Ok(packages
        .into_iter()
        .flatten()
        .map(|package| {
            ["name", "version", "source", "checksum"].map(|key| {
                let value = package.get(key).and_then(Item::as_str);
                value.unwrap_or_default().to_owned()
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const PROJECT: &str = r#"
cargo-features = ["some"]
[package]
name = "device"
version = { workspace = true }
build = "make.rs"
links = "x"
keywords = ["a \"b\"", 'c\d']
metadata.auris = { schema = 1, on = true, part = 0.5, day = 2026-12-29 }
[[package.metadata.other]]
a = 1
[[bin]]
name = "device"
[workspace]
members = ["logic"]
package.version = "1.0.0"
[workspace.dependencies]
logic.path = "logic"
[dependencies]
path = "1.0"
near = { path = "../near", version = "1" }
far.path = "/far"
[dependencies.git]
git = "https://example.com/x"
[target.'cfg(unix)'.build-dependencies]
near = { path = "near" }
[patch.crates-io]
tiny = { path = "tiny" }
[profile.dev]
trim-paths = "all"
"#;

    #[test]
    fn the_copy_has_all_that_chooses_packages_and_full_paths() {
        let mut manifest: DocumentMut = PROJECT.parse().unwrap();
        assert!(change_for_copy(&mut manifest, Path::new("/p")));
        let copy: DocumentMut = toml(&manifest).parse().unwrap();
        // The order of the parts says nothing.
        let expected: DocumentMut = r#"
cargo-features = ["some"]
package = { name = "device", version = { workspace = true }, keywords = ["a \"b\"", 'c\d'], metadata = { auris = { schema = 1, on = true, part = 0.5, day = 2026-12-29 }, other = [{ a = 1 }] } }
lib = { path = "lib.rs" }
workspace = { package = { version = "1.0.0" }, dependencies = { logic = { path = "/p/logic" } } }
dependencies = { path = "1.0", near = { path = "/p/../near", version = "1" }, far = { path = "/far" }, git = { git = "https://example.com/x" } }
target = { "cfg(unix)" = { build-dependencies = { near = { path = "/p/near" } } } }
patch = { crates-io = { tiny = { path = "/p/tiny" } } }
"#
        .parse()
        .unwrap();
        let sorted = |document: &DocumentMut| {
            let mut lines: Vec<_> = document
                .iter()
                .map(|(key, item)| format!("{key} = {}", in_line(item)))
                .collect();
            lines.sort();
            lines
        };
        if cfg!(unix) {
            assert_eq!(sorted(&copy), sorted(&expected));
        }

        let mut alone: DocumentMut = "[package]\nname = \"x\"\n".parse().unwrap();
        assert!(!change_for_copy(&mut alone, Path::new("/p")));
        assert!(toml(&alone).contains("[\"workspace\"]"));
    }

    #[test]
    fn a_word_is_a_name_with_or_without_a_version() {
        for (word, name) in [
            ("acme-x", Some("acme-x")),
            ("acme_x@1.2", Some("acme_x")),
            ("acme-x@=1.0.0-rc.1", Some("acme-x")),
            ("acme-x@", None),
            ("@1", None),
            ("", None),
            ("./acme-x", None),
            ("https://example.com/x", None),
            ("acme x", None),
        ] {
            assert_eq!(check_word(word).ok(), name, "{word}");
        }
    }

    fn package(name: &str, source: Option<&str>, kinds: &[&str]) -> Value {
        json!({
            "id": name, "name": name, "version": "1.0.0", "source": source,
            "manifest_path": format!("/x/{name}/Cargo.toml"),
            "targets": [{"kind": ["lib"]}, {"kind": kinds}],
        })
    }

    #[test]
    fn a_name_of_the_owner_or_of_auris_never_comes_from_elsewhere() {
        let address = "sparse+https://packages.example.com/index/";
        let owner = Owner {
            prefix: "acme-".into(),
            names: vec!["odd-one".into()],
        };
        let other = Some("registry+https://example.com/index");
        for (name, source, message) in [
            ("acme-x", Some(address), ""),
            ("acme-x", Some(CRATES_IO), "belongs to auris-private"),
            ("Acme_x", other, "belongs to auris-private"),
            ("odd_one", Some(CRATES_IO), "belongs to auris-private"),
            ("embedded-hal", Some(CRATES_IO), ""),
            ("auris-kernel", Some(CRATES_IO), "a package of Auris itself"),
            // Somebody has written down the place by hand, as for Auris itself.
            ("auris-kernel", None, ""),
            ("auris-kernel", Some("git+https://example.com/x#1"), ""),
            ("acme-x", None, ""),
        ] {
            let package = package(name, source, &[]);
            let found = Found {
                wanted: &package,
                others: vec![&package],
                address: Some(address.into()),
            };
            let problems = check_names(&found, Some(&owner));
            let count = if message.is_empty() { 0 } else { 2 };
            assert_eq!(problems.len(), count, "{name} {source:?}");
            assert!(problems.iter().all(|p| p.contains(message)), "{problems:?}");
            assert!(check_names(&found, None).len() <= problems.len());
        }
    }

    #[test]
    fn code_for_this_computer_is_found() {
        for (kinds, expected) in [
            (&["custom-build"][..], Some("a build script")),
            (&["proc-macro"], Some("macros")),
            (
                &["custom-build", "proc-macro"],
                Some("a build script and macros"),
            ),
            (&["bin"], None),
        ] {
            assert_eq!(code_of(&package("x", None, kinds)), expected);
        }
    }
}
