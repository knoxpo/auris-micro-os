//! `auris add`: adds a package to the project, but looks first in a copy of the project what comes
//! along with it, and which packages run code on this computer when they are built. Cargo runs
//! nothing of a package while it only adds and lists it. The reasons are in
//! proposals/private-registry.md.

use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

use auris_board::{Kind, Part};
use serde_json::{Value, json};
use toml_edit::{Document, DocumentMut, Item, Table, TableLike, value};

use crate::{
    build,
    commands::Options,
    device_crate,
    marketplace::{self, Market, Markets},
    output::{Failure, array, object, print_error, string},
    packages::Packages,
    project::{self, Project},
    prompt,
    publish::{self, Checkout, list, plain, text, visible},
    sources, toolchain, ui,
};

pub const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";
pub const MANIFEST: &str = "Cargo.toml";
pub const LOCKFILE: &str = "Cargo.lock";
const ALLOW: &str = "--allow-build-scripts";
const ALLOW_ADDRESSES: &str = "--allow-addresses";
/// These go on to Cargo as they are.
const FOR_CARGO: [&str; 4] = ["--git", "--tag", "--rev", "--features"];

/// Returns what to print.
pub fn run(options: &Options, json: bool) -> Result<String, Failure> {
    let word = options.word.as_deref().ok_or_else(|| {
        Failure::usage("the package is missing, such as `auris add acme-pressure`")
    })?;
    let name = check_word(word)?;
    if plain(name) == device_crate::NAME {
        return Err(Failure::usage(format!(
            "{name} comes with auris. A program uses it as auris::device"
        )));
    }
    let markets = Markets::load()?;
    let market = market_of(name, options, &markets)?;
    let here = project::here()?;
    let request = Request {
        name,
        args: cargo_arguments(word, market, options, &here)?,
        market,
    };
    let project = project::find_to_add(&here)?;
    check_place(&here, &project.folder)?;
    markets.check_project_settings(&project.folder, market.is_some())?;
    if let Some(market) = market.filter(|market| market.added) {
        market.pull()?;
    }
    toolchain::check_compiler()?;
    let work = publish::work_folder("add")?;
    let done = add(&project, &request, &markets, options, json, &work);
    let _ = fs::remove_dir_all(&work);
    done
}

/// What the person asked for.
struct Request<'a> {
    /// Without a version.
    name: &'a str,
    /// For `cargo add`.
    args: Vec<String>,
    /// The marketplace that it comes from.
    market: Option<&'a Market>,
}

/// The marketplace to take this name from: the named one, or the one that owns the name.
fn market_of<'a>(
    name: &str,
    options: &Options,
    markets: &'a Markets,
) -> Result<Option<&'a Market>, Failure> {
    if ["--git", "--path"].iter().any(|name| options.has(name)) {
        return Ok(None);
    }
    let Some(registry) = options.value("--registry") else {
        return Ok(markets.owner_of(name));
    };
    let market = markets.named(registry);
    if let Some(market) = market.filter(|m| !plain(name).starts_with(&m.prefix)) {
        return Err(Failure::usage(format!(
            "{} owns only the names that start with {}, and {name} does not",
            market.id, market.prefix
        )));
    }
    Ok(market)
}

/// Cargo would add to the package that the person stands in, and this command to the project.
fn check_place(here: &Path, project: &Path) -> Result<(), Failure> {
    let mut inside = here.ancestors().take_while(|folder| *folder != project);
    let Some(member) = inside.find(|folder| folder.join(MANIFEST).is_file()) else {
        return Ok(());
    };
    Err(Failure::usage(format!(
        "this folder belongs to the package {}, but `auris add` changes only the project in {}. Go there, or use `cargo add` for this package, which shows nothing first",
        project::name(member),
        project.display()
    )))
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

fn cargo_arguments(
    word: &str,
    market: Option<&Market>,
    options: &Options,
    here: &Path,
) -> Result<Vec<String>, Failure> {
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
    match (market, options.value("--registry")) {
        (Some(market), _) => add("--registry", market.name()),
        (None, Some(name)) => add("--registry", name),
        (None, None) => {}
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
    markets: &Markets,
    options: &Options,
    json: bool,
    work: &Path,
) -> Result<String, Failure> {
    let folder = &project.folder;
    let before = Files::read(folder)?;
    let copy = Copy::new(folder, &before, work)?;

    ui::step(1, 2, "what comes along, in a copy of the project");
    let mut known = metadata(folder, &copy.manifest, Systems::Used)?;
    // An Auris from before device classes has no auris-device, and Cargo refuses an entry for it.
    let has_device = list(&known, "packages").any(|p| text(p, "name") == device_crate::NAME);
    // A driver from the official marketplace needs the entry, and Cargo asks an address that has one.
    // So it goes in at once only there.
    let address = request
        .market
        .filter(|m| has_device && m.id == marketplace::OFFICIAL)
        .map(|m| m.address.as_str());
    let added = address.and_then(|address| device_crate::with_entry(&before.manifest, address));
    if let Some(added) = added {
        copy.write(folder, &added)?;
        known = metadata(folder, &copy.manifest, Systems::Used)?;
    }
    let mut known_lock = copy.locked()?;
    let mut manifest = read(&copy.manifest)?;
    let cannot = format!("Cargo cannot add {}", request.name);
    let hint = |failure: Failure| {
        failure.with_hint(&match request.market {
            Some(market) => format!(
                "It was looked for in {}. A new version can take some minutes to show there. For one from crates.io, add --registry crates-io. The project was not changed",
                market.id
            ),
            None => "The project was not changed".into(),
        })
    };
    cargo_add(folder, &copy.manifest, request, &cannot).map_err(hint)?;
    let mut all = metadata(folder, &copy.manifest, Systems::Used)?;
    // Only a driver that asks a marketplace for auris-device needs an entry. It goes in only then.
    let entry = with_entries(&before.manifest, &all, markets);
    if let Some(entry) = &entry
        && has_device
        && device_crate::check_one_copy(&all, folder, &read(&copy.manifest)?).is_err()
    {
        // A driver from another marketplace brought the second copy. Once more, with the entry.
        if let Some(lock) = &before.lock {
            let file = copy.manifest.with_file_name(LOCKFILE);
            fs::write(&file, lock)
                .map_err(|e| Failure::failed(format!("cannot write {}: {e}", file.display())))?;
        }
        copy.write(folder, entry)?;
        known = metadata(folder, &copy.manifest, Systems::Used)?;
        known_lock = copy.locked()?;
        manifest = read(&copy.manifest)?;
        cargo_add(folder, &copy.manifest, request, &cannot).map_err(hint)?;
        all = metadata(folder, &copy.manifest, Systems::Used)?;
    }
    device_crate::check_one_copy(&all, folder, &read(&copy.manifest)?)?;
    let elsewhere = elsewhere(folder, &copy, &all, &known_lock)?;
    let mut found = Found::new(&all, &known, &elsewhere, request.name, markets)?;
    if entry.is_none() && read(&copy.manifest)? == manifest {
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
    found.addresses = new_addresses(&found, request.market, &before.manifest, entry.as_deref());
    let fields = || found.fields(false).split_off(1);
    let manifest_of_project = folder.join(MANIFEST).display().to_string();
    let mut problems = check_names(&found);
    problems.extend(sources::two_places(&all));
    if problems.is_empty() {
        problems.extend(check_clones(&found, &copy.locked()?, request.market)?);
    }
    publish::refuse(
        problems
            .into_iter()
            .map(|text| publish::problem(&manifest_of_project, text))
            .collect(),
    )?;
    check_metadata(&all, &copy.manifest, &manifest_of_project, project)?;
    if project.files.refuses_build_scripts {
        const ELSEWHERE: &str =
            ". No such package is added, also if only a test or another system needs it";
        let code = sources::with_code(&all, found.all());
        let problem = |(p, what)| sources::code_problem(p, what, markets, ELSEWHERE);
        publish::refuse(code.map(problem).collect())?;
    }

    if !json {
        print_error(&found.text(project)?);
    }
    let new_address = !found.addresses.is_empty() && !options.has(ALLOW_ADDRESSES);
    if prompt::allowed() {
        if !options.has(ALLOW) || new_address {
            ask(&found)?;
        }
    } else if found.has_code() && !options.has(ALLOW) {
        let message = format!(
            "nothing was added, because packages run code on this computer when they are built. Look at them first. {ALLOW} adds them without a question"
        );
        return Err(Failure::usage(message).with_fields(fields()));
    } else if new_address {
        let message = format!(
            "nothing was added, because the project would take packages from an address that it does not have yet: {}. {ALLOW_ADDRESSES} adds it without a question",
            found.addresses.join(", ")
        );
        return Err(Failure::usage(message).with_fields(fields()));
    }

    ui::step(2, 2, "the project");
    if Files::read(folder)? != before {
        return Err(Failure::failed(format!(
            "{MANIFEST} or {LOCKFILE} was changed in the meantime, by an editor or another program. Nothing was added. Run it again"
        )));
    }
    let cannot = "Cargo cannot change the project";
    let written = match &entry {
        // First, so that Cargo never takes the copy of the registry.
        Some(manifest) => fs::write(folder.join(MANIFEST), manifest)
            .map_err(|e| Failure::failed(format!("cannot write {MANIFEST}: {e}"))),
        None => Ok(()),
    };
    let done = written
        .and_then(|()| cargo_add(folder, &folder.join(MANIFEST), request, cannot))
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
    let text = match entry {
        Some(_) => format!(
            "{text}\n  entry    [patch] for {}, so that the driver uses the one of Auris",
            device_crate::NAME
        ),
        None => text,
    };
    Ok(format!(
        "{}\n\nNext: {}",
        ui::result(&text),
        ui::command(&["build"])
    ))
}

fn ask(found: &Found) -> Result<(), Failure> {
    let runs_code = found.has_code();
    let yes = if found.runs_code().next().is_some() {
        "change the project. The next build runs this code"
    } else if runs_code {
        "change the project. A build on another system runs this code"
    } else {
        "change Cargo.toml and Cargo.lock"
    };
    let answers = [
        (true, "Yes".into(), yes.into()),
        (false, "No".into(), "change nothing".into()),
    ];
    let careful = runs_code || !found.addresses.is_empty();
    if prompt::select("Add it?", &answers, Some(!careful))? {
        return Ok(());
    }
    Err(Failure::failed("nothing was added"))
}

pub fn read(file: &Path) -> Result<String, Failure> {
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
        let folder = work.join("project");
        let write = || {
            fs::create_dir(&folder)?;
            fs::write(folder.join("lib.rs"), "")?;
            match &files.lock {
                Some(lock) => fs::write(folder.join(LOCKFILE), lock),
                None => Ok(()),
            }
        };
        write()
            .map_err(|e| Failure::failed(format!("cannot write to {}: {e}", folder.display())))?;
        let mut copy = Self {
            manifest: folder.join(MANIFEST),
            has_members: false,
        };
        copy.has_members = copy.write(project, &files.manifest)?;
        Ok(copy)
    }

    /// Writes the copy of this Cargo.toml of the project. Returns whether the workspace has other packages.
    fn write(&self, project: &Path, manifest: &str) -> Result<bool, Failure> {
        let shown = project.join(MANIFEST);
        let mut manifest: DocumentMut = manifest
            .parse()
            .map_err(|e| Failure::failed(format!("cannot read {}: {e}", shown.display())))?;
        let has_members = change_for_copy(&mut manifest, project);
        fs::write(&self.manifest, toml(&manifest)).map_err(|e| {
            Failure::failed(format!("cannot write {}: {e}", self.manifest.display()))
        })?;
        Ok(has_members)
    }

    fn locked(&self) -> Result<HashSet<Locked>, Failure> {
        locked(&read(&self.manifest.with_file_name(LOCKFILE))?)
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
    let root = publish::workspace_manifest(project)?.ok_or_else(|| cannot_read(project))?;
    let real = |path: &Path| path.canonicalize().ok();
    if real(&root) == real(&project.join(MANIFEST)) {
        return Ok(());
    }
    Err(Failure::failed(format!(
        "the project belongs to the Cargo workspace of {}. `auris add` only works if the project has its own [workspace], as after `auris new`",
        root.display()
    )))
}

fn cannot_read(project: &Path) -> Failure {
    Failure::failed(format!(
        "Cargo cannot read the project in {}. Its message is above. Nothing was changed",
        project.display()
    ))
}

/// Runs in the folder of the project, so that its settings for Cargo count for the copy too.
fn cargo_add(
    project: &Path,
    manifest: &Path,
    request: &Request,
    problem: &str,
) -> Result<(), Failure> {
    let mut cargo = toolchain::cargo_to_look()?;
    cargo.current_dir(project).args(["add", "--quiet"]);
    cargo.arg("--manifest-path").arg(manifest);
    if let Some(market) = request.market {
        cargo.env(market.variable(), &market.address);
    }
    // `cargo add` would put `registry` beside the `registry-index` of an earlier time, and Cargo
    // takes only one of the two. So the name is there while it works.
    let by_name = request.market.map(|market| {
        (
            ("registry", market.name()),
            ("registry-index", market.address.as_str()),
        )
    });
    if let Some((named, address)) = by_name
        && let Some(text) = respell(&read(manifest)?, request.name, address, named)
    {
        write(manifest, &text)?;
    }
    let status = cargo
        .args(&request.args)
        .status()
        .map_err(|e| toolchain::no_start("rustup", &e))?;
    if !status.success() {
        return Err(Failure::failed(format!("{problem}. Its message is above")));
    }
    // `cargo add` writes the name of a registry, which only computers with that setting know. The
    // address takes its place, so that the project builds everywhere with plain `cargo`.
    if let Some((named, address)) = by_name
        && let Some(text) = respell(&read(manifest)?, request.name, named, address)
    {
        write(manifest, &text)?;
    }
    Ok(())
}

fn write(manifest: &Path, text: &str) -> Result<(), Failure> {
    fs::write(manifest, text).map_err(|e| Failure::failed(format!("cannot write {MANIFEST}: {e}")))
}

/// The manifest with `to` in the place of `from` in the dependency on `name`: the key and its value.
/// Nothing else changes, not even the quotes of the key. None if it has no such line.
fn respell(manifest: &str, name: &str, from: (&str, &str), to: (&str, &str)) -> Option<String> {
    let parsed: Document<String> = manifest.parse().ok()?;
    let dependencies = parsed.get("dependencies")?.as_table_like()?;
    let places = dependencies.iter().filter_map(|(key, dependency)| {
        let package = dependency.get("package").and_then(Item::as_str);
        if plain(package.unwrap_or(key)) != plain(name) {
            return None;
        }
        let (key, value) = dependency.as_table_like()?.get_key_value(from.0)?;
        let place = key.span()?.start..value.span()?.end;
        (value.as_str() == Some(from.1)).then_some(place)
    });
    let mut places: Vec<_> = places.collect();
    if places.is_empty() {
        return None;
    }
    places.sort_by_key(|place| place.start);
    let mut changed = manifest.to_owned();
    for place in places.into_iter().rev() {
        let key = if manifest[place.clone()].starts_with('"') {
            string(to.0)
        } else {
            to.0.into()
        };
        changed.replace_range(place, &format!("{key} = {}", string(to.1)));
    }
    Some(changed)
}

enum Systems {
    /// The ESP32, and this computer for build scripts and macros.
    Used,
    All,
}

/// Everything that a build on these systems can need. This downloads packages, but runs nothing of
/// them.
fn metadata(project: &Path, manifest: &Path, systems: Systems) -> Result<Value, Failure> {
    let mut cargo = toolchain::cargo_to_look()?;
    let output = cargo
        .current_dir(project)
        .arg("-vV")
        .output()
        .map_err(|e| toolchain::no_start("rustup", &e))?;
    let version = String::from_utf8_lossy(&output.stdout).into_owned();
    let host = version.lines().find_map(|line| line.strip_prefix("host: "));
    let mut cargo = toolchain::cargo_to_look()?;
    cargo
        .current_dir(project)
        .args(["metadata", "--quiet", "--format-version=1"]);
    cargo.arg("--manifest-path").arg(manifest);
    // Without a name, Cargo lists the packages for all systems.
    if let (Systems::Used, Some(host)) = (systems, host) {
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

/// What is new in the Cargo.lock of the copy, but not in `all`, which has the packages for the ESP32
/// and this computer. A build on another system can use it, and run its build script there.
fn elsewhere(
    project: &Path,
    copy: &Copy,
    all: &Value,
    known: &HashSet<Locked>,
) -> Result<Vec<Value>, Failure> {
    // Cargo.lock writes special characters in a Git address in another way.
    let place = |source: &str| source.split(['?', '#']).next().map(str::to_owned);
    let find = |all: &Value, [name, version, source, _]: &Locked| {
        let mut packages = list(all, "packages");
        let is_it = |p: &&Value| {
            text(p, "name") == name
                && text(p, "version") == version
                && place(text(p, "source")) == place(source)
        };
        packages.find(is_it).cloned()
    };
    let now = copy.locked()?;
    let mut new: Vec<_> = now
        .difference(known)
        .filter(|package| find(all, package).is_none())
        .collect();
    if new.is_empty() {
        return Ok(Vec::new());
    }
    new.sort();
    let every = metadata(project, &copy.manifest, Systems::All)?;
    let row = |package: &Locked| {
        let [name, version, source, _] = package;
        let source = Some(source).filter(|source| !source.is_empty());
        find(&every, package)
            .unwrap_or_else(|| json!({"name": name, "version": version, "source": source}))
    };
    Ok(new.into_iter().map(row).collect())
}

pub fn label(package: &Value) -> String {
    visible(&format!(
        "{} {}",
        text(package, "name"),
        text(package, "version")
    ))
}

/// A Git address without its branch, tag or commit.
pub fn git_address(package: &Value) -> Option<&str> {
    let address = text(package, "source").strip_prefix("git+")?;
    address.split(['?', '#']).next()
}

/// Where a package comes from, for people.
pub fn origin(package: &Value, markets: &Markets) -> String {
    visible(&match package["source"].as_str() {
        None => {
            let folder = Path::new(text(package, "manifest_path")).parent();
            format!("the folder {}", folder.unwrap_or(Path::new("")).display())
        }
        Some(CRATES_IO) => "crates.io".into(),
        Some(source) => match (markets.of_source(source), source.strip_prefix("git+")) {
            (Some(market), _) => market.id.clone(),
            (None, Some(address)) => format!("Git, {address}"),
            (None, None) => source.into(),
        },
    })
}

/// Why a package with this name must not come from there. A folder is always right.
pub fn name_problem(package: &Value, markets: &Markets) -> Option<String> {
    let source = package["source"].as_str()?;
    let (name, origin) = (text(package, "name"), origin(package, markets));
    if publish::is_auris(name) {
        let why = if source.starts_with("git+") {
            "The project does not have Auris from there"
        } else {
            "Auris is in no registry"
        };
        return Some(format!(
            "the package {name} from {origin} has the name of a package of Auris itself. {why}"
        ));
    }
    if let Some(owner) = markets.owner_of(name).filter(|m| !m.is_source(source)) {
        return Some(format!(
            "the package {} comes from {origin}, but its name belongs to {}. Somebody else can have made it",
            visible(name),
            owner.id
        ));
    }
    let market = markets.of_source(source)?;
    (!plain(name).starts_with(&market.prefix)).then(|| {
        format!(
            "the package {} comes from {origin}, which owns only the names that start with {}",
            visible(name),
            market.prefix
        )
    })
}

/// What of a package runs on this computer when Cargo builds it.
pub fn code_of(package: &Value) -> Option<&'static str> {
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
    /// What only other systems use.
    elsewhere: &'a [Value],
    /// What the project has already.
    known: Vec<&'a Value>,
    markets: &'a Markets,
    /// Where packages come from that the project has not taken anything from yet.
    addresses: Vec<String>,
}

impl<'a> Found<'a> {
    fn new(
        metadata: &'a Value,
        known: &'a Value,
        elsewhere: &'a [Value],
        name: &str,
        markets: &'a Markets,
    ) -> Result<Self, Failure> {
        let known: Vec<_> = list(known, "packages").collect();
        let ids: HashSet<_> = known.iter().map(|p| text(p, "id")).collect();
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
        let new = direct.iter().find(|p| !ids.contains(text(p, "id")));
        let wanted = new.or(direct.first()).copied().ok_or_else(|| {
            Failure::failed(format!(
                "Cargo does not use {name}, although it is in {MANIFEST}. It may be optional there. Nothing was changed"
            ))
        })?;
        let others = list(metadata, "packages").filter(|p| {
            let id = text(p, "id");
            id != text(wanted, "id") && !ids.contains(id)
        });
        Ok(Self {
            wanted,
            others: others.collect(),
            elsewhere,
            known,
            markets,
            addresses: Vec::new(),
        })
    }

    /// For the ESP32 and this computer.
    fn used(&self) -> impl Iterator<Item = &'a Value> {
        [self.wanted].into_iter().chain(self.others.iter().copied())
    }

    fn all(&self) -> impl Iterator<Item = &'a Value> {
        self.used().chain(self.elsewhere)
    }

    /// On this computer.
    fn runs_code(&self) -> impl Iterator<Item = (&'a Value, &'static str)> {
        self.used().filter_map(|p| Some((p, code_of(p)?)))
    }

    /// On any computer.
    fn has_code(&self) -> bool {
        self.all().any(|p| code_of(p).is_some())
    }

    fn origin(&self, package: &Value) -> String {
        origin(package, self.markets)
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
        if !self.addresses.is_empty() {
            let rows = self.addresses.iter().map(|address| {
                let market = self.markets.of_source(address);
                let who = market.map_or("a marketplace that you have not added", |m| &m.id);
                visible(&format!("{address}, {who}"))
            });
            lines.push(titled("New address for the project", rows));
        }
        let code = self
            .runs_code()
            .map(|(p, what)| format!("{}, with {what}", label(p)));
        lines.push(titled("Runs code on this computer when it is built", code));
        if !self.elsewhere.is_empty() {
            let rows = self.elsewhere.iter().map(|p| {
                let code = code_of(p).map(|what| format!(", with {what}"));
                let code = code.unwrap_or_default();
                format!("{}, from {}{code}", label(p), self.origin(p))
            });
            lines.push(titled("Only for other systems", rows));
        }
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
        let with_code = |package: &Value, what: String| {
            let mut row = row(package);
            row.push(("what", what));
            object(&row)
        };
        let code = self.runs_code();
        let code = code.map(|(package, what)| with_code(package, string(what)));
        let elsewhere = self.elsewhere.iter();
        let elsewhere = elsewhere.map(|p| with_code(p, code_of(p).map_or("null".into(), string)));
        let mut fields = vec![("ok", "true".into())];
        fields.extend(row(self.wanted));
        fields.extend([
            ("added", added.to_string()),
            (
                "also_new",
                array(self.others.iter().map(|p| object(&row(p)))),
            ),
            (
                "new_addresses",
                array(self.addresses.iter().map(|a| string(a))),
            ),
            ("runs_code", array(code)),
            ("other_systems", array(elsewhere)),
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
                    Part::Pwm => "a PWM output",
                    Part::Bits => "an output for bits",
                    Part::I2c => "an I2C bus",
                    Part::Uart => "a UART",
                    Part::OneWire => "a 1-Wire bus",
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

/// What must not come from somebody else. The project's own packages are not new, so the ones of
/// Auris that it has from Git or a folder are no fault.
fn check_names(found: &Found) -> Vec<String> {
    let is_owned = |name: &str| found.markets.owner_of(name).is_some();
    // The person has chosen the place of the package that was asked for, and earlier that of Auris
    // and of the owners' packages in the project.
    let known = found.known.iter().copied();
    let known = known.filter(|p| publish::is_auris(text(p, "name")) || is_owned(text(p, "name")));
    let chosen: Vec<_> = known
        .chain([found.wanted])
        .filter_map(git_address)
        .collect();
    let is_chosen = |p: &&Value| git_address(p).is_some_and(|address| chosen.contains(&address));
    let packages = found.all().filter(|p| !is_chosen(p));
    packages
        .filter_map(|p| name_problem(p, found.markets))
        .collect()
}

/// Cargo takes a package from the address, or from what the person's settings put in its place. The
/// clone of an added marketplace has to have the same package.
fn check_clones(
    found: &Found,
    lock: &HashSet<Locked>,
    pulled: Option<&Market>,
) -> Result<Vec<String>, Failure> {
    let mut problems = Vec::new();
    let mut done: HashSet<&str> = pulled.iter().map(|m| m.id.as_str()).collect();
    for package in found.all() {
        let market = found.markets.of_source(text(package, "source"));
        let Some(market) = market.filter(|market| market.added) else {
            continue;
        };
        if done.insert(&market.id) {
            market.pull()?;
        }
        let (name, version) = (text(package, "name"), text(package, "version"));
        let checksum = lock
            .iter()
            .find(|[n, v, source, _]| n == name && v == version && market.is_source(source))
            .map(|[.., checksum]| checksum.as_str());
        let checkout = Checkout::find(market.folder()?)?;
        if !checkout.lists(name, version, checksum.unwrap_or_default())? {
            problems.push(format!(
                "{} comes from {}, but the clone in {} does not have this package. The address answers with something else than the repository has",
                label(package),
                market.id,
                checkout.folder().display()
            ));
        }
    }
    Ok(problems)
}

/// The addresses of registries from which the project would newly take something, without the one
/// that was asked for.
fn new_addresses(
    found: &Found,
    asked: Option<&Market>,
    manifest: &str,
    entry: Option<&str>,
) -> Vec<String> {
    let address = |source: &str| {
        source
            .strip_prefix("registry+")
            .unwrap_or(source)
            .to_owned()
    };
    let is_registry = |source: &str| {
        source != CRATES_IO && (source.starts_with("sparse+") || source.starts_with("registry+"))
    };
    let sources = found.all().map(|p| text(p, "source"));
    let mut all: Vec<_> = sources.filter(|s| is_registry(s)).map(address).collect();
    // An entry of [patch] makes Cargo ask its address too.
    if let Some(entry) = entry {
        let markets = found.markets.0.iter();
        let entries = markets.filter(|m| entry.contains(m.address.as_str()));
        all.extend(entries.map(|m| m.address.clone()));
    }
    let has = |wanted: &str| {
        manifest.contains(wanted)
            || found
                .known
                .iter()
                .any(|p| address(text(p, "source")) == wanted)
    };
    all.retain(|a| asked.is_none_or(|m| m.address != *a) && !has(a));
    all.sort();
    all.dedup();
    all
}

/// This Cargo.toml with an entry for every marketplace that a package asks for auris-device. None if it
/// needs none.
fn with_entries(manifest: &str, all: &Value, markets: &Markets) -> Option<String> {
    let mut with = None;
    for market in &markets.0 {
        if device_crate::needs_entry(all, &market.address) {
            let text = with.as_deref().unwrap_or(manifest);
            with = device_crate::with_entry(text, &market.address).or(with);
        }
    }
    with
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
        .with_metadata(root, false)
        .into_iter()
        .map(|file| if is_root(file) { manifest } else { file })
        .collect();
    build::check_packages(&manifests, project)
}

/// Whether Cargo chose for the project what it chose for the copy.
fn check_lock(project: &Path, before: &Files, copy: &Copy) -> Result<(), Failure> {
    let shown = copy.locked()?;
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

/// Name, version, source and checksum of a package in a Cargo.lock.
pub type Locked = [String; 4];

pub fn locked(text: &str) -> Result<HashSet<Locked>, Failure> {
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

    const ADDRESS: &str = "sparse+https://packages.example.com/index/";

    fn markets() -> Markets {
        Markets(vec![Market {
            id: "acme/p".into(),
            prefix: "acme-".into(),
            address: ADDRESS.into(),
            private: false,
            added: true,
        }])
    }

    #[test]
    fn a_name_of_the_owner_or_of_auris_never_comes_from_elsewhere() {
        let other = Some("registry+https://example.com/index");
        let markets = markets();
        for (name, source, message) in [
            ("acme-x", Some(ADDRESS), ""),
            ("acme-x", Some(CRATES_IO), "belongs to acme/p"),
            ("Acme_x", other, "belongs to acme/p"),
            ("odd", Some(ADDRESS), "owns only the names"),
            ("embedded-hal", Some(CRATES_IO), ""),
            ("auris-kernel", Some(CRATES_IO), "a package of Auris itself"),
            ("auris-kernel", Some(ADDRESS), "a package of Auris itself"),
            // Somebody has written down the place by hand, as for Auris itself.
            ("auris-kernel", None, ""),
            ("auris-kernel", Some("git+https://example.com/x#1"), ""),
            ("acme-x", None, ""),
        ] {
            let package = package(name, source, &[]);
            let elsewhere = [package.clone()];
            let found = Found {
                wanted: &package,
                others: vec![&package],
                elsewhere: &elsewhere,
                known: Vec::new(),
                markets: &markets,
                addresses: Vec::new(),
            };
            let problems = check_names(&found);
            let count = if message.is_empty() { 0 } else { 3 };
            assert_eq!(problems.len(), count, "{name} {source:?}");
            assert!(problems.iter().all(|p| p.contains(message)), "{problems:?}");
        }
    }

    #[test]
    fn the_name_of_a_registry_becomes_its_address_and_back() {
        let before = "[dependencies]\n# kept\nacme-x = { version = \"1.0.0\", registry = \"acme\" }\nother = { version = \"1\", registry = \"acme\" }\n";
        let (named, address) = (("registry", "acme"), ("registry-index", ADDRESS));
        let after = respell(before, "acme_x", named, address).unwrap();
        let line = format!("registry-index = \"{ADDRESS}\"");
        assert_eq!(after, before.replacen("registry = \"acme\"", &line, 1));
        assert_eq!(respell(&after, "acme-x", named, address), None);
        assert_eq!(respell(&after, "acme-x", address, named).unwrap(), before);
    }

    #[test]
    fn a_package_from_git_brings_such_names_only_from_a_place_that_was_chosen() {
        let markets = markets();
        let git = |place: &str| format!("git+https://example.com/{place}");
        let wanted = package("front", Some(&git("front?tag=v1#1")), &[]);
        let auris = package("auris", Some(&git("auris?tag=v1#2")), &[]);
        let tiny = package("tiny", Some(&git("tiny#3")), &[]);
        for (name, place, right) in [
            ("auris-kernel", "front#1", true),
            ("auris-sht3x", "auris?tag=v2#4", true),
            ("acme-x", "front?rev=5#5", true),
            ("other", "far#6", true),
            ("auris-kernel", "far#6", false),
            ("Auris_kernel", "auris-2#6", false),
            ("acme-x", "far#6", false),
            // That the project uses something from there says nothing about Auris.
            ("auris-kernel", "tiny#3", false),
        ] {
            let other = package(name, Some(&git(place)), &[]);
            let found = Found {
                wanted: &wanted,
                others: vec![&other],
                elsewhere: &[],
                known: vec![&auris, &tiny],
                markets: &markets,
                addresses: Vec::new(),
            };
            let problems = check_names(&found);
            assert_eq!(problems.is_empty(), right, "{name} {place}: {problems:?}");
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
