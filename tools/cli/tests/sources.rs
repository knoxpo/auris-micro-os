//! What `auris build` refuses because of where a package comes from or what it runs on this computer,
//! with the real Cargo, in a world of its own. Nothing here can compile for the ESP32. A project that
//! passes ends at the next check, because it does not use Auris. scripts/registry_test.sh has one that
//! does.
#![cfg(unix)]

mod common;

use std::fs;

use common::registry::{
    METADATA, World, from_crates_io, manifest, plain_manifest, private, run, write,
};
use serde_json::{Value, json};

/// The end of a project that passed.
const PASSED: &str = "the project has to use the auris package";
const FROM_CRATES_IO: &str = "comes from crates.io, but its name belongs to auris-private";

impl World {
    fn with_build(test: &str) -> Self {
        let world = Self::with_project(test);
        world.with_build_tools();
        world
    }

    /// These lines are the dependencies of the project now.
    fn uses(&self, dependencies: &str) {
        let file = self.0.join("device/Cargo.toml");
        let text = fs::read_to_string(&file).unwrap();
        let start = text.split("[dependencies]\n").next().unwrap();
        fs::write(file, format!("{start}[dependencies]\n{dependencies}")).unwrap();
        let _ = fs::remove_file(self.0.join("device/Cargo.lock"));
        // For Git, also if the address is a folder.
        let mut lock = self.cargo("device");
        lock.env("CARGO_NET_OFFLINE", "false");
        run(lock.arg("generate-lockfile"));
        let _ = fs::remove_file(self.0.join("ran"));
    }

    fn cargo_settings(&self, text: &str) {
        write(self.0.join("device/.cargo/config.toml"), text);
    }

    /// `auris build` has to fail with these words, before Cargo compiles anything. Returns what it said
    /// and the starts of Cargo and the compiler.
    #[track_caller]
    fn build_fails(&self, args: &[&str], messages: &[&str]) -> (String, Vec<String>) {
        self.build_fails_with("", args, messages)
    }

    /// The same with these flags for the compiler in RUSTFLAGS.
    #[track_caller]
    fn build_fails_with(
        &self,
        flags: &str,
        args: &[&str],
        messages: &[&str],
    ) -> (String, Vec<String>) {
        let _ = fs::remove_file(self.0.join("calls"));
        let flash = self.0.join("device/target/auris/flash.bin");
        write(flash.clone(), "of an older build");
        let mut command = self.auris("device", &[&["build"], args].concat());
        // An empty one would win over the settings.
        if !flags.is_empty() {
            command.env("RUSTFLAGS", flags);
        }
        let output = command.output().unwrap();
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        assert_eq!(output.status.code(), Some(1), "{said}");
        for message in messages {
            assert!(said.contains(message), "{message:?} is not in {said}");
        }
        let calls = fs::read_to_string(self.0.join("calls")).unwrap();
        let calls: Vec<_> = calls.lines().map(str::to_owned).collect();
        assert!(
            !calls
                .iter()
                .any(|c| c.contains("cargo build") && !c.contains("--unit-graph")),
            "{calls:?}"
        );
        assert!(!self.0.join("ran").exists(), "a build script ran");
        // Cargo notes there what it knows about the compiler, and nothing else.
        let made = fs::read_dir(self.0.join("device/target")).unwrap();
        let mut made: Vec<_> = made.map(|entry| entry.unwrap().file_name()).collect();
        made.retain(|name| name != ".rustc_info.json");
        assert_eq!(made, ["auris"]);
        assert!(!flash.exists(), "an older program is still there");
        self.leaves_nothing();
        (said, calls)
    }

    #[track_caller]
    fn passes(&self) -> (String, Vec<String>) {
        self.build_fails(&[], &[PASSED])
    }

    /// Puts a package with a build script, which nobody has run yet, on the stand-in for crates.io.
    fn script_on_crates_io(&self, name: &str, rest: &str, dependencies: &Value) {
        write(self.0.join(name).join("build.rs"), &self.script());
        let manifest = format!("{}{rest}", plain_manifest(name));
        self.on_crates_io(name, &manifest, dependencies);
    }
}

#[test]
fn a_name_of_the_registry_from_crates_io_is_refused() {
    let world = World::with_build("build-names");
    world.package("x", &manifest("acme-x", METADATA));
    world.publishes("x");
    // The same name in both places, and one with only the prefix. A build script would tell.
    world.script_on_crates_io("acme-x", "", &json!([]));
    world.script_on_crates_io("acme-typo", "", &json!([]));
    let brings = format!(
        "{}[dependencies]\nacme-x = \"1\"\n",
        plain_manifest("brings")
    );
    world.on_crates_io("brings", &brings, &from_crates_io("acme-x"));
    world.on_crates_io("auris-kernel", &plain_manifest("auris-kernel"), &json!([]));
    for (uses, name) in [
        ("acme-x = \"1\"\n", "acme-x"),
        ("acme-typo = \"1\"\n", "acme-typo"),
        ("brings = \"1\"\n", "acme-x"),
        (
            "other = { package = \"acme-x\", version = \"1\" }\n",
            "acme-x",
        ),
        // Only the build script of the project uses it, and only on this computer.
        (
            "[target.'cfg(unix)'.build-dependencies]\nacme-x = \"1\"\n",
            "acme-x",
        ),
        // Not on this computer, but the next person can have such a one.
        (
            "[target.'cfg(windows)'.dependencies]\nacme-x = \"1\"\n",
            "acme-x",
        ),
        ("[dev-dependencies]\nacme-x = \"1\"\n", "acme-x"),
    ] {
        world.uses(uses);
        let message = format!("device/Cargo.toml: the package {name} {FROM_CRATES_IO}");
        let hint = "Nothing was compiled, and no build script ran";
        world.build_fails(&[], &[&message, hint]);
        world.build_fails(&["--locked"], &[&message]);
    }
    let output = world
        .auris("device", &["build", "--json"])
        .output()
        .unwrap();
    let failed: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(failed["exit_code"], 1);
    let out = String::from_utf8_lossy(&output.stdout);
    assert_eq!(out.matches("\"warnings\"").count(), 1, "{out}");
    let text = failed["problems"][0]["text"].as_str().unwrap();
    assert!(text.contains(FROM_CRATES_IO), "{text}");

    world.uses("auris-kernel = \"1\"\n");
    let message =
        "the package auris-kernel from crates.io has the name of a package of Auris itself";
    world.build_fails(&[], &[message]);

    // The right one, and one that is nobody's.
    world.uses(&format!("{}tiny = \"1\"\n", private("acme-x")));
    let (said, _) = world.passes();
    assert!(!said.contains("no checkout"), "{said}");

    // Without the checkout, nothing says which names belong to the registry. The name of Auris still
    // does.
    let checkout = world.0.join("home/auris-packages");
    fs::rename(&checkout, world.0.join("elsewhere")).unwrap();
    world.uses("acme-typo = \"1\"\n");
    world.passes();
    world.uses("auris-kernel = \"1\"\n");
    world.build_fails(&[], &[message]);
}

#[test]
fn a_registry_of_somebody_else_cannot_have_the_name() {
    let world = World::with_build("build-address");
    world.package("x", &manifest("acme-x", METADATA));
    world.publishes("x");
    world.uses(&private("acme-x"));
    let (_, calls) = world.passes();
    assert!(calls.iter().any(|c| c.contains("address")), "{calls:?}");

    // The project gives the registry another address, where its own packages are.
    let other = "sparse+https://other.example.com/index/";
    let packages = world.0.join("home/auris-packages");
    write(
        world.0.join("device/.cargo/config.toml"),
        &format!(
            "[registries.auris-private]\nindex = \"{other}\"\n[source.other]\nregistry = \"{other}\"\nreplace-with = \"checkout\"\n[source.checkout]\nlocal-registry = \"{}\"\n",
            packages.display()
        ),
    );
    world.uses(&private("acme-x"));
    let message = format!("the package acme-x comes from {other}, but its name belongs");
    world.build_fails(&[], &[&message]);

    // Only the project names one.
    let settings = world.0.join("cargo/config.toml");
    let text = fs::read_to_string(&settings).unwrap();
    let text = text.replace(
        "[registries.auris-private]\nindex",
        "[registries.mine]\nindex",
    );
    fs::write(&settings, text).unwrap();
    world.build_fails(
        &[],
        &[
            "Cargo does not know the address of auris-private",
            "nothing says whether",
        ],
    );
}

#[test]
fn a_project_can_refuse_build_scripts() {
    let world = World::with_build("build-scripts");
    world.script_on_crates_io("deep", "", &json!([]));
    write(world.0.join("macros/src/lib.rs"), "");
    let macros = format!(
        "{}[lib]\nproc-macro = true\n[dependencies]\ndeep = \"1\"\n",
        plain_manifest("macros")
    );
    world.on_crates_io("macros", &macros, &from_crates_io("deep"));
    world.publish_with_script("acme-x", METADATA);
    // The script of the project itself is always allowed.
    write(world.0.join("device/build.rs"), &world.script());
    let uses = format!(
        "{}[target.'cfg(unix)'.build-dependencies]\nmacros = \"1\"\n",
        private("acme-x")
    );
    world.uses(&uses);
    world.passes();

    world.refuse_build_scripts();
    let is = "auris.toml: build_scripts is \"refuse\", but";
    let messages = [
        format!(
            "{is} acme-x 1.0.0 from auris-private has a build script, which would run on this computer. It is used by device."
        ),
        format!(
            "{is} deep 1.0.0 from crates.io has a build script, which would run on this computer. It is used by macros."
        ),
        format!(
            "{is} macros 1.0.0 from crates.io has macros, which would run on this computer. It is used by device."
        ),
    ];
    let messages = messages.each_ref().map(String::as_str);
    world.build_fails(&[], &messages);
    world.build_fails(&["--locked"], &messages);
    world.uses("tiny = \"1\"\n");
    world.passes();
}

#[test]
fn a_build_script_behind_a_compiler_flag_is_refused() {
    let world = World::with_build("build-flags");
    world.script_on_crates_io("deep", "", &json!([]));
    world.refuse_build_scripts();
    world.uses("[target.'cfg(special)'.dependencies]\ndeep = \"1\"\n");
    // Without the flag, nothing compiles it.
    world.passes();
    let message = "deep 1.0.0 from crates.io has a build script, which would run on this computer. It is used by device.";
    world.build_fails_with("--cfg special", &[], &[message]);
    world.cargo_settings("[build]\nrustflags = [\"--cfg\", \"special\"]\n");
    world.build_fails(&[], &[message]);
}

#[test]
fn only_what_the_build_compiles_is_refused() {
    let world = World::with_build("build-only");
    world.script_on_crates_io("deep", "", &json!([]));
    world.refuse_build_scripts();
    for table in [
        "target.'cfg(unix)'.dependencies",
        "target.'cfg(windows)'.dependencies",
        "dev-dependencies",
    ] {
        world.uses(&format!("[{table}]\ndeep = \"1\"\n"));
        world.passes();
    }
    // A tool for this computer in the same workspace.
    let desk = format!("{}[dependencies]\ndeep = \"1\"\n", plain_manifest("desk"));
    write(world.0.join("device/desk/Cargo.toml"), &desk);
    write(world.0.join("device/desk/src/main.rs"), "fn main() {}\n");
    let file = world.0.join("device/Cargo.toml");
    let text = fs::read_to_string(&file).unwrap();
    let text = text.replace("[workspace]", "[workspace]\nmembers = [\"desk\"]");
    fs::write(&file, text).unwrap();
    world.uses("tiny = \"1\"\n");
    world.passes();
    world.uses("deep = \"1\"\n");
    world.build_fails(&[], &["It is used by device. Use another package"]);
}

#[test]
fn a_package_from_git_brings_no_name_from_a_third_place() {
    let world = World::with_build("build-git");
    let place = |name: &str| format!("file://{}", world.0.join(name).display());
    world.package("x", &plain_manifest("acme-x"));
    world.package("kernel", &plain_manifest("auris-kernel"));
    let brings = format!(
        "{}[dependencies]\nacme-x.git = \"{}\"\nauris-kernel.git = \"{}\"\n",
        plain_manifest("brings"),
        place("x"),
        place("kernel")
    );
    world.package("brings", &brings);
    let uses = format!("brings.git = \"{}\"\n", place("brings"));
    world.uses(&uses);
    let x = format!("the package acme-x comes from Git, {}", place("x"));
    let kernel = format!("the package auris-kernel from Git, {}", place("kernel"));
    let hint = "If this address is right, name it in Cargo.toml too";
    world.build_fails(&[], &[&x, &kernel, hint]);

    // The project names one of them itself, and then both.
    let x_too = format!("{uses}acme-x.git = \"{}\"\n", place("x"));
    world.uses(&x_too);
    let (said, _) = world.build_fails(&[], &[&kernel]);
    assert!(!said.contains(&x), "{said}");
    let kernel_too = format!(
        "[target.'cfg(windows)'.dependencies]\nauris-kernel.git = \"{}\"\n",
        place("kernel")
    );
    world.uses(&format!("{x_too}{kernel_too}"));
    world.passes();
    // A [patch] names an address too.
    world.on_crates_io("acme-x", &plain_manifest("acme-x"), &json!([]));
    let patch = format!("[patch.crates-io]\nacme-x.git = \"{}\"\n", place("x"));
    world.uses(&format!("acme-x = \"1\"\n{patch}"));
    world.passes();

    // Without a checkout, only the names of Auris are known.
    fs::remove_dir_all(world.0.join("home/auris-packages")).unwrap();
    world.uses(&uses);
    let (said, _) = world.build_fails(&[], &[&kernel]);
    assert!(!said.contains(&x), "{said}");
}

#[test]
fn a_project_without_a_registry_is_as_quick_as_before() {
    let world = World::with_build("build-quick");
    // With and without a checkout on this computer.
    for _ in 0..2 {
        let (said, calls) = world.passes();
        assert!(!said.contains("checkout"), "{said}");
        let cargo: Vec<_> = calls.iter().filter(|c| c.starts_with("cargo")).collect();
        assert_eq!(cargo.len(), 1, "{calls:?}");
        let _ = fs::remove_dir_all(world.0.join("home/auris-packages"));
    }
}

#[test]
fn a_checkout_that_cannot_be_used_stops_the_build() {
    let world = World::with_build("build-checkout");
    let prefix = world.0.join("home/auris-packages/prefix");
    fs::write(&prefix, "Not one word\n").unwrap();
    world.build_fails(&[], &["prefix has to hold one word"]);
    fs::write(&prefix, "acme\n").unwrap();

    // Cargo works with another Cargo.lock than the one that is compared.
    let lock = world.0.join("device/Cargo.lock");
    let text = fs::read_to_string(&lock).unwrap();
    write(
        world.0.join("device/.cargo/config.toml"),
        &format!(
            "[resolver]\nlockfile-path = \"{}\"\n",
            world.0.join("device/other/Cargo.lock").display()
        ),
    );
    fs::write(&lock, text.replace("name = \"tiny\"", "name = \"tidy\"")).unwrap();
    world.build_fails(&[], &["Cargo uses tiny 1.0.0, but"]);
}

#[test]
fn an_old_lock_file_cannot_hide_what_cargo_uses() {
    let world = World::with_build("build-decoy");
    world.on_crates_io("acme-x", &plain_manifest("acme-x"), &json!([]));
    let lock = world.0.join("device/Cargo.lock");
    let old = fs::read_to_string(&lock).unwrap();
    // Only the build script uses it, so it is not among the packages for the chip.
    world.uses("tiny = \"1\"\n[target.'cfg(unix)'.build-dependencies]\nacme-x = \"1\"\n");
    world.build_fails(&[], &[FROM_CRATES_IO]);
    let other = world.0.join("device/other/Cargo.lock");
    write(other.clone(), &fs::read_to_string(&lock).unwrap());
    fs::write(&lock, &old).unwrap();
    world.cargo_settings(&format!(
        "[resolver]\nlockfile-path = \"{}\"\n",
        other.display()
    ));
    // This asks Cargo with the arguments of the build. scripts/registry_test.sh has the build itself.
    world.refuse_build_scripts();
    let (_, calls) = world.build_fails(&[], &["because --locked was passed"]);
    assert!(
        calls
            .last()
            .unwrap()
            .contains("--config resolver.lockfile-path="),
        "{calls:?}"
    );
    assert_eq!(fs::read_to_string(&lock).unwrap(), old);
}
