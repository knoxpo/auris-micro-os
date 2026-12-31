//! Compiles the C source of a package, from its build script, for the ESP32 or for this computer:
//!
//! ```ignore
//! fn main() {
//!     auris_c::compile(&["src/sensor.c"], &[]);
//! }
//! ```
//!
//! The same source gives the same machine code in every folder. docs/c-drivers.md says how a package
//! with C has to look.

use std::{
    env, fs, io,
    path::{Component, Path, PathBuf},
    process::{Command, Output},
};

const ESP32: &str = "xtensa-esp32-none-elf";
/// `auris build` puts the folder of this compiler into PATH.
const ESP32_TOOLS: &str = "xtensa-esp32-elf-";
/// These add folders or options that the package does not name.
const NOT_FROM_OUTSIDE: [&str; 6] = [
    "CPATH",
    "C_INCLUDE_PATH",
    "GCC_EXEC_PREFIX",
    "COMPILER_PATH",
    "DEPENDENCIES_OUTPUT",
    "SUNPRO_DEPENDENCIES",
];

/// Compiles these files and links them to the package. Only for a build script. `files` are paths
/// from the folder of the package, inside `src`. `options` come after those of Auris, and are for
/// `-DNAME=1` and `-Isrc/folder`.
///
/// If something is wrong, it prints why and ends the build.
pub fn compile(files: &[&str], options: &[&str]) {
    match Job::from_cargo().and_then(|job| job.run(files, options)) {
        Ok(lines) => print!("{lines}"),
        Err(text) => {
            eprintln!("error: {text}");
            std::process::exit(1);
        }
    }
}

struct Job {
    /// Of the package, as Cargo writes it.
    folder: String,
    name: String,
    version: String,
    out: PathBuf,
    target: String,
    /// This computer.
    host: String,
}

struct Tools {
    compiler: String,
    archiver: String,
    /// How to get them.
    missing: &'static str,
}

impl Job {
    fn from_cargo() -> Result<Self, String> {
        let get = |name: &str| {
            env::var(name)
                .map_err(|_| format!("{name} is not set. Only a build script can use this"))
        };
        Ok(Self {
            folder: get("CARGO_MANIFEST_DIR")?,
            name: get("CARGO_PKG_NAME")?,
            version: get("CARGO_PKG_VERSION")?,
            out: get("OUT_DIR")?.into(),
            target: get("TARGET")?,
            host: get("HOST")?,
        })
    }

    fn is_chip(&self) -> bool {
        self.target == ESP32
    }

    fn tools(&self) -> Result<Tools, String> {
        if self.is_chip() {
            Ok(Tools {
                compiler: format!("{ESP32_TOOLS}gcc"),
                archiver: format!("{ESP32_TOOLS}ar"),
                missing: "Run `auris setup`, which installs it, and build with `auris build`, which finds it",
            })
        } else if self.target == self.host {
            Ok(Tools {
                compiler: "cc".into(),
                archiver: "ar".into(),
                missing: "Tests on this computer need its own C compiler. Install one",
            })
        } else {
            Err(format!(
                "the package {} contains C code, which Auris compiles only for {ESP32} and for this computer, not for {}",
                self.name, self.target
            ))
        }
    }

    /// Returns what to tell Cargo.
    fn run(&self, files: &[&str], options: &[&str]) -> Result<String, String> {
        let tools = self.tools()?;
        for file in files {
            check_name(file)?;
        }
        if files.is_empty() {
            return Err("there is no C file to compile".into());
        }
        let common = self.options(&tools)?;
        let mut lines = String::from("cargo:rerun-if-changed=src\n");
        let mut objects = Vec::new();
        let read = self.out.join("read.d");
        for (number, file) in files.iter().enumerate() {
            // One folder for all. With the number, src/a/b.c and src/a-b.c do not get the same name.
            let name = format!("{number}-{}.o", file.replace('/', "-"));
            let object = self.out.join(name);
            let mut command = self.command(&tools.compiler);
            command.args(&common).args(options);
            // Lists what it reads.
            command.args(["-MD", "-MT", "object", "-MF"]).arg(&read);
            command.args(["-c", file, "-o"]).arg(&object);
            let output = self.start(&mut command, &tools)?;
            let text = String::from_utf8_lossy(&output.stderr);
            if !output.status.success() {
                return Err(format!(
                    "the C code of the package {} does not compile:\n{}",
                    self.name,
                    text.trim_end()
                ));
            }
            for line in text.lines() {
                lines += &format!("cargo:warning={line}\n");
            }
            let list = fs::read_to_string(&read)
                .map_err(|e| format!("cannot read {}: {e}", read.display()))?;
            self.only_from_src(&names_in(&list), &tools)?;
            objects.push(object);
        }
        // One object for all. From an archive, the linker takes only the objects that it still needs.
        // If two packages had a function of the same name, it could give one the function of the
        // other without a word. Now it takes all of a package or nothing, and refuses such a name.
        let joined = self.out.join("all.o");
        let mut command = self.command(&tools.compiler);
        command.args(["-r", "-nostdlib"]).args(&objects);
        command.arg("-o").arg(&joined);
        let output = self.start(&mut command, &tools)?;
        if !output.status.success() {
            return Err(format!(
                "the C files of the package {} do not fit together:\n{}",
                self.name,
                String::from_utf8_lossy(&output.stderr).trim_end()
            ));
        }

        let library = format!("{}_c", self.name.replace('-', "_"));
        let archive = self.out.join(format!("lib{library}.a"));
        // `ar` would keep what an earlier build has put there.
        match fs::remove_file(&archive) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                return Err(format!("cannot remove {}: {e}", archive.display()));
            }
            _ => {}
        }
        let mut command = self.command(&tools.archiver);
        // D leaves out dates and users. The one of macOS does not know it.
        command.arg(if self.is_chip() { "crsD" } else { "crs" });
        command.arg(&archive).arg(&joined);
        let output = self.start(&mut command, &tools)?;
        if !output.status.success() {
            return Err(format!(
                "{} failed: {}",
                tools.archiver,
                String::from_utf8_lossy(&output.stderr).trim_end()
            ));
        }
        lines += &format!("cargo:rustc-link-search=native={}\n", self.out.display());
        lines += &format!("cargo:rustc-link-lib=static={library}\n");
        Ok(lines)
    }

    fn options(&self, tools: &Tools) -> Result<Vec<String>, String> {
        let mut options: Vec<String> = [
            "-std=c11",
            // No C library: only the headers that the compiler itself brings, such as stdint.h.
            "-ffreestanding",
            "-Os",
            // Only for tools such as `auris build`. It never reaches the board.
            "-g",
            // Lets the linker drop what nobody calls.
            "-ffunction-sections",
            "-fdata-sections",
            "-Wall",
            "-Wextra",
            // __DATE__ and __TIME__ would give another program each time.
            "-Werror=date-time",
        ]
        .map(String::from)
        .into();
        // The path that Cargo's trim-paths gives the Rust code of a package, so that the build report
        // counts both for the same one.
        let folder = format!("/cargo/deps/{}-{}", self.name, self.version);
        options.push(format!("-ffile-prefix-map={}={folder}", self.folder));
        if self.is_chip() {
            // As Rust calls functions on this chip. Flash and instruction RAM are too far apart for
            // short calls.
            options.extend(["-mabi=windowed", "-mlongcalls"].map(String::from));
            // Then a header of the C library is not found, instead of a function when linking.
            let headers = self.headers(tools)?;
            options.extend([
                "-nostdinc".into(),
                "-isystem".into(),
                headers.clone(),
                "-fno-canonical-system-headers".into(),
                format!("-ffile-prefix-map={headers}=/gcc/include"),
            ]);
        }
        Ok(options)
    }

    /// Cargo compiles again only after a change inside `src`, so nothing else may be read, except the
    /// headers of the compiler. This computer has those of its system in many places, so there any full
    /// path is fine. A build for the ESP32 still finds a wrong one.
    fn only_from_src(&self, read: &[String], tools: &Tools) -> Result<(), String> {
        let real = |path: &Path| {
            fs::canonicalize(path).map_err(|e| format!("cannot find {}: {e}", path.display()))
        };
        let folder = Path::new(&self.folder);
        let mut allowed = vec![real(&folder.join("src"))?];
        if self.is_chip() {
            allowed.push(real(Path::new(&self.headers(tools)?))?);
        }
        let system = |name: &&String| !self.is_chip() && Path::new(name).is_absolute();
        for name in read.iter().filter(|name| !system(name)) {
            let path = real(&folder.join(name))?;
            if !allowed.iter().any(|folder| path.starts_with(folder)) {
                return Err(format!(
                    "the C code of the package {} reads {name}, which is outside its folder src. A change there would not compile it again, so move it into src",
                    self.name
                ));
            }
        }
        Ok(())
    }

    /// The folder of the headers that belong to the compiler.
    fn headers(&self, tools: &Tools) -> Result<String, String> {
        let mut command = self.command(&tools.compiler);
        command.arg("-print-file-name=include");
        let output = self.start(&mut command, tools)?;
        let folder = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if output.status.success() && Path::new(&folder).is_absolute() {
            return Ok(folder);
        }
        Err(format!(
            "{} does not say where its headers are. {}",
            tools.compiler, tools.missing
        ))
    }

    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        // The compiler writes PWD into the debug information, and there `folder` has to be found.
        command.current_dir(&self.folder).env("PWD", &self.folder);
        command.env("LC_ALL", "C");
        for name in NOT_FROM_OUTSIDE {
            command.env_remove(name);
        }
        command
    }

    fn start(&self, command: &mut Command, tools: &Tools) -> Result<Output, String> {
        command.output().map_err(|e| {
            let program = command.get_program().display();
            match e.kind() {
                io::ErrorKind::NotFound => format!(
                    "the package {} contains C code, but the C compiler is missing: {program} is not in PATH. {}",
                    self.name, tools.missing
                ),
                _ => format!("cannot run {program}: {e}"),
            }
        })
    }
}

/// The files in a list that the compiler has written for `make`, such as `object: src/a.c src/a\ b.h`.
fn names_in(list: &str) -> Vec<String> {
    let list = list.strip_prefix("object:").unwrap_or(list);
    let list = list.replace("\r\n", "\n").replace("\\\n", " ");
    let mut names = vec![String::new()];
    let mut letters = list.chars().peekable();
    while let Some(letter) = letters.next() {
        let next = letters.peek().copied();
        let last = names.last_mut().unwrap();
        match (letter, next) {
            ('\\', Some(' ' | '#')) | ('$', Some('$')) => last.extend(letters.next()),
            _ if letter.is_whitespace() => names.push(String::new()),
            _ => last.push(letter),
        }
    }
    names.retain(|name| !name.is_empty());
    names
}

fn check_name(file: &str) -> Result<(), String> {
    let path = Path::new(file);
    let mut parts = path.components();
    let inside = parts.next() == Some(Component::Normal("src".as_ref()))
        && parts.all(|part| matches!(part, Component::Normal(_)))
        && !file.contains('\\');
    if !inside {
        return Err(format!(
            "{file} has to be a path inside the folder src of the package, such as src/sensor.c"
        ));
    }
    match path.extension().and_then(|e| e.to_str()) {
        Some("c") => Ok(()),
        Some("cc" | "cpp" | "cxx" | "C") => Err(format!(
            "{file} is C++, which Auris does not compile yet. It is planned only behind a wrapper in C"
        )),
        _ => Err(format!("{file} is no C file. Its name has to end in .c")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A package in a new folder, compiled for this computer.
    fn job(test: &str, source: &str) -> Job {
        let folder = env::temp_dir().join(format!("auris-c-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("src/more")).unwrap();
        fs::create_dir(folder.join("out")).unwrap();
        fs::write(folder.join("src/more/a.c"), source).unwrap();
        let host = "this-computer";
        Job {
            out: folder.join("out"),
            folder: folder.to_str().unwrap().into(),
            name: "my-sensor".into(),
            version: "1.2.3".into(),
            target: host.into(),
            host: host.into(),
        }
    }

    /// What it says, and removes the folder.
    fn run(job: &Job, options: &[&str]) -> Result<String, String> {
        let result = job.run(&["src/more/a.c"], options);
        fs::remove_dir_all(&job.folder).unwrap();
        result
    }

    #[test]
    fn a_library_with_the_name_of_the_package() {
        let job = job(
            "good",
            "#include <stdint.h>\nint32_t one(void) { return ONE; }\n",
        );
        let lines = job.run(&["src/more/a.c"], &["-DONE=1"]).unwrap();
        assert!(job.out.join("libmy_sensor_c.a").is_file());
        for line in [
            "cargo:rerun-if-changed=src",
            "cargo:rustc-link-lib=static=my_sensor_c",
        ] {
            assert!(lines.lines().any(|l| l == line), "{lines}");
        }
        assert!(!lines.contains("warning"), "{lines}");
        fs::remove_dir_all(&job.folder).unwrap();
    }

    #[test]
    fn no_path_of_this_computer_is_left() {
        let source = "const char *file(void) { return __FILE__; }\n";
        let job = job("paths", source);
        job.run(&["src/more/a.c"], &[]).unwrap();
        // Not all.o: the linker of macOS writes there where it has found this one. That stays here, and
        // scripts/project_test.sh looks at a whole program for the ESP32.
        let object = fs::read(job.out.join("0-src-more-a.c.o")).unwrap();
        let has = |text: &str| object.windows(text.len()).any(|w| w == text.as_bytes());
        assert!(!has(&job.folder));
        assert!(has("/cargo/deps/my-sensor-1.2.3"));
        fs::remove_dir_all(&job.folder).unwrap();
    }

    #[test]
    fn files_with_similar_paths_are_all_in_the_library() {
        let job = job("similar", "int one(void) { return 1; }\n");
        let second = Path::new(&job.folder).join("src/more-a.c");
        fs::write(&second, "int two(void) { return 2; }\n").unwrap();
        let files = ["src/more/a.c", "src/more-a.c"];
        job.run(&files, &[]).unwrap();
        let library = fs::read(job.out.join("libmy_sensor_c.a")).unwrap();
        for name in [&b"one"[..], b"two"] {
            assert!(library.windows(3).any(|w| w == name));
        }
        // The same name twice in one package.
        fs::write(&second, "int one(void) { return 2; }\n").unwrap();
        let error = job.run(&files, &[]).unwrap_err();
        assert!(
            error.starts_with("the C files of the package my-sensor do not fit together:\n"),
            "{error}"
        );
        fs::remove_dir_all(&job.folder).unwrap();
    }

    #[test]
    fn headers_only_from_src() {
        let job = job("headers", "#include \"b c#.h\"\nint a = B;\n");
        let folder = Path::new(&job.folder);
        fs::create_dir(folder.join("shared")).unwrap();
        let run = |option| job.run(&["src/more/a.c"], &[option]);
        for (place, option) in [("src", "-Isrc"), ("shared", "-Ishared")] {
            let header = folder.join(place).join("b c#.h");
            fs::write(&header, "#define B 1\n").unwrap();
            let result = run(option);
            fs::remove_file(header).unwrap();
            if place == "src" {
                result.unwrap();
            } else {
                assert_eq!(
                    result.unwrap_err(),
                    "the C code of the package my-sensor reads shared/b c#.h, which is outside its folder src. A change there would not compile it again, so move it into src"
                );
            }
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_list_of_the_compiler_is_read() {
        let list = "object: src/a.c \\\n C:\\gcc\\stdint.h src/b\\ c.h \\\n src/\\#$$.h\n";
        let names = ["src/a.c", "C:\\gcc\\stdint.h", "src/b c.h", "src/#$.h"];
        assert_eq!(names_in(list), names);
    }

    #[test]
    fn a_warning_is_shown_and_an_error_ends_it() {
        let lines = run(&job("warning", "int a(int b) { return 1; }\n"), &[]).unwrap();
        assert!(lines.contains("cargo:warning=src/more/a.c:1:"), "{lines}");
        let error = run(&job("error", "int a(void) { return b; }\n"), &[]).unwrap_err();
        assert!(
            error.starts_with("the C code of the package my-sensor does not compile:\n"),
            "{error}"
        );
        // GCC names the function in a line before it.
        assert!(error.contains("\nsrc/more/a.c:1:"), "{error}");
        let clock = "const char *a(void) { return __TIME__; }\n";
        assert!(run(&job("time", clock), &[]).is_err());
    }

    #[test]
    fn a_missing_compiler_has_a_clear_message() {
        let mut job = job("missing", "int a;\n");
        let tools = Tools {
            compiler: "no-such-compiler".into(),
            archiver: "ar".into(),
            missing: "Install it",
        };
        let error = job.start(&mut job.command(&tools.compiler), &tools);
        assert_eq!(
            error.unwrap_err(),
            "the package my-sensor contains C code, but the C compiler is missing: no-such-compiler is not in PATH. Install it"
        );
        job.target = "riscv32imac-unknown-none-elf".into();
        let error = run(&job, &[]).unwrap_err();
        assert!(
            error.contains("not for riscv32imac-unknown-none-elf"),
            "{error}"
        );
    }

    #[test]
    fn only_c_files_of_the_package() {
        for good in ["src/a.c", "src/vendor/b.c"] {
            assert_eq!(check_name(good), Ok(()));
        }
        for (bad, message) in [
            ("a.c", "inside the folder src"),
            ("/src/a.c", "inside the folder src"),
            ("src/../a.c", "inside the folder src"),
            ("src\\a.c", "inside the folder src"),
            ("src/a.cpp", "behind a wrapper in C"),
            ("src/a.h", "has to end in .c"),
            ("src", "has to end in .c"),
        ] {
            let error = check_name(bad).unwrap_err();
            assert!(error.contains(message), "{error}");
        }
    }
}
