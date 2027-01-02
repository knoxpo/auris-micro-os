//! `auris test` and `auris bench`: builds each file of `tests/` or `benches/` as a whole program, puts
//! it on the board or into the emulator, and reads what it prints. proposals/test-and-bench.md says why.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::Ordering,
    thread::sleep,
    time::{Duration, Instant},
};

use toml_edit::{DocumentMut, Item};

use crate::{
    build::{self, Extra, Image, Wanted},
    clock,
    commands::{Options, did_you_mean},
    emulator::{self, Emulator},
    flash, lock,
    log::{self, Decoder, Part, Places},
    monitor::{self, STOP},
    output::{self, Failure, array, object, print_error, string},
    port,
    project::{self, Project},
    report::Report,
    serial::{self, Serial},
    toolchain,
};

/// How long one file may take, without --seconds.
const SECONDS: u64 = 60;
/// What comes after the last line, or after a crash, that is still worth reading.
const AFTER_END: Duration = Duration::from_millis(300);
const AFTER_CRASH: Duration = Duration::from_millis(1000);
/// How every start of the chip begins.
const BANNER: &str = "Auris bootloader ";
/// What a program prints before it restarts on purpose, as scripts/test_log.py has it.
const RESTARTING: &str = "     restarting";
const EMULATOR: &str = "emulator, not hardware";

pub fn test(options: &Options, json: bool) -> Result<String, Failure> {
    run(Extra::Test, options, json)
}

pub fn bench(options: &Options, json: bool) -> Result<String, Failure> {
    run(Extra::Bench, options, json)
}

fn folder_of(kind: Extra) -> &'static str {
    match kind {
        Extra::Test => "tests",
        Extra::Bench => "benches",
    }
}

/// Where the program runs.
enum Place {
    Board(PathBuf),
    Emulator(PathBuf),
}

fn run(kind: Extra, options: &Options, json: bool) -> Result<String, Failure> {
    let seconds = match options.value("--seconds") {
        None => SECONDS,
        Some(value) => value
            .parse()
            .ok()
            .filter(|seconds| (1..1 << 32).contains(seconds))
            .ok_or_else(|| {
                Failure::usage(format!("--seconds {value} is not a whole number above 0"))
            })?,
    };
    let in_emulator = options.has("--emulator");
    if in_emulator && options.has("--port") {
        return Err(Failure::usage(
            "--emulator needs no board, so --port does not go with it",
        ));
    }
    let locked = options.has("--locked");
    let here = project::here()?;
    let folder = project::need_folder(&here)?;
    let files = chosen(kind, folder, options.word.as_deref())?;
    check_build_script(kind, folder)?;
    let command = format!("auris {}", kind.word());

    // Everything that can be missing, before a build.
    let place = match in_emulator {
        true => Place::Emulator(emulator::find()?),
        false => Place::Board(match options.value("--port") {
            None => port::ask()?,
            port => port::choose(port)?,
        }),
    };
    let project = project::find_to_build(&here, locked, false)?;
    let mut held = None;
    let mut signed_start = None;
    if let Place::Board(port) = &place {
        if !lock::is_taken(port) {
            port::check_free(port)?;
        }
        held = Some(lock::take(port, &command)?);
        // As `auris flash` does, so that signed start is not turned off unasked.
        signed_start = Some(flash::on_board(port, &project)?);
        print_error(&format!(
            "`{command}` writes over the program on the board on {}. It may use the data that the project stores there, and it drives the pins of the board file. `auris flash` puts the program back",
            port.display()
        ));
    }

    let mut results = Vec::new();
    for name in &files {
        let (image, _, report) = build::build(Wanted {
            file: Some((kind, name)),
            locked,
            json,
            signed_start,
            release: false,
        })
        .map_err(|failure| failure.with_hint(&format!("This was {}/{name}", folder_of(kind))))?;
        if !json {
            output::print(&match &place {
                Place::Board(port) => format!("{name}: on the board at {}", port.display()),
                Place::Emulator(_) => format!("{name}: in the emulator"),
            });
        }
        let heard = match &place {
            Place::Board(port) => on_board(port, &image, &command, kind, seconds, json)?,
            Place::Emulator(program) => in_the_emulator(program, &image, kind, seconds, json)?,
        };
        let mut verdict = judge(kind, &heard.lines, seconds, heard.ended.as_deref());
        if !heard.outside_kept {
            verdict
                .problems
                .push("something behind the flash layout was written".into());
        }
        let stored = match kind {
            Extra::Bench if verdict.problems.is_empty() => {
                Some(store(&project, name, &image, &report, &verdict.results)?)
            }
            _ => None,
        };
        if !json {
            output::print(&match verdict.problems.is_empty() {
                true => format!("{name}: ok"),
                false => format!("{name}: FAILED: {}", verdict.problems.join(". ")),
            });
            if let Some(file) = &stored {
                output::print(&format!("stored in {}", shown(file, folder)));
            }
        }
        results.push((name.clone(), verdict, stored));
    }
    drop(held);
    summary(kind, &results, in_emulator, folder, json)
}

fn shown(file: &Path, folder: &Path) -> String {
    file.strip_prefix(folder)
        .unwrap_or(file)
        .display()
        .to_string()
}

fn summary(
    kind: Extra,
    results: &[(String, Verdict, Option<PathBuf>)],
    in_emulator: bool,
    folder: &Path,
    json: bool,
) -> Result<String, Failure> {
    let count = |part: fn(&Verdict) -> usize| -> usize { results.iter().map(|r| part(&r.1)).sum() };
    let failed = results.iter().filter(|r| !r.1.problems.is_empty()).count();
    let strings = |list: &[String]| array(list.iter().map(|text| string(text)));
    let files = array(results.iter().map(|(name, verdict, stored)| {
        let mut fields = vec![
            ("name", string(name)),
            ("ok", verdict.problems.is_empty().to_string()),
            ("problems", strings(&verdict.problems)),
        ];
        match kind {
            Extra::Test => fields.extend([
                ("passed", strings(&verdict.passed)),
                ("failed", strings(&verdict.failed)),
                ("skipped", strings(&verdict.skipped)),
            ]),
            Extra::Bench => fields.extend([
                ("results", strings(&verdict.results)),
                (
                    "file",
                    stored
                        .as_ref()
                        .map_or("null".into(), |file| string(&shown(file, folder))),
                ),
            ]),
        }
        object(&fields)
    }));
    let key = folder_of(kind);
    let emulated = if in_emulator { EMULATOR } else { "" };
    if failed > 0 {
        let mut message = format!("{failed} of {} in {key}/ failed", results.len());
        if in_emulator {
            message += &format!(" ({EMULATOR})");
        }
        return Err(Failure::failed(message)
            .with_field(key, files)
            .with_field("emulator", in_emulator.to_string()));
    }
    if json {
        return Ok(object(&[
            ("ok", "true".into()),
            ("emulator", in_emulator.to_string()),
            (key, files),
        ]));
    }
    if kind == Extra::Bench {
        return Ok(String::new());
    }
    let totals = format!(
        "{} passed, {} failed, {} skipped",
        count(|v| v.passed.len()),
        count(|v| v.failed.len()),
        count(|v| v.skipped.len())
    );
    Ok(match emulated {
        "" => totals,
        _ => format!("{totals}\n{emulated}"),
    })
}

/// The files to run, in the order of their names: all, or the one that is named. Each has to have its
/// lines in Cargo.toml, because Cargo would build it for the test framework of a computer otherwise.
fn chosen(kind: Extra, folder: &Path, wanted: Option<&str>) -> Result<Vec<String>, Failure> {
    let manifest = fs::read_to_string(folder.join("Cargo.toml"))
        .map_err(|e| Failure::failed(format!("cannot read Cargo.toml: {e}")))?;
    let files = files(kind, folder, &manifest)?;
    let (word, place) = (kind.word(), folder_of(kind));
    if files.is_empty() {
        return Err(Failure::usage(format!(
            "there is no {word} here. Put a program into {place}/<name>.rs, and into Cargo.toml:\n\n{}",
            lines(kind, "<name>")
        )));
    }
    let names: Vec<_> = match wanted {
        None => files.iter().collect(),
        Some(name) => {
            let found = files.iter().filter(|file| file.0 == name);
            let found: Vec<_> = found.collect();
            if found.is_empty() {
                let known: Vec<_> = files.iter().map(|file| file.0.as_str()).collect();
                return Err(Failure::usage(format!(
                    "there is no {word} {name}.{} There is {}",
                    did_you_mean(name, known.iter().copied()),
                    known.join(", ")
                )));
            }
            found
        }
    };
    if let Some((name, _)) = names.iter().find(|file| !file.1) {
        return Err(Failure::usage(format!(
            "{place}/{name} needs these lines in Cargo.toml, because it brings its own start:\n\n{}",
            lines(kind, name)
        )));
    }
    Ok(names.into_iter().map(|file| file.0.clone()).collect())
}

fn lines(kind: Extra, name: &str) -> String {
    format!("[[{}]]\nname = \"{name}\"\nharness = false", kind.word())
}

/// The name of each test or bench that Cargo knows, and whether it has `harness = false`.
fn files(kind: Extra, folder: &Path, manifest: &str) -> Result<Vec<(String, bool)>, Failure> {
    let manifest: DocumentMut = manifest
        .parse()
        .map_err(|e| Failure::failed(format!("cannot read Cargo.toml: {e}")))?;
    let place = folder.join(folder_of(kind));
    let mut found = Vec::new();
    // The files that an entry names.
    let mut taken = Vec::new();
    let entries = manifest.get(kind.word()).and_then(Item::as_array_of_tables);
    for entry in entries.into_iter().flatten() {
        let text = |key| entry.get(key).and_then(Item::as_str);
        let Some(name) = text("name") else {
            return Err(Failure::failed(format!(
                "a [[{}]] in Cargo.toml has no name",
                kind.word()
            )));
        };
        match text("path") {
            Some(path) => taken.push(folder.join(path)),
            None => taken.extend([
                place.join(format!("{name}.rs")),
                place.join(name).join("main.rs"),
            ]),
        }
        let harness = entry.get("harness").and_then(Item::as_bool);
        found.push((name.to_owned(), harness == Some(false)));
    }
    for file in fs::read_dir(&place).into_iter().flatten().flatten() {
        let path = file.path();
        let (program, name) = match path.is_dir() {
            true => (path.join("main.rs"), path.file_name()),
            false => (path.clone(), path.file_stem()),
        };
        let is_program = program.extension().is_some_and(|end| end == "rs") && program.is_file();
        if let Some(name) = name.and_then(|name| name.to_str())
            && is_program
            && !taken.contains(&program)
        {
            found.push((name.to_owned(), false));
        }
    }
    found.sort();
    Ok(found)
}

/// The linker settings of a project that was made before `auris test` reach only the program.
fn check_build_script(kind: Extra, folder: &Path) -> Result<(), Failure> {
    let script = fs::read_to_string(folder.join("build.rs")).unwrap_or_default();
    let has = |of: &str| script.contains(&format!("rustc-link-arg{of}="));
    let own = match kind {
        Extra::Test => "-tests",
        Extra::Bench => "-benches",
    };
    if has("-bins") && !has("") && !has(own) {
        return Err(Failure::failed(format!(
            "build.rs passes the linker settings only to the program, and not to {}/. Write cargo:rustc-link-arg= there, in place of cargo:rustc-link-arg-bins=",
            folder_of(kind)
        )));
    }
    Ok(())
}

/// What one run printed.
struct Heard {
    lines: Vec<String>,
    /// Whether nothing was written behind the flash layout, which only the emulator can say.
    outside_kept: bool,
    /// What the emulator said, if it ended by itself.
    ended: Option<String>,
}

/// Collects lines, shows them, and knows when to stop.
struct Listener {
    kind: Extra,
    lines: Vec<String>,
    /// The start of a line.
    open: Vec<u8>,
    /// How many lines are shown, or left out: those of the ROM and the bootloader, before the program.
    shown: usize,
    /// Whether the program has started.
    is_on: bool,
    starts: usize,
    /// Whether the program has said that it restarts.
    is_announced: bool,
    /// After a restart that was not planned, the rest says nothing new. A crash at every start
    /// would go on until the limit.
    is_over: bool,
    end: Instant,
    json: bool,
}

impl Listener {
    fn new(kind: Extra, seconds: u64, json: bool) -> Self {
        Self {
            kind,
            lines: Vec::new(),
            open: Vec::new(),
            shown: 0,
            is_on: false,
            starts: 0,
            is_announced: false,
            is_over: false,
            end: Instant::now() + Duration::from_secs(seconds),
            json,
        }
    }

    fn goes_on(&self) -> bool {
        Instant::now() < self.end && !STOP.load(Ordering::Relaxed)
    }

    fn take(&mut self, parts: Vec<Part>) {
        for part in parts {
            for byte in part.into_bytes() {
                match byte {
                    b'\n' => self.line(),
                    b'\r' => {}
                    byte => self.open.push(byte),
                }
            }
        }
    }

    fn line(&mut self) {
        let line = String::from_utf8_lossy(&std::mem::take(&mut self.open)).into_owned();
        if self.is_over {
            return;
        }
        if line.starts_with(BANNER) {
            self.is_over = self.starts > 0 && !self.is_announced;
            (self.starts, self.is_announced) = (self.starts + 1, false);
        }
        self.is_announced |= line == RESTARTING;
        let stop = if is_last(self.kind, &line) {
            Some(AFTER_END)
        } else if self.is_over {
            Some(Duration::ZERO)
        } else if is_crash(&line) {
            Some(AFTER_CRASH)
        } else {
            None
        };
        if let Some(after) = stop {
            self.end = self.end.min(Instant::now() + after);
        }
        self.lines.push(line);
        if self.is_on {
            self.show();
        } else if self.starts > 0
            && self
                .lines
                .last()
                .is_some_and(|line| line.starts_with("slot "))
        {
            // The last line of the bootloader. Without it, everything is shown in the end.
            self.shown = self.lines.len();
            self.is_on = true;
        }
    }

    fn show(&mut self) {
        // If nobody reads it any more, the run still counts.
        for line in &self.lines[self.shown..] {
            if !self.json {
                let _ = writeln!(io::stdout(), "{line}");
            }
        }
        self.shown = self.lines.len();
    }

    fn finish(mut self) -> Result<Vec<String>, Failure> {
        if !self.open.is_empty() {
            self.line();
        }
        self.show();
        if STOP.load(Ordering::Relaxed) {
            return Err(Failure::interrupted("stopped with Ctrl-C"));
        }
        Ok(self.lines)
    }
}

fn decoder(image: &Image) -> Result<Decoder, Failure> {
    Ok(Decoder::new(
        Places::new(None)?.first(image.folder.join(log::FOLDER)),
    ))
}

fn on_board(
    port: &Path,
    image: &Image,
    command: &str,
    kind: Extra,
    seconds: u64,
    json: bool,
) -> Result<Heard, Failure> {
    // Without a restart, so that the program starts once, when somebody listens.
    flash::write_all(image, port, command, "no-reset")?;
    port::check_free(port)?;
    serial::on_ctrl_c(&STOP);
    let lost = |e: io::Error| monitor::lost(port, &e);
    let mut serial = Serial::open(port)?;
    monitor::discard_until_quiet(&mut serial).map_err(lost)?;
    if let Err(e) = serial.reset() {
        // The pseudo-terminal of the tests has no reset line.
        let is_test = cfg!(debug_assertions) && std::env::var_os("AURIS_TEST_DEV").is_some();
        if !(is_test && serial::has_no_lines(&e)) {
            return Err(lost(e));
        }
    }
    let mut decoder = decoder(image)?;
    let mut listener = Listener::new(kind, seconds, json);
    let mut bytes = [0; 4096];
    let mut silent = true;
    while listener.goes_on() {
        let count = serial.read(&mut bytes).map_err(lost)?;
        silent &= count == 0;
        listener.take(decoder.take(&bytes[..count], Instant::now()));
        if let Some(number) = decoder.wants_time.take() {
            clock::send(&mut serial, number).map_err(lost)?;
        }
        if count == 0 {
            sleep(Duration::from_millis(10));
        }
    }
    listener.take(decoder.finish());
    let lines = listener.finish()?;
    if silent {
        return Err(Failure::device(format!(
            "the board on {} printed nothing after a restart. Check its power and the cable",
            port.display()
        )));
    }
    Ok(Heard {
        lines,
        outside_kept: true,
        ended: None,
    })
}

fn in_the_emulator(
    program: &Path,
    image: &Image,
    kind: Extra,
    seconds: u64,
    json: bool,
) -> Result<Heard, Failure> {
    let mut decoder = decoder(image)?;
    let mut emulator = Emulator::start(program, image)?;
    let mut listener = Listener::new(kind, seconds, json);
    let mut ended = false;
    while listener.goes_on() {
        let Some(bytes) = emulator.read() else {
            ended = true;
            break;
        };
        listener.take(decoder.take(&bytes, Instant::now()));
        // It asks for the time, and gets none. So a run is the same each time.
        decoder.wants_time = None;
    }
    listener.take(decoder.finish());
    let lines = listener.finish()?;
    if lines.is_empty() {
        return Err(Failure::failed(format!(
            "the emulator printed nothing. It said: {}",
            emulator.errors()
        )));
    }
    let ended = ended.then(|| emulator.errors());
    Ok(Heard {
        lines,
        ended,
        outside_kept: emulator.end(),
    })
}

fn is_last(kind: Extra, line: &str) -> bool {
    match kind {
        Extra::Test => counts(line).is_some(),
        Extra::Bench => line == "bench done",
    }
}

/// `test done: 1 passed, 0 failed, 1 skipped`.
fn counts(line: &str) -> Option<[usize; 3]> {
    let rest = line.strip_prefix("test done: ")?;
    let mut parts = rest.split(", ");
    let mut next = |word| parts.next()?.strip_suffix(word)?.parse().ok();
    let found = [next(" passed")?, next(" failed")?, next(" skipped")?];
    parts.next().is_none().then_some(found)
}

/// As scripts/test_log.py has it.
fn is_crash(line: &str) -> bool {
    [
        "panic at ",
        "panic in thread ",
        "panic: ",
        "exception: ",
        "another exception ",
    ]
    .iter()
    .any(|start| line.starts_with(start))
}

#[derive(Default, Debug)]
struct Verdict {
    passed: Vec<String>,
    failed: Vec<String>,
    skipped: Vec<String>,
    /// The `result` lines of a measurement.
    results: Vec<String>,
    /// Why it did not pass. None if it did.
    problems: Vec<String>,
}

fn judge(kind: Extra, lines: &[String], seconds: u64, ended: Option<&str>) -> Verdict {
    let mut verdict = Verdict::default();
    // Since the last start, which the counts of the program are about.
    let mut since = [0; 3];
    let (mut starts, mut announced, mut last) = (0, false, None);
    for line in lines {
        if line.starts_with(BANNER) {
            if starts > 0 && !announced {
                verdict.problems.push(format!(
                    "a restart that was not planned, after start {starts}"
                ));
                break;
            }
            (starts, announced) = (starts + 1, false);
            if last.is_none() {
                since = [0; 3];
            }
        }
        announced |= line == RESTARTING;
        if is_crash(line) {
            verdict.problems.push(line.clone());
        }
        // What comes after the last line counts no checks, but can still fail the run.
        if last.is_some() {
            continue;
        }
        let found = [
            ("pass ", &mut verdict.passed),
            ("FAIL ", &mut verdict.failed),
            ("skip ", &mut verdict.skipped),
        ];
        for (i, (start, list)) in found.into_iter().enumerate() {
            if let Some(name) = line.strip_prefix(start) {
                list.push(name.to_owned());
                since[i] += 1;
            }
        }
        if line.starts_with("result ") {
            verdict.results.push(line.clone());
        }
        if is_last(kind, line) {
            last = Some(line);
        }
    }
    verdict.problems.truncate(5);
    match (kind, last) {
        (_, None) if ended.is_some() => verdict.problems.push(format!(
            "the emulator ended before the last line. It said: {}",
            ended.unwrap_or_default()
        )),
        // After a crash the run ends early, and the crash says enough.
        (_, None) if !verdict.problems.is_empty() => {}
        (_, None) => verdict.problems.push(format!(
            "the last line, `{}`, did not come within {seconds} seconds",
            match kind {
                Extra::Test => "test done: ...",
                Extra::Bench => "bench done",
            }
        )),
        (Extra::Test, Some(line)) => {
            let said = counts(line).expect("it is the last line");
            if said != since {
                let [passed, failed, skipped] = said;
                verdict.problems.push(format!(
                    "the lines do not add up: the program counted {passed} passed, {failed} failed and {skipped} skipped, so a line was lost or another one starts like them"
                ));
            }
            if said == [0; 3] && verdict.failed.is_empty() {
                verdict.problems.push("there were no checks at all".into());
            }
        }
        (Extra::Bench, Some(_)) => {
            if verdict.results.is_empty() {
                verdict.problems.push("there was no result line".into());
            }
        }
    }
    if !verdict.failed.is_empty() {
        let count = verdict.failed.len();
        let checks = if count == 1 { "check" } else { "checks" };
        verdict.problems.push(format!(
            "{count} {checks} failed: {}",
            verdict.failed.join(", ")
        ));
    }
    verdict
}

/// The Git ID of the project, `-dirty` if something is not committed, or `unknown`. New files count,
/// and `benchmarks/` does not, because that is where the results go.
fn git_id(folder: &Path) -> String {
    let git = |args: &[&str]| {
        let mut git = Command::new("git");
        let output = git.current_dir(folder).args(args).output().ok()?;
        let text = || String::from_utf8_lossy(&output.stdout).trim().to_owned();
        output.status.success().then(text)
    };
    // Without the names of tags, which can have any character.
    let id = git(&["describe", "--always", "--abbrev=12", "--exclude=*"]);
    let changes = git(&[
        "status",
        "--porcelain",
        "--untracked-files=normal",
        "--",
        ":/",
        ":(exclude)benchmarks",
    ]);
    let is_name = |c: char| c.is_ascii_alphanumeric();
    match (id, changes) {
        (Some(id), Some(changes)) if !id.is_empty() && id.chars().all(is_name) => {
            match changes.is_empty() {
                true => id,
                false => format!("{id}-dirty"),
            }
        }
        _ => "unknown".into(),
    }
}

/// The lines of the release profile in Cargo.toml, as scripts/benchmark.sh takes them.
fn release_profile(manifest: &str) -> Vec<&str> {
    let mut is_inside = false;
    let lines = manifest.lines().map(str::trim);
    lines
        .filter(|line| {
            if line.starts_with('[') {
                is_inside = line.starts_with("[profile.release");
            }
            is_inside && !line.is_empty() && !line.starts_with('#')
        })
        .collect()
}

fn store(
    project: &Project,
    name: &str,
    image: &Image,
    report: &Report,
    results: &[String],
) -> Result<PathBuf, Failure> {
    let id = git_id(&project.folder);
    let read = |file: &str| fs::read_to_string(project.folder.join(file)).unwrap_or_default();
    let manifest = read("Cargo.toml");
    let mut text = format!(
        "settings chip: ESP32 at 240 MHz\nsettings project: {} at {id}\nsettings compiler: {}\n",
        image.name,
        toolchain::check_compiler()?.line()
    );
    for line in release_profile(&manifest) {
        text += &format!("settings {line}\n");
    }
    let board = &project.files.board_file;
    text += &format!("settings board file: {board}\n");
    for line in read(board).lines().map(str::trim) {
        if !line.is_empty() && !line.starts_with('#') {
            text += &format!("settings board: {line}\n");
        }
    }
    for result in results {
        text += result;
        text.push('\n');
    }
    // The bootloader is the same for every program.
    for budget in report.budgets.iter().filter(|b| b.name != "bootloader") {
        text += &format!(
            "result size, {}: {} of {} bytes\n",
            budget.name, budget.bytes, budget.limit
        );
    }
    let folder = project.folder.join("benchmarks");
    fs::create_dir_all(&folder)
        .map_err(|e| Failure::failed(format!("cannot create {}: {e}", folder.display())))?;
    let file = folder.join(format!("{name}-esp32-{id}.txt"));
    build::write(&file, text.as_bytes())?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_owned).collect()
    }

    fn problems(kind: Extra, text: &str) -> Vec<String> {
        judge(kind, &lines(text), 60, None).problems
    }

    #[test]
    fn a_good_test_has_no_problem() {
        let text = "ets Jun  8 2016\nAuris bootloader 1\nhello\npass adds\nskip sensor: none\ntest done: 1 passed, 0 failed, 1 skipped\nFAIL too late";
        let verdict = judge(Extra::Test, &lines(text), 60, None);
        assert!(verdict.problems.is_empty(), "{verdict:?}");
        assert_eq!(verdict.passed, ["adds"]);
        assert_eq!(verdict.skipped, ["sensor: none"]);
        // Only skips do not fail.
        let text = "skip a: b\ntest done: 0 passed, 0 failed, 1 skipped";
        assert!(problems(Extra::Test, text).is_empty());
    }

    #[test]
    fn everything_that_fails_a_test_is_said() {
        for (text, expected) in [
            (
                "FAIL adds\ntest done: 0 passed, 1 failed, 0 skipped",
                "1 check failed: adds",
            ),
            // A line that says so is enough, also if the program did not count it.
            (
                "pass a\nFAIL own line\ntest done: 1 passed, 0 failed, 0 skipped",
                "1 check failed: own line",
            ),
            (
                "pass a\ntest done: 2 passed, 0 failed, 0 skipped",
                "the lines do not add up",
            ),
            (
                "test done: 0 passed, 0 failed, 0 skipped",
                "no checks at all",
            ),
            ("pass a", "did not come within 60 seconds"),
            (
                "pass a\npanic at src/a.rs:1: no\ntest done: 1 passed, 0 failed, 0 skipped",
                "panic at src/a.rs:1: no",
            ),
            (
                "Auris bootloader 1\nAuris bootloader 1\npass a\ntest done: 1 passed, 0 failed, 0 skipped",
                "a restart that was not planned, after start 1",
            ),
        ] {
            let found = problems(Extra::Test, text).join(". ");
            assert!(found.contains(expected), "{text}: {found}");
        }
        // The program says that it restarts. The counts are those since then.
        let text = "Auris bootloader 1\npass a\n     restarting\nAuris bootloader 1\npass b\ntest done: 1 passed, 0 failed, 0 skipped";
        let verdict = judge(Extra::Test, &lines(text), 60, None);
        assert!(verdict.problems.is_empty(), "{verdict:?}");
        assert_eq!(verdict.passed, ["a", "b"]);
    }

    #[test]
    fn a_crash_at_every_start_is_said_once() {
        let start = "Auris bootloader 1\npass a\npanic: no\n";
        assert_eq!(
            problems(Extra::Test, &start.repeat(4)),
            ["panic: no", "a restart that was not planned, after start 1"]
        );
        let mut listener = Listener::new(Extra::Test, 60, true);
        for byte in start.repeat(4).bytes() {
            match byte {
                b'\n' => listener.line(),
                byte => listener.open.push(byte),
            }
        }
        assert_eq!(listener.lines.len(), 4);
        assert!(!listener.goes_on());
    }

    #[test]
    fn a_measurement_needs_results_and_its_last_line() {
        let text = "result x: median 1 ns\nbench done";
        assert!(problems(Extra::Bench, text).is_empty());
        for text in [
            "result x: median 1 ns",
            "bench done",
            "result x\npanic: no\nbench done",
        ] {
            assert!(!problems(Extra::Bench, text).is_empty(), "{text}");
        }
    }

    #[test]
    fn a_crash_or_restart_after_the_last_line_fails() {
        for (kind, good) in [
            (
                Extra::Test,
                "Auris bootloader 1\npass a\ntest done: 1 passed, 0 failed, 0 skipped\n",
            ),
            (Extra::Bench, "Auris bootloader 1\nresult x\nbench done\n"),
        ] {
            for (after, expected) in [
                ("panic in thread \"w\": x", "panic in thread \"w\": x"),
                (
                    "Auris bootloader 1\npass a",
                    "a restart that was not planned",
                ),
            ] {
                let found = problems(kind, &format!("{good}{after}")).join(". ");
                assert!(found.contains(expected), "{after}: {found}");
            }
            assert!(
                problems(kind, &format!("{good}     restarting\nAuris bootloader 1")).is_empty()
            );
        }
    }

    #[test]
    fn an_emulator_that_ends_early_is_not_a_timeout() {
        let early = judge(Extra::Test, &lines("Auris bootloader 1"), 60, Some("boom"));
        assert_eq!(
            early.problems,
            ["the emulator ended before the last line. It said: boom"]
        );
        let done = "pass a\ntest done: 1 passed, 0 failed, 0 skipped";
        let done = judge(Extra::Test, &lines(done), 60, Some(""));
        assert!(done.problems.is_empty(), "{done:?}");
    }

    #[test]
    fn a_new_file_makes_the_id_dirty_and_a_stored_result_does_not() {
        let folder = std::env::temp_dir().join(format!("auris-git-id-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("benchmarks")).unwrap();
        assert_eq!(git_id(&folder), "unknown");
        let git = |args: &[&str]| {
            let mut git = Command::new("git");
            git.current_dir(&folder)
                .args(["-c", "user.name=t", "-c", "user.email=t@t.test"])
                .args(["-c", "commit.gpgsign=false"])
                .args(args);
            assert!(git.output().unwrap().status.success(), "{args:?}");
        };
        git(&["init", "-q"]);
        git(&["commit", "-q", "--allow-empty", "-m", "one"]);
        fs::write(folder.join("benchmarks/x.txt"), "1").unwrap();
        let clean = git_id(&folder);
        assert!(clean.len() >= 12 && !clean.contains('-'), "{clean}");
        fs::write(folder.join("new.rs"), "").unwrap();
        assert_eq!(git_id(&folder), format!("{clean}-dirty"));
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn counts_are_read_only_from_the_whole_line() {
        assert_eq!(
            counts("test done: 3 passed, 0 failed, 12 skipped"),
            Some([3, 0, 12])
        );
        for line in [
            "test done: 3 passed, 0 failed",
            "test done: x passed, 0 failed, 0 skipped",
            "test done: 1 passed, 0 failed, 0 skipped, 1 more",
            "kernel tests done, 1 passed",
        ] {
            assert_eq!(counts(line), None, "{line}");
        }
    }

    #[test]
    fn the_release_profile_is_taken_from_cargo_toml() {
        let manifest = "[profile.dev]\nopt-level = 1\n\n# Why.\n[profile.release]\nlto = \"fat\"\n\n[profile.release.package.x]\nopt-level = 3\n[dependencies]\na = 1\n";
        assert_eq!(
            release_profile(manifest),
            [
                "[profile.release]",
                "lto = \"fat\"",
                "[profile.release.package.x]",
                "opt-level = 3"
            ]
        );
    }
}
