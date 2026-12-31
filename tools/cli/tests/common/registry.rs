//! A registry, a stand-in for crates.io and settings of their own in a temporary folder, for the real
//! Cargo and real Git. Nothing here uses the network or the settings of this computer. A stand-in for
//! `rustup` starts the Cargo that builds these tests, so they run without the ESP32 toolchain.

use std::{
    collections::BTreeMap,
    env, fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output, id},
};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const ADDRESS: &str = "sparse+https://packages.example.com/index/";
/// The address of the official marketplace.
pub const OFFICIAL: &str = "sparse+https://pkg.auris.knoxpo.com/index/";
pub const METADATA: &str = "\n[package.metadata.auris]\nschema = 1\nkind = \"library\"\n";

/// Ends the registry in a Cargo.toml.
pub const PRIVATE: &str = "registry = \"acme\"";

/// A folder with everything that a test needs, away from the workspace of this repository. It is
/// gone at the end.
pub struct World(pub PathBuf);

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn write(file: PathBuf, text: &str) {
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

pub fn run(command: &mut Command) -> String {
    let output = command.output().unwrap();
    assert!(output.status.success(), "{command:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

pub fn manifest(name: &str, rest: &str) -> String {
    format!(
        "[package]\nname = \"{name}\"\nversion = \"1.0.0\"\nedition = \"2024\"\ndescription = \"A test\"\nlicense = \"MIT\"\npublish = [\"acme\"]\n{rest}"
    )
}

/// Of a package that is not from the owner of the registry.
pub fn plain_manifest(name: &str) -> String {
    manifest(name, "").replace("[\"acme\"]", "[\"crates-io\"]")
}

pub fn from_crates_io(name: &str) -> Value {
    json!([{
        "name": name, "req": "^1", "features": [], "optional": false, "default_features": true,
        "target": null, "kind": "normal", "registry": null, "package": null,
    }])
}

pub fn private(name: &str) -> String {
    format!("{name} = {{ version = \"1\", {PRIVATE} }}\n")
}

impl World {
    /// Has an empty registry with the prefix `acme`, and `tiny` 1.0.0 on the stand-in for crates.io.
    pub fn new(test: &str) -> Self {
        let folder = env::temp_dir().canonicalize().unwrap();
        let world = Self(folder.join(format!("auris-test-publish-{test}-{}", id())));
        let _ = fs::remove_dir_all(&world.0);
        let at = |name: &str| world.0.join(name);
        write(
            at("cargo/config.toml"),
            &format!(
                "[net]\noffline = true\n[registries.acme]\nindex = \"{ADDRESS}\"\n[source.acme]\nregistry = \"{ADDRESS}\"\nreplace-with = \"checkout\"\n[source.checkout]\nlocal-registry = \"{}\"\n[source.crates-io]\nreplace-with = \"stand-in\"\n[source.stand-in]\nlocal-registry = \"{}\"\n",
                at("auris/marketplaces/acme/auris-packages").display(),
                at("crates").display()
            ),
        );
        write(
            at("home/.gitconfig"),
            "[user]\nname = Test\nemail = test@example.com\n[init]\ndefaultBranch = main\n[pull]\nrebase = true\n",
        );
        fs::create_dir(at("tmp")).unwrap();
        let cargo = Path::new(env!("CARGO"));
        write(
            at("bin/rustup"),
            &format!(
                "#!/bin/sh\n[ \"$1 $2\" = \"run esp\" ] || exit 1\ncase $3 in\n  rustc) [ \"$4\" = --print=sysroot ] && echo '{}' && exit\n    echo 'rustc 1.100.0-nightly (0123 2026-11-16) (1.100.0.0)' ;;\n  cargo) shift 3; exec '{}' \"$@\" ;;\n  *) exit 1 ;;\nesac\n",
                cargo.parent().and_then(Path::parent).unwrap().display(),
                cargo.display()
            ),
        );
        fs::set_permissions(at("bin/rustup"), fs::Permissions::from_mode(0o755)).unwrap();

        write(at("tiny/src/lib.rs"), "pub const TINY: u8 = 7;\n");
        world.on_crates_io("tiny", &plain_manifest("tiny"), &json!([]));

        write(
            at("auris/marketplaces/acme/auris-packages/marketplace.toml"),
            &format!("prefix = \"acme-\"\naddress = \"{ADDRESS}\"\n"),
        );
        write(
            at("auris/marketplaces.toml"),
            &format!(
                "[[marketplace]]\nname = \"acme/auris-packages\"\nprefix = \"acme-\"\naddress = \"{ADDRESS}\"\nprivate = false\n"
            ),
        );
        write(
            at("auris/marketplaces/acme/auris-packages/index/config.json"),
            "{\"dl\":\"https://packages.example.com/{crate}-{version}.crate\"}\n",
        );
        write(
            at("auris/marketplaces/acme/auris-packages/.gitattributes"),
            "* -text\n",
        );
        world.commit("auris/marketplaces/acme/auris-packages");
        world
    }

    /// Makes the one marketplace of this world the official one, as after `marketplace add`.
    pub fn official(&self) {
        let clone = "auris/marketplaces/knoxpo/auris-packages";
        let at = |name: &str| self.0.join(name);
        fs::create_dir_all(at("auris/marketplaces/knoxpo")).unwrap();
        fs::rename(at("auris/marketplaces/acme/auris-packages"), at(clone)).unwrap();
        write(
            at(clone).join("marketplace.toml"),
            &format!("prefix = \"auris-\"\naddress = \"{OFFICIAL}\"\n"),
        );
        self.commit(clone);
        write(
            at("auris/marketplaces.toml"),
            "[[marketplace]]\nname = \"knoxpo/auris-packages\"\n",
        );
        let file = at("cargo/config.toml");
        let text = fs::read_to_string(&file).unwrap();
        let text = text
            .replace(ADDRESS, OFFICIAL)
            .replace("acme/auris-packages", "knoxpo/auris-packages");
        fs::write(file, text).unwrap();
    }

    /// With a project in `device`. It uses `tiny`, and this computer can build it.
    pub fn with_project(test: &str) -> Self {
        let world = Self::new(test);
        let at = |name: &str| world.0.join("device").join(name);
        write(
            at("Cargo.toml"),
            "# Mine\n[package]\nname = \"device\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n\n[dependencies]\ntiny = \"1\" # small\n",
        );
        write(at("src/main.rs"), "fn main() {}\n");
        write(
            at("auris.toml"),
            "schema = 1\n[app]\nprofile = \"micro\"\nboard = \"boards/device.toml\"\n",
        );
        write(
            at("boards/device.toml"),
            "schema = 1\n[board]\nname = \"device\"\ntarget = \"esp32-wroom-32\"\n",
        );
        run(world.cargo("device").arg("generate-lockfile"));
        world
    }

    /// Publishes a package whose build script writes the file `ran`. Then it is as if it was never
    /// built here.
    pub fn publish_with_script(&self, name: &str, rest: &str) {
        write(self.0.join(name).join("build.rs"), &self.script());
        self.package(name, &manifest(name, rest));
        self.publishes(name);
        fs::remove_file(self.0.join("ran")).unwrap();
    }

    pub fn script(&self) -> String {
        format!(
            "fn main() {{ std::fs::write({:?}, \"\").unwrap() }}\n",
            self.0.join("ran")
        )
    }

    pub fn ran(&self) -> bool {
        self.0.join("ran").exists()
    }

    /// The two files of the project that may change.
    pub fn files(&self) -> [String; 2] {
        ["Cargo.toml", "Cargo.lock"]
            .map(|name| fs::read_to_string(self.0.join("device").join(name)).unwrap())
    }

    /// Turns the setting on in the project.
    pub fn refuse_build_scripts(&self) {
        let file = self.0.join("device/auris.toml");
        let text = fs::read_to_string(&file).unwrap();
        let text = text.replace("[app]", "build_scripts = \"refuse\"\n[app]");
        fs::write(file, text).unwrap();
    }

    /// Stand-ins for the tools that `auris build` looks for before it asks Cargo. From here on, the
    /// file `calls` has a line for every start of Cargo or the compiler. Only the Cargo for the ESP32 can
    /// list what it would compile, so this one gets a variable for that.
    pub fn with_build_tools(&self) {
        let program = |file: &str, text: &str| {
            let file = self.0.join(file);
            write(file.clone(), &format!("#!/bin/sh\n{text}\n"));
            fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
        };
        let tools = Path::new(env!("CARGO")).parent().unwrap().display();
        let here = self.0.display();
        program("bin/espflash", "echo espflash 4.7.0");
        program("esp/bin/rustc", &format!("exec '{tools}/rustc' \"$@\""));
        program(
            "esp/xtensa-esp-elf/1/xtensa-esp-elf/bin/xtensa-esp32-elf-gcc",
            &format!("{}\n[ \"$1\" = --version ]", super::GCC),
        );
        program(
            "bin/rustup",
            &format!(
                "shift 2\necho \"$*\" >>'{here}/calls'\ncase \"$*\" in\n  'rustc --print=sysroot') echo '{here}/esp' ;;\n  rustc*) echo 'rustc 1.100.0-nightly (0123 2026-11-16) (1.100.0.0)' ;;\n  *) shift\n    case \"$*\" in *--unit-graph*) export RUSTC_BOOTSTRAP=1 ;; esac\n    exec '{tools}/cargo' \"$@\" ;;\nesac"
            ),
        );
    }

    /// Puts a package on the stand-in for crates.io, with these lines about its dependencies.
    pub fn on_crates_io(&self, name: &str, manifest: &str, dependencies: &Value) {
        self.package(name, manifest);
        run(self
            .cargo(name)
            .args(["package", "--allow-dirty", "--no-verify"]));
        let file = format!("{name}-1.0.0.crate");
        let packed = fs::read(self.0.join(name).join("target/package").join(&file)).unwrap();
        let line = json!({
            "name": name, "vers": "1.0.0", "deps": dependencies, "features": {}, "yanked": false,
            "cksum": hex(&packed),
        });
        let index = format!("crates/index/{}/{}/{name}", &name[..2], &name[2..4]);
        write(self.0.join(index), &format!("{line}\n"));
        fs::write(self.0.join("crates").join(file), packed).unwrap();
    }

    pub fn set(&self, command: &mut Command) {
        let tools = Path::new(env!("CARGO")).parent().unwrap();
        let search = env::var_os("PATH").unwrap_or_default();
        let folders = [self.0.join("bin"), tools.to_owned()];
        let folders = folders.into_iter().chain(env::split_paths(&search));
        command.env("PATH", env::join_paths(folders).unwrap());
        command.env("HOME", self.0.join("home"));
        command.env("CARGO_HOME", self.0.join("cargo"));
        command.env("AURIS_HOME", self.0.join("auris"));
        command.env("TMPDIR", self.0.join("tmp"));
        command.env("GIT_CONFIG_NOSYSTEM", "1");
        for name in [
            "GIT_CONFIG_GLOBAL",
            "GIT_DIR",
            "XDG_CONFIG_HOME",
            "CARGO_TARGET_DIR",
            "CARGO_BUILD_TARGET",
            "RUSTFLAGS",
        ] {
            command.env_remove(name);
        }
    }

    pub fn cargo(&self, folder: &str) -> Command {
        let mut command = Command::new(env!("CARGO"));
        command.current_dir(self.0.join(folder));
        self.set(&mut command);
        command
    }

    pub fn git(&self, folder: &str, args: &[&str]) -> String {
        let mut command = Command::new("git");
        command.current_dir(self.0.join(folder)).args(args);
        self.set(&mut command);
        run(&mut command).trim().to_owned()
    }

    /// Commits everything in this folder, which becomes a repository if it is none.
    pub fn commit(&self, folder: &str) {
        self.git(folder, &["init", "-q"]);
        self.git(folder, &["add", "-A"]);
        self.git(folder, &["commit", "-q", "--allow-empty", "-m", "Change"]);
    }

    /// Writes and commits a package with this Cargo.toml, and the Cargo.lock for it, if there can be
    /// one.
    pub fn package(&self, folder: &str, manifest: &str) {
        write(self.0.join(folder).join("Cargo.toml"), manifest);
        write(self.0.join(folder).join(".gitignore"), "target\n");
        let code = self.0.join(folder).join("src/lib.rs");
        if !code.exists() {
            write(code, "#![no_std]\npub const VALUE: u8 = 42;\n");
        }
        let _ = fs::remove_file(self.0.join(folder).join("Cargo.lock"));
        let mut lock = self.cargo(folder);
        lock.args(["generate-lockfile", "-q"]).output().unwrap();
        self.commit(folder);
    }

    /// The `auris` command in this folder.
    pub fn auris(&self, folder: &str, args: &[&str]) -> Command {
        let mut command = super::auris(&self.0.join(folder));
        self.set(&mut command);
        command.args(args);
        command
    }

    pub fn publish(&self, folder: &str, args: &[&str]) -> Output {
        let args = [&["publish"], args].concat();
        self.auris(folder, &args).output().unwrap()
    }

    /// Everything in the checkout, its last commit and what Git says about it.
    pub fn state(&self) -> (BTreeMap<PathBuf, Vec<u8>>, [String; 3]) {
        let mut clone = "auris/marketplaces/acme/auris-packages";
        if !self.0.join(clone).exists() {
            clone = "auris/marketplaces/knoxpo/auris-packages";
        }
        let checkout = self.0.join(clone);
        let mut files = BTreeMap::new();
        let mut open = vec![checkout.clone()];
        while let Some(folder) = open.pop() {
            for entry in fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    if path != checkout.join(".git") {
                        // An empty folder counts too.
                        files.insert(path.clone(), Vec::new());
                        open.push(path);
                    }
                } else {
                    files.insert(path.clone(), fs::read(path).unwrap());
                }
            }
        }
        let git = [
            &["rev-parse", "HEAD"][..],
            &["status", "--porcelain"],
            &["ls-files", "-s"],
        ]
        .map(|args| self.git(clone, args));
        (files, git)
    }

    /// Publishing has to fail with these words, and to change nothing in the checkout.
    #[track_caller]
    pub fn refuses(&self, folder: &str, messages: &[&str]) {
        let before = self.state();
        let output = self.publish(folder, &[]);
        let said = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{said}");
        assert!(output.stdout.is_empty(), "{output:?}");
        for message in messages {
            assert!(said.contains(message), "{message:?} is not in {said}");
        }
        assert!(self.state() == before, "the checkout has changed: {said}");
        self.leaves_nothing();
    }

    #[track_caller]
    pub fn publishes(&self, folder: &str) -> Value {
        let output = self.publish(folder, &["--json"]);
        assert!(output.status.success(), "{output:?}");
        serde_json::from_slice(&output.stdout).unwrap()
    }

    /// No run has left its folder, neither in the Auris home nor among the temporary files.
    #[track_caller]
    pub fn leaves_nothing(&self) {
        for folder in ["tmp", "auris/work"] {
            let left = fs::read_dir(self.0.join(folder)).into_iter().flatten();
            let left: Vec<_> = left.map(|entry| entry.unwrap().file_name()).collect();
            assert!(left.is_empty(), "{left:?}");
        }
    }

    pub fn index(&self, path: &str) -> Vec<Value> {
        let file = self
            .0
            .join("auris/marketplaces/acme/auris-packages/index")
            .join(path);
        let lines = fs::read_to_string(file).unwrap();
        lines
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }
}

pub fn hex(bytes: &[u8]) -> String {
    let hash = Sha256::digest(bytes);
    hash.iter().map(|b| format!("{b:02x}")).collect()
}
