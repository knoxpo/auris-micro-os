//! `auris build`: compiles the program and the bootloader, and makes the file for flash.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    time::Instant,
};

use auris_board::Shell;
use auris_boot::{Slot, crc32};
use auris_pack::{FlashFile, FlashLayout, log::Texts, signing::Key};
use auris_shell::Kind;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::{
    choice::{self, By, TOOLS},
    commands::Options,
    device_crate, log,
    output::{self, Failure, object, string},
    packages::{self, Espressif, Package, Packages, System},
    program::Program,
    project::{self, Project, problems_json},
    release_shell,
    report::{self, Budget, Report},
    sources, start_key,
    toolchain::{KEPT, KEPT_LIMIT, TRIPLE, Toolchain, show_tools, tools_json},
    ui,
};

pub const LOCKED: &str = "--locked";
const FLASH_FILE: &str = "flash.bin";
const REPORT_FILE: &str = "report.json";
/// Says what `flash.bin` was built for, and holds its checksum.
const BUILT_FOR: &str = "flash.json";
/// Which compiler and GCC made what is in the target folder.
const MADE_WITH: &str = "made-with.txt";
const BOOTLOADER_FOLDER: &str = "bootloader";
const BOOTLOADER: &str = "auris-bootloader-esp32";
const CHIP: &str = "auris-chip-esp32";

/// A finished build.
pub struct Image {
    pub name: String,
    pub version: String,
    /// Holds `flash.bin`.
    pub folder: PathBuf,
    /// The contents of `flash.bin`.
    pub flash: Vec<u8>,
    /// Where they go.
    pub layout: &'static FlashLayout,
    /// The tools that made it, as JSON. Null if nobody knows.
    pub tools: String,
    /// Whether this is a release, and not a development build.
    pub release: bool,
}

/// A whole program beside the one of the project: a file of `tests/` or of `benches/`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Extra {
    Test,
    Bench,
}

impl Extra {
    /// As Cargo calls it.
    pub fn word(self) -> &'static str {
        match self {
            Self::Test => "test",
            Self::Bench => "bench",
        }
    }
}

/// What to build.
#[derive(Clone, Copy, Default)]
pub struct Wanted<'a> {
    /// This test or measurement, and not the program. Its result has a folder of its own, so that
    /// `flash --no-build` never takes it for the program.
    pub file: Option<(Extra, &'a str)>,
    /// Do not change Cargo.lock.
    pub locked: bool,
    pub json: bool,
    /// If true, the bootloader starts only programs that are signed with the start key of the project. This
    /// is a release then, whatever `release` says. If false, the board has it off, so a key that cannot be
    /// used does not stop the build.
    pub signed_start: Option<bool>,
    /// A release has no open shell.
    pub release: bool,
}

impl Wanted<'_> {
    fn is_release(&self) -> bool {
        self.release || self.signed_start == Some(true)
    }
}

impl Image {
    /// The key that is built into the bootloader, if signed start is on in it.
    pub fn signed_start(&self) -> Option<[u8; 32]> {
        auris_pack::start_key(self.layout, &self.flash)
    }

    /// Which kind of shell the program has.
    pub fn shell(&self) -> Option<Kind> {
        auris_shell::kind_in_image(&self.flash)
    }

    /// Whether the program takes the time from the cable, by itself or beside its shell.
    pub fn takes_time(&self) -> bool {
        auris_clock::is_in_image(&self.flash)
    }
}

/// Returns what to print.
pub fn run(options: &Options, json: bool) -> Result<String, Failure> {
    let (_, text, report) = build(Wanted {
        file: None,
        locked: options.has("--locked"),
        json,
        signed_start: None,
        release: options.has("--release"),
    })?;
    Ok(if json {
        text
    } else {
        format!("{}\n\n{}", ui::result(&text), report.text())
    })
}

/// Also returns what to print. In JSON, that has the report in it.
pub fn build(wanted: Wanted) -> Result<(Image, String, Report), Failure> {
    let here = project::here()?;
    let mut project = project::find_to_build(&here, wanted.locked, wanted.release)?;
    if !wanted.json {
        project.show_warnings();
    }
    let warnings = problems_json(&project.files.warnings);
    let start = Instant::now();
    let built = compile(&here, &mut project, wanted, false).and_then(|(report, checked)| {
        let (image, text) = checked.map_err(|failure| {
            let failure = failure.with_field("report", report.json());
            failure.with_list(report.text())
        })?;
        Ok((image, text, report))
    });
    let built = built.map_err(|f| f.with_field("warnings", warnings))?;
    ui::took("Built", start.elapsed());
    Ok(built)
}

/// Builds, and returns the project and its report. If the program is refused only because of what
/// is in the report, such as its size, there is a report too, and the reason beside it.
pub fn measure(locked: bool, json: bool) -> Result<(Project, Report, Option<Failure>), Failure> {
    let here = project::here()?;
    let mut project = project::find_to_build(&here, locked, false)?;
    let wanted = Wanted {
        locked,
        json,
        ..Wanted::default()
    };
    let (report, checked) = compile(&here, &mut project, wanted, true)?;
    Ok((project, report, checked.err()))
}

/// The image, and what to print about it. An error if the report has something that is refused.
type Checked = Result<(Image, String), Failure>;

/// With `only_report`, the result of the last build stays as it is.
fn compile(
    here: &Path,
    project: &mut Project,
    wanted: Wanted,
    only_report: bool,
) -> Result<(Report, Checked), Failure> {
    let Wanted {
        locked,
        json,
        signed_start,
        ..
    } = wanted;
    let release = wanted.is_release();
    let layout = layout_of(project);
    let header = auris_pack::header_kib(layout, project.files.target.flash_kib) / 1024;
    let flash_size = &format!("{header}MB");
    let program_limit = layout.program_limit as usize;
    let bootloader_limit = layout.bootloader_limit() as usize;
    let toolchain = Toolchain::find()?;
    show_tools(&toolchain.tools);

    ui::step(1, 3, "the program");
    let mut arguments = features(project, layout);
    let mut metadata = toolchain.metadata(&project.folder, locked, &arguments)?;
    release_shell::check_features(&Packages::new(&metadata))?;
    // Only a release asks, so this comes before the old build goes away.
    let mut chosen = None;
    if release && Packages::new(&metadata).has_feature(packages::SYSTEM, "shell") {
        let shell = release_shell::choose(project)?;
        for name in release_shell::features(shell) {
            arguments.extend(["--features".into(), format!("auris/{name}")]);
        }
        metadata = toolchain.metadata(&project.folder, locked, &arguments)?;
        chosen = Some(shell);
    }
    let project = &*project;
    let packages = Packages::new(&metadata);
    let results = packages.target_folder().join("auris");
    // A report is of a development build. The last build can be a release that somebody still wants to flash.
    let out = match (wanted.file, only_report) {
        (Some((kind, name)), _) => results.join(kind.word()).join(name),
        (None, true) => results.join("measured"),
        (None, false) => results.clone(),
    };
    let flash_file = out.join(FLASH_FILE);
    // From here on, a build that fails leaves no older program that could be taken for the new one.
    remove(&flash_file)?;
    let report_file = out.join(REPORT_FILE);
    remove(&report_file)?;
    fs::create_dir_all(&out)
        .map_err(|e| Failure::failed(format!("cannot create {}: {e}", out.display())))?;
    // A report and a build share the target folder, so they share the note about who made what is in it.
    drop_what_others_made(&toolchain, &packages.target_folder(), &results)?;
    arguments.extend(locked.then(|| LOCKED.into()));
    // The report reads names and source files from the program. They never reach the board.
    for setting in ["debug=2", "strip='none'"] {
        arguments.extend(["--config".into(), format!("profile.release.{setting}")]);
    }
    // After the old program is gone, and before the checks of the names, which would call the copy of the
    // registry a package of somebody else.
    let manifest = fs::read_to_string(project.folder.join("Cargo.toml")).unwrap_or_default();
    device_crate::check_one_copy(&metadata, &project.folder, &manifest)?;
    // For Cargo, which builds the program itself too before a test of it.
    let target = match wanted.file {
        Some((kind, name)) => [format!("--{}", kind.word()), name.to_owned()],
        None => ["--bin".to_owned(), program_of(packages.root()?)?.to_owned()],
    };
    sources::check(
        project,
        &toolchain,
        &metadata,
        &mut arguments,
        &target,
        json,
    )?;
    let system = packages.system()?;
    let root = packages.root()?;
    let name = root["name"].as_str().unwrap_or_default();
    let version = root["version"].as_str().unwrap_or_default();
    let numbers = version_numbers(version)?;
    let manifests = packages.with_metadata(root, wanted.file.is_some());
    check_packages(&manifests, project)?;
    toolchain.check_c_compiler(&packages.marked_c(&manifests))?;
    let start_key = match start_key::of(name) {
        Err(failure) if signed_start == Some(false) => {
            output::print_error(&format!(
                "warning: {}. This program is not signed",
                failure.message()
            ));
            None
        }
        key => key?,
    };
    let signed_start = signed_start == Some(true);
    let start_id = start_key.as_ref().map(Key::id);
    let built_in = match (signed_start, start_id) {
        (true, None) => return Err(no_start_key(name)),
        (on, id) => id.filter(|_| on),
    };

    let built = toolchain.build(&project.folder, &target, |cargo| {
        cargo.args(&arguments);
    })?;
    let driver = |p: &Value| packages::is_radio_driver(p, &system.folder);
    check_espressif(&packages.espressif(root, &built.for_chip, wanted.file.is_some(), driver))?;
    check_c_code(&packages.manifests(&built.with_c))?;

    ui::step(2, 3, "the bootloader");
    let bootloader = build_bootloader(&toolchain, &system, layout, built_in, &results)?;
    ui::step(3, 3, "checks and flash.bin");
    let boot = toolchain.save_image(&bootloader, flash_size, &out.join("bootloader.bin"))?;
    let app_file = out.join("app.bin");
    let compiled_program = fs::read(&built.program)
        .map_err(|e| Failure::failed(format!("cannot read {}: {e}", built.program.display())))?;
    let log_failure = |e| Failure::failed(format!("cannot read the log texts: {e}"));
    // With a log, the image is made of a copy that has the hash of the texts.
    let sealed = auris_pack::log::seal(&compiled_program).map_err(log_failure)?;
    let sealed_file = out.join("app.elf");
    if let Some(sealed) = &sealed {
        write(&sealed_file, sealed)?;
    }
    let program_file = match sealed {
        Some(_) => &sealed_file,
        None => &built.program,
    };
    let mut app = toolchain.save_image(program_file, flash_size, &app_file)?;
    let shell = auris_shell::kind_in_image(&app);
    if release {
        // Without a choice there is no feature `shell`, and then the program must have none either.
        release_shell::check(shell, chosen.or(Some(Shell::Off)))?;
    }
    let is_open = shell == Some(Kind::Open);
    if is_open && start_key.is_some() {
        output::print_error(
            "warning: this program is not signed for the start, because it has a shell that is open to whoever has the cable. `--release` makes a build without an open shell, and signs it",
        );
    }
    // Nobody can take a signed program with an open shell for a release.
    let start_key = start_key.filter(|_| !is_open);
    let start_id = start_id.filter(|_| !is_open);
    // One that is over the limit is refused below, which says by how much.
    if let Some(key) = start_key.filter(|_| app.len() <= program_limit) {
        let signed = key.sign_program(layout, &app_file.display().to_string(), &app, version);
        app = signed.map_err(|e| Failure::failed(format!("cannot sign the program: {e}")))?;
    }

    let budget = |name: &str, bytes, limit| Budget {
        name: name.into(),
        bytes,
        limit,
    };
    let compiled = packages.compiled(&built, &system.folder);
    check_layout(&compiled, layout)?;
    let program = Program::read(&toolchain, &built.program)?;
    let mut sizes = vec![
        budget("program", app.len(), program_limit),
        budget("bootloader", boot.len(), bootloader_limit),
    ];
    if program.kept != 0 {
        sizes.push(budget(KEPT, program.kept, KEPT_LIMIT));
    }
    // The names of two functions that every way to sleep and to set the time goes through, and that the compiler
    // leaves whole. scripts/project_test.sh would notice other names.
    let has = |part| program.symbols.iter().any(|s| s.name.contains(part));
    let missing = project.files.missing(
        has("auris_start_esp32::sleep::fall_asleep"),
        has("auris_start_esp32::clock::say"),
    );
    if !json {
        project::show_warnings(&missing);
    }
    let warnings = [&project.files.warnings[..], &missing].concat();
    let tools = tools_json(&toolchain.tools);
    let mut report = Report::new(&program, compiled, name, &project.files.board, sizes, tools);
    report.shell = shell.map(|kind| report::Shell {
        kind,
        control: match chosen {
            Some(Shell::Signed { control }) => control,
            _ => kind == Kind::Open,
        },
        time: kind != Kind::Open && project.files.board.clock.is_some(),
    });
    write(&report_file, report.json().as_bytes())?;
    if let Err(failure) = check_report(&report) {
        return Ok((report, Err(failure)));
    }

    let flash = pack(layout, &app_file, &boot, &app, version, numbers)?;
    // The program last, so that it is never there with an older note.
    let mut note = built_for(project, &system, name, version)
        .map(|(key, value)| (key, string(&value)))
        .to_vec();
    note.push(("release", release.to_string()));
    note.push(("shell", string(&choice_text(chosen))));
    note.push(("crc32", crc32(&flash).to_string()));
    note.push(("tools", tools_json(&toolchain.tools)));
    write(&out.join(BUILT_FOR), object(&note).as_bytes())?;
    write(&flash_file, &flash)?;
    let image = Image {
        name: name.into(),
        version: version.into(),
        folder: out,
        flash,
        layout,
        tools: tools_json(&toolchain.tools),
        release,
    };

    // Each build has its own file, so that a board with an older one can still be read.
    let texts = Texts::of_program(&compiled_program, &app).map_err(log_failure)?;
    let log_file = texts.map(|texts| {
        let folder = image.folder.join(log::FOLDER);
        let file = folder.join(texts.file_name());
        fs::create_dir_all(&folder)
            .map_err(|e| Failure::failed(format!("cannot create {}: {e}", folder.display())))?;
        write(&file, texts.to_file().as_bytes())?;
        Ok(file)
    });
    let log_file: Option<PathBuf> = log_file.transpose()?;
    if log_file.is_some() && !auris_pack::log::is_sent(&app) {
        output::print_error(
            "warning: this program has log messages, and no thread that sends them. Add a thread that calls `auris::log::over_cable`",
        );
    }
    let id = id_text(Sha256::digest(&app).first_chunk().expect("it is longer"));
    if json {
        let text = object(&[
            ("ok", "true".into()),
            ("name", string(name)),
            ("version", string(version)),
            ("build_id", string(&id)),
            ("profile", string(project.files.profile.id)),
            ("flash_size", string(project.files.flash_size.id)),
            ("target", string(project.target())),
            ("program_bytes", app.len().to_string()),
            ("program_limit", program_limit.to_string()),
            ("bootloader_bytes", boot.len().to_string()),
            (
                "start_key",
                start_id.map_or("null".into(), |id| string(&start_key::short(&id))),
            ),
            ("signed_start", signed_start.to_string()),
            ("release", release.to_string()),
            ("shell", string(release_shell::word(shell))),
            ("open_shell", is_open.to_string()),
            (
                "log_texts",
                log_file.map_or("null".into(), |file| string(&file.display().to_string())),
            ),
            ("flash_file", string(&flash_file.display().to_string())),
            ("warnings", problems_json(&warnings)),
            ("report", report.json()),
        ]);
        return Ok((report, Ok((image, text))));
    }
    let clock = project.files.board.clock.as_ref();
    let zone = clock.and_then(|clock| clock.zone_in_words());
    let shown = flash_file.strip_prefix(here).unwrap_or(&flash_file);
    let text = format!(
        "Built {name} {version}\n{}  profile     {}\n  target      {}\n  program     {} of {} KiB\n  bootloader  {} of {} KiB\n  build ID    {id}\n{}{}{}{}  for flash   {}",
        if release {
            "  build       release\n"
        } else {
            ""
        },
        project.files.profile_name(),
        project.target(),
        app.len().div_ceil(1024),
        program_limit / 1024,
        boot.len().div_ceil(1024),
        bootloader_limit / 1024,
        start_id.map_or(String::new(), |id| format!(
            "  signed      with start key {}\n",
            start_key::short(&id)
        )),
        release_shell::text(shell).map_or(String::new(), |text| format!("  shell       {text}\n")),
        zone.map_or(String::new(), |zone| format!("  time zone   {zone}\n")),
        log_file.map_or(String::new(), |file| format!(
            "  log texts   {}\n",
            file.strip_prefix(here).unwrap_or(&file).display()
        )),
        shown.display()
    );
    Ok((report, Ok((image, text))))
}

/// The result of an earlier build, if it still fits the project. For a release, it must not have an open
/// shell.
pub fn existing(locked: bool, release: bool) -> Result<Image, Failure> {
    let here = project::here()?;
    let project = project::find(&here)?;
    let layout = layout_of(&project);
    let toolchain = Toolchain::find()?;
    let metadata = toolchain.metadata(&project.folder, locked, &features(&project, layout))?;
    let packages = Packages::new(&metadata);
    let system = packages.system()?;
    let root = packages.root()?;
    let name = root["name"].as_str().unwrap_or_default();
    let version = root["version"].as_str().unwrap_or_default();

    const AGAIN: &str = "Leave out --no-build to build it again";
    let folder = packages.target_folder().join("auris");
    let file = folder.join(FLASH_FILE);
    let flash = fs::read(&file)
        .map_err(|e| Failure::failed(format!("cannot read {}: {e}. {AGAIN}", file.display())))?;
    // A missing or broken note fits nothing.
    let note = fs::read(folder.join(BUILT_FOR)).unwrap_or_default();
    let note: Value = serde_json::from_slice(&note).unwrap_or_default();
    for (key, now) in built_for(&project, &system, name, version) {
        let then = note[key].as_str().unwrap_or("unknown");
        if then != now {
            return Err(Failure::failed(format!(
                "{} was built for another project or other settings: {key} was {then}, and is {now} now. {AGAIN}",
                file.display()
            )));
        }
    }
    if note["crc32"] != crc32(&flash) {
        return Err(Failure::failed(format!(
            "{} is damaged: it has changed since the build. {AGAIN}",
            file.display()
        )));
    }
    let was_release = note["release"] == true;
    let (then, now) = (&note["shell"], choice_text(project.files.shell));
    // A program without the feature `shell` has nothing to choose, and the note says so.
    if was_release && *then != choice_text(None) && *then != now {
        return Err(Failure::failed(format!(
            "{} is a release with another choice for the shell in auris.toml: it was {}, and is {now} now. {AGAIN}",
            file.display(),
            then.as_str().unwrap_or("unknown")
        )));
    }
    show_makers(&note["tools"], &toolchain);
    let image = Image {
        name: name.into(),
        version: version.into(),
        folder,
        flash,
        layout,
        release: was_release,
        tools: note["tools"].to_string(),
    };
    if release {
        let check = release_shell::check(image.shell(), None);
        check.map_err(|failure| failure.with_hint(AGAIN))?;
    }
    Ok(image)
}

/// What a release was told to do with the shell.
fn choice_text(shell: Option<Shell>) -> String {
    shell.map_or("not chosen".into(), |shell| shell.to_string())
}

/// Says which tools made an image that is there already, if that is not what everybody expects.
fn show_makers(made: &Value, toolchain: &Toolchain) {
    let now: Value = serde_json::from_str(&tools_json(&toolchain.tools)).unwrap_or_default();
    let Some(list) = made.as_array() else {
        output::print_error(
            "Nothing says which tools made this build. It is from an older `auris`",
        );
        return;
    };
    let version = |tool: &Value| {
        let version = tool["version"].as_str().unwrap_or("unknown");
        crate::toolchain::with_gcc(version, tool["gcc"].as_str())
    };
    let who = |tool: &Value| {
        let name = TOOLS.into_iter().find(|t| tool["name"] == t.id());
        let by = tool["chosen_by"].as_str().and_then(By::parse);
        let given_as = tool["given_as"].as_str().unwrap_or("version");
        match (name, by) {
            (Some(name), Some(by)) => choice::who(name, by, given_as),
            _ => "chosen by something that this `auris` does not know".into(),
        }
    };
    for tool in list {
        let name = tool["name"].as_str().unwrap_or("unknown");
        let made = format!("{name} {}, {}", version(tool), who(tool));
        if tool["override"] == true || tool["tested"] == false {
            output::print_error(&format!("This build was made with {made}"));
        }
        let now = now
            .as_array()
            .into_iter()
            .flatten()
            .find(|t| t["name"] == name);
        // An override counts also with the same version, because it can be another program, and `flash`
        // runs the one of now.
        let differs = |now: &&Value| {
            let is_override = tool["override"] == true || now["override"] == true;
            version(now) != version(tool) || (is_override && who(now) != who(tool))
        };
        if let Some(now) = now.filter(differs) {
            output::print_error(&format!(
                "warning: this build was made with {made}. The choice is {}, {} now. Leave out --no-build to build it again",
                version(now),
                who(now)
            ));
        }
    }
}

/// Cargo compiles again after a change of the Rust compiler, but does not see another GCC. What that has
/// compiled and linked would stay. So everything for the chip goes, if other tools made it.
fn drop_what_others_made(toolchain: &Toolchain, target: &Path, out: &Path) -> Result<(), Failure> {
    let file = out.join(MADE_WITH);
    let now = toolchain.identity();
    let before = fs::read_to_string(&file);
    if before.as_ref().is_ok_and(|before| *before == now) {
        return Ok(());
    }
    let folders = [
        target.join(TRIPLE),
        out.join(BOOTLOADER_FOLDER).join(TRIPLE),
    ];
    let old: Vec<_> = folders.iter().filter(|folder| folder.exists()).collect();
    if !old.is_empty() {
        output::print_error(match before {
            Ok(_) => {
                "The compiler or its GCC is not the one of the last build, so everything for the chip is built again"
            }
            Err(_) => {
                "Nothing says which compiler made the last build, so everything for the chip is built again"
            }
        });
    }
    for folder in old {
        fs::remove_dir_all(folder)
            .map_err(|e| Failure::failed(format!("cannot remove {}: {e}", folder.display())))?;
    }
    write(&file, now.as_bytes())
}

pub fn no_start_key(name: &str) -> Failure {
    Failure::failed(format!(
        "signed start needs a start key, and this computer has none for {name}. `auris start-key` makes one"
    ))
}

/// The start of the hash of a program, which its crash records have too.
pub fn id_text(id: &[u8; 8]) -> String {
    format!("{:016x}", u64::from_be_bytes(*id))
}

/// What has to be the same for `flash --no-build`.
fn built_for(
    project: &Project,
    system: &System,
    name: &str,
    version: &str,
) -> [(&'static str, String); 5] {
    [
        ("name", name.into()),
        ("version", version.into()),
        ("profile", project.files.profile_name()),
        ("target", project.target().into()),
        ("auris", system.source.clone()),
    ]
}

pub fn layout_of(project: &Project) -> &'static FlashLayout {
    let name = project.files.flash_size.layout;
    FlashLayout::named(name).unwrap_or_else(|| panic!("there is no flash layout {name}"))
}

/// What Cargo needs to build for this layout. `package` has a feature with the name of each,
/// except for Micro, whose layout needs none.
fn feature(package: &str, layout: &FlashLayout) -> Vec<String> {
    match layout.name {
        "micro" => Vec::new(),
        name => vec!["--features".into(), format!("{package}/{name}")],
    }
}

/// What a program needs beside that: a service in auris.toml that is a part of `auris`.
fn features(project: &Project, layout: &FlashLayout) -> Vec<String> {
    let mut features = feature("auris", layout);
    if let Some(sleep) = &project.files.board.sleep {
        let feature = if sleep.uses_light() {
            "light-sleep"
        } else {
            "sleep"
        };
        features.extend(["--features".into(), format!("auris/{feature}")]);
        if !sleep.times.is_empty() {
            features.extend(["--features".into(), "auris/schedule".into()]);
        }
    }
    if project.files.board.clock.is_some() {
        features.extend(["--features".into(), "auris/clock".into()]);
    }
    if !project.files.storage.volumes.is_empty() {
        features.extend(["--features".into(), "auris/storage".into()]);
    }
    features
}

/// A feature in Cargo.toml could choose another layout than auris.toml. Such a program would look
/// for its slot and its crash records in the wrong places.
fn check_layout(compiled: &[Package], layout: &FlashLayout) -> Result<(), Failure> {
    let chip = compiled.iter().filter(|p| p.name == CHIP);
    let other = chip
        .flat_map(|p| &p.features)
        .find(|f| **f != layout.name && FlashLayout::named(f).is_some());
    match other {
        None => Ok(()),
        Some(name) => Err(Failure::failed(format!(
            "a Cargo.toml asks for the flash layout {name}, but auris.toml says {}. Remove the feature {name} there. auris.toml alone chooses the layout",
            layout.name
        ))),
    }
}

fn version_numbers(version: &str) -> Result<[u16; 3], Failure> {
    auris_pack::parse_version(version).map_err(|_| {
        Failure::failed(format!(
            "the version {version} in Cargo.toml does not fit. Use three plain numbers up to 65535, such as 1.2.3"
        ))
    })
}

pub fn write(file: &Path, bytes: &[u8]) -> Result<(), Failure> {
    fs::write(file, bytes)
        .map_err(|e| Failure::failed(format!("cannot write {}: {e}", file.display())))
}

fn remove(file: &Path) -> Result<(), Failure> {
    match fs::remove_file(file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(Failure::failed(format!(
            "cannot remove the old {}: {e}",
            file.display()
        ))),
        _ => Ok(()),
    }
}

/// The name of the one program in this package.
pub fn program_of(package: &Value) -> Result<&str, Failure> {
    let targets = package["targets"].as_array().into_iter().flatten();
    let is_program = |t: &&Value| t["kind"].as_array().is_some_and(|k| k[0] == "bin");
    let names: Vec<_> = targets
        .filter(is_program)
        .filter_map(|t| t["name"].as_str())
        .collect();
    match names[..] {
        [name] => Ok(name),
        [] => Err(Failure::failed(
            "the project has no program. Add src/main.rs",
        )),
        _ => Err(Failure::failed(format!(
            "the project has {} programs: {}. A board runs one, so keep one [[bin]] in Cargo.toml",
            names.len(),
            names.join(", ")
        ))),
    }
}

/// What the packages of the program say about themselves. Before Cargo compiles or runs any of them.
pub fn check_packages(manifests: &[&str], project: &Project) -> Result<(), Failure> {
    let open = |file: &str| fs::read_to_string(file).map_err(|e| e.to_string());
    let files = &project.files;
    refuse(auris_board::check_packages(
        manifests,
        open,
        &files.target,
        files.profile,
    ))
}

/// Only the finished build shows which packages contain C. These do, and have to say so.
fn check_c_code(manifests: &[&str]) -> Result<(), Failure> {
    let mut problems = Vec::new();
    for file in manifests {
        let text = fs::read_to_string(file)
            .map_err(|e| Failure::failed(format!("cannot read {file}: {e}")))?;
        problems.extend(auris_board::check_c_code(file, text));
    }
    refuse(problems)
}

pub fn refuse(problems: Vec<auris_board::Problem>) -> Result<(), Failure> {
    if problems.is_empty() {
        return Ok(());
    }
    let failure = Failure::failed(auris_board::lines(&problems));
    Err(failure.with_field("problems", problems_json(&problems)))
}

/// `found` leaves out what the radio driver may use.
fn check_espressif(found: &[Espressif]) -> Result<(), Failure> {
    if found.is_empty() {
        return Ok(());
    }
    let list: Vec<_> = found
        .iter()
        .map(|e| format!("{} (used by {})", e.name, e.used_by))
        .collect();
    Err(Failure::failed(format!(
        "the program contains Espressif packages that are not allowed: {}. Remove them from the dependencies",
        list.join(", ")
    )))
}

/// Builds the bootloader from the same Auris that the program uses.
fn build_bootloader(
    toolchain: &Toolchain,
    system: &System,
    layout: &FlashLayout,
    start_key: Option<[u8; 32]>,
    out: &Path,
) -> Result<PathBuf, Failure> {
    let program = ["--bin".to_owned(), BOOTLOADER.to_owned()];
    let built = toolchain.build(&system.folder, &program, |cargo| {
        cargo.args(["--locked", "--package", BOOTLOADER, "-Zbuild-std=core"]);
        cargo.args(feature(CHIP, layout));
        // Keeps the paths of this computer out.
        cargo.args([
            "-Ztrim-paths",
            "--config",
            "profile.release.trim-paths='all'",
        ]);
        cargo.arg("--target-dir").arg(out.join(BOOTLOADER_FOLDER));
        cargo.env_remove("AURIS_START_KEY");
        if let Some(id) = start_key {
            cargo.args(["--features", &format!("{BOOTLOADER}/signed-start")]);
            let id: String = id.iter().map(|b| format!("{b:02x}")).collect();
            cargo.env("AURIS_START_KEY", id);
        }
        for (name, _) in env::vars_os() {
            if name.to_str().is_some_and(changes_code) {
                cargo.env_remove(name);
            }
        }
    })?;
    let metadata = toolchain.metadata(&system.folder, true, &[])?;
    let packages = Packages::new(&metadata);
    let root = packages.by_name(BOOTLOADER).unwrap_or(&Value::Null);
    let found = packages.espressif(root, &built.for_chip, false, |_| false);
    if found.is_empty() {
        return Ok(built.program);
    }
    let names: Vec<_> = found.iter().map(|e| e.name.as_str()).collect();
    Err(Failure::failed(format!(
        "the bootloader contains Espressif packages: {}. This is a fault in Auris, not in your project",
        names.join(", ")
    )))
}

/// Whether Cargo takes compiler flags or optimisation settings from this variable. They are
/// meant for the program. The bootloader has to stay the one of the release.
fn changes_code(variable: &str) -> bool {
    ["RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS"].contains(&variable)
        || ["CARGO_TARGET_XTENSA_ESP32_NONE_ELF_", "CARGO_PROFILE_"]
            .iter()
            .any(|start| variable.starts_with(start))
}

fn check_report(report: &Report) -> Result<(), Failure> {
    let unwanted: Vec<_> = report.extras.iter().filter(|e| e.is_unwanted()).collect();
    if !unwanted.is_empty() {
        let list: Vec<_> = unwanted
            .iter()
            .map(|e| format!("{} code ({})", e.name, e.found.join(", ")))
            .collect();
        return Err(Failure::failed(format!(
            "the build compiled code for the program that nothing in the project asks for: {}. Remove the package that brings it. If the program needs it, name that package in Cargo.toml, or for the ADC add its device to the board file",
            list.join(", ")
        )));
    }
    check_budgets(&report.budgets)
}

fn check_budgets(budgets: &[Budget]) -> Result<(), Failure> {
    let over: Vec<_> = budgets
        .iter()
        .filter_map(|b| {
            Some(format!(
                "the {} is {} KiB, but the limit is {} KiB. Make it {} bytes smaller",
                b.name,
                b.bytes.div_ceil(1024),
                b.limit / 1024,
                b.over()?
            ))
        })
        .collect();
    if over.is_empty() {
        return Ok(());
    }
    Err(Failure::budget(over.join(". ")))
}

/// Puts everything where it belongs in flash, and lets the bootloader's own code choose.
fn pack(
    layout: &FlashLayout,
    app_file: &Path,
    boot: &[u8],
    app: &[u8],
    version: &str,
    numbers: [u16; 3],
) -> Result<Vec<u8>, Failure> {
    let failed = |e: Box<dyn std::error::Error>| Failure::failed(e.to_string());
    let record = auris_pack::record(
        layout,
        &app_file.display().to_string(),
        app.to_vec(),
        version,
    );
    let flash =
        auris_pack::flash_image(layout, boot, app, &record.map_err(failed)?).map_err(failed)?;
    let choice = FlashFile::padded(layout, flash.clone())
        .reset()
        .map_err(failed)?
        .choice;
    if choice.slot != Slot::A || choice.image.version != numbers {
        return Err(Failure::failed(format!(
            "the bootloader would start something else: {choice:?}. This is a fault in Auris"
        )));
    }
    Ok(flash)
}

#[cfg(test)]
mod tests {
    use auris_board::PROFILES;
    use auris_pack::layout;
    use serde_json::json;

    use super::*;

    fn espressif(name: &str, used_by: &str) -> Espressif {
        Espressif {
            name: name.into(),
            used_by: used_by.into(),
        }
    }

    #[test]
    fn espressif_code_is_refused() {
        assert!(check_espressif(&[]).is_ok());
        // Also when Auris itself brings it.
        let found = [
            espressif("esp-hal", "auris-start-esp32"),
            espressif("esp-println", "device"),
        ];
        let error = format!("{:?}", check_espressif(&found).unwrap_err());
        assert!(error.contains("code: 1"), "{error}");
        assert!(
            error.contains("esp-hal (used by auris-start-esp32), esp-println (used by device)"),
            "{error}"
        );
    }

    #[test]
    fn a_program_over_the_limit_is_refused() {
        let check = |layout: &FlashLayout, program, bootloader| {
            let budget = |name: &str, bytes, limit| Budget {
                name: name.into(),
                bytes,
                limit,
            };
            check_budgets(&[
                budget("program", program, layout.program_limit as usize),
                budget("bootloader", bootloader, layout.bootloader_limit() as usize),
            ])
        };
        for (layout, limit, bootloader) in [
            (layout::MICRO, 720_896, 49_152),
            (layout::LITE_1M, 454_656, 49_152),
            (layout::LITE_512K, 192_512, 49_152),
            (layout::NANO, 192_512, 32_768),
        ] {
            assert!(check(&layout, limit, bootloader).is_ok(), "{}", layout.name);
            assert!(check(&layout, limit + 1, bootloader).is_err());
            assert!(check(&layout, limit, bootloader + 1).is_err());
        }
        for (layout, program, bootloader, message) in [
            (
                layout::LITE_512K,
                192_516,
                49_152,
                "the program is 189 KiB, but the limit is 188 KiB. Make it 4 bytes smaller",
            ),
            (
                layout::MICRO,
                720_900,
                49_152,
                "the program is 705 KiB, but the limit is 704 KiB. Make it 4 bytes smaller",
            ),
            (
                layout::MICRO,
                720_896,
                49_153,
                "the bootloader is 49 KiB, but the limit is 48 KiB. Make it 1 bytes smaller",
            ),
            (
                layout::NANO,
                192_512,
                32_772,
                "the bootloader is 33 KiB, but the limit is 32 KiB. Make it 4 bytes smaller",
            ),
        ] {
            let error = format!("{:?}", check(&layout, program, bootloader).unwrap_err());
            assert!(error.contains("code: 4"), "{error}");
            assert!(error.contains(message), "{error}");
        }
    }

    #[test]
    fn every_size_has_its_layout() {
        let sizes: Vec<_> = PROFILES.iter().flat_map(|p| p.sizes).collect();
        assert_eq!(sizes.len(), layout::ALL.len());
        for size in sizes {
            let layout = FlashLayout::named(size.layout).unwrap();
            assert_eq!(layout.size, size.kib * 1024, "{}", size.layout);
            assert_eq!(auris_board::flash_kib(size.id), Some(size.kib));
            let volumes = layout.volumes.map_or(0, |part| part.size());
            assert_eq!(volumes, size.volumes_kib * 1024, "{}", size.layout);
        }
    }

    #[test]
    fn a_layout_from_cargo_toml_is_refused() {
        let chip = |features: &[&str]| Package {
            name: CHIP.into(),
            features: features.iter().map(|f| (*f).into()).collect(),
            ..Package::default()
        };
        assert!(check_layout(&[chip(&[])], &layout::MICRO).is_ok());
        assert!(check_layout(&[chip(&["lite-1m"])], &layout::LITE_1M).is_ok());
        assert!(check_layout(&[chip(&["nano"])], &layout::NANO).is_ok());
        assert!(check_layout(&[chip(&["nano"])], &layout::MICRO).is_err());
        for (layout, expected) in [
            (layout::MICRO, "says micro"),
            (layout::LITE_512K, "says lite-512k"),
        ] {
            let error = check_layout(&[chip(&["default", "lite-1m"])], &layout).unwrap_err();
            assert!(error.message().contains("the flash layout lite-1m"));
            assert!(error.message().contains(expected));
        }
    }

    #[test]
    fn a_project_has_one_program() {
        let package = |targets: &[(&str, &str)]| {
            let targets: Vec<_> = targets
                .iter()
                .map(|(kind, name)| json!({"kind": [kind], "name": name}))
                .collect();
            json!({ "targets": targets })
        };
        let one = package(&[("lib", "device"), ("bin", "pump"), ("example", "x")]);
        assert_eq!(program_of(&one).unwrap(), "pump");
        for (targets, message) in [
            (package(&[("lib", "device")]), "has no program"),
            (package(&[("bin", "a"), ("bin", "b")]), "2 programs: a, b"),
        ] {
            let error = format!("{:?}", program_of(&targets).unwrap_err());
            assert!(error.contains(message), "{error}");
        }
    }
}
