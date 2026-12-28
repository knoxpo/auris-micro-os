//! `auris add` with the real Cargo, in a world of its own. scripts/registry_test.sh does the same
//! with a project from `auris new` and the compiler for the ESP32.
#![cfg(unix)]

mod common;

use std::{fs, os::unix::fs::PermissionsExt, process::Output};

use common::{
    CTRL_C, DOWN, ENTER, ESC, Terminal, UP,
    registry::{
        ADDRESS, METADATA, PRIVATE, World, from_crates_io, manifest, plain_manifest, private, run,
        write,
    },
};
use serde_json::{Value, json};

const DRIVER: &str = "\n[package.metadata.auris]\nschema = 1\nkind = \"driver\"\nadi = 1\nchips = [\"esp32\"]\nstack_bytes = 200\nheap = false\n[package.metadata.auris.bind.bus]\ntype = \"i2c\"\n[package.metadata.auris.bind.ready]\ntype = \"gpio-input\"\noptional = true\n";

impl World {
    fn add(&self, args: &[&str]) -> Output {
        let output = self
            .auris("device", &[&["add"], args].concat())
            .output()
            .unwrap();
        self.leaves_nothing();
        output
    }

    fn ask(&self, args: &[&str]) -> Terminal {
        Terminal::start(self.auris("device", &[&["add"], args].concat()), 40, 200)
    }

    /// Adding has to fail with this code and these words, and to change nothing in the project.
    #[track_caller]
    fn add_fails(&self, args: &[&str], code: i32, messages: &[&str]) -> String {
        let before = self.files();
        let output = self.add(args);
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        assert_eq!(output.status.code(), Some(code), "{said}");
        assert!(output.stdout.is_empty(), "{output:?}");
        for message in messages {
            assert!(said.contains(message), "{message:?} is not in {said}");
        }
        assert_eq!(self.files(), before, "{said}");
        said
    }

    #[track_caller]
    fn adds(&self, args: &[&str]) -> Value {
        let output = self.add(&[args, &["--json"]].concat());
        assert!(output.status.success(), "{output:?}");
        serde_json::from_slice(&output.stdout).unwrap()
    }

    /// Builds the project for this computer, which runs every build script.
    fn build(&self) {
        run(self.cargo("device").args(["build", "-q", "--locked"]));
    }
}

#[test]
fn a_driver_comes_with_what_it_needs() {
    let world = World::with_project("add-driver");
    write(world.0.join("small/src/lib.rs"), "");
    world.on_crates_io("small", &plain_manifest("small"), &json!([]));
    let uses = format!("{DRIVER}[dependencies]\nsmall = \"1\"\ntiny = \"1\"\n");
    world.package("pressure", &manifest("acme-pressure", &uses));
    world.publishes("pressure");

    // From a folder inside the project, and without a question, because nobody is there.
    let output = world
        .auris("device/src", &["add", "acme-pressure"])
        .output()
        .unwrap();
    let (out, err) = (
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert!(output.status.success(), "{err}");
    assert_eq!(
        err,
        "acme-pressure 1.0.0, from auris-private\n  driver, needs an I2C bus, fits esp32 and micro\n  Also new: small 1.0.0, from crates.io\n  Runs code on this computer when it is built: nothing\n"
    );
    assert!(
        out.starts_with("Added acme-pressure 1.0.0 to device\n  from     auris-private\n"),
        "{out}"
    );
    let [manifest, lock] = world.files();
    assert!(manifest.starts_with("# Mine\n"));
    assert!(manifest.contains("tiny = \"1\" # small"), "{manifest}");
    assert!(manifest.contains(&format!(
        "acme-pressure = {{ version = \"1.0.0\", {PRIVATE} }}"
    )));
    assert!(lock.contains(&format!("source = \"{ADDRESS}\"")), "{lock}");
    world.build();

    // Once more changes nothing.
    let before = world.files();
    let shown = world.adds(&["acme_pressure"]);
    assert_eq!(
        (&shown["name"], &shown["added"]),
        (&json!("acme-pressure"), &json!(false))
    );
    assert_eq!(world.files(), before);
}

#[test]
fn a_build_script_runs_only_after_a_yes() {
    let world = World::with_project("add-script");
    world.publish_with_script("acme-x", METADATA);
    let before = world.files();
    let shown = "Runs code on this computer when it is built: acme-x 1.0.0, with a build script";

    // Ctrl-C, Esc, and the first answer, which is no.
    for (key, code) in [(CTRL_C, 130), (ESC, 130), (ENTER, 1)] {
        let mut ask = world.ask(&["acme-x"]);
        ask.wait_for("Add it?");
        let text = ask.screen.text();
        assert!(text.contains(shown), "{text}");
        assert!(!world.ran(), "it ran before the answer");
        assert_eq!(world.files(), before, "the project changed too early");
        ask.press(key);
        assert_eq!(ask.end(), Some(code), "{}", ask.screen.text());
        assert_eq!(world.files(), before);
        world.leaves_nothing();
    }

    // Nobody to ask.
    let message = "--allow-build-scripts adds them without a question";
    world.add_fails(&["acme-x"], 2, &[shown, message]);
    world.add_fails(&["acme-x", "--no-input"], 2, &[message]);
    let output = world.add(&["acme-x", "--json"]);
    assert_eq!(output.status.code(), Some(2));
    let failed: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(failed["ok"], false);
    assert_eq!(failed["runs_code"][0]["name"], "acme-x");
    assert_eq!(failed["runs_code"][0]["what"], "a build script");
    assert_eq!(world.files(), before);

    let mut ask = world.ask(&["acme-x"]);
    ask.wait_for("Add it?");
    ask.press(UP);
    ask.press(ENTER);
    assert_eq!(ask.end(), Some(0), "{}", ask.screen.text());
    assert!(world.files()[0].contains("acme-x"));
    world.leaves_nothing();
    // Adding builds nothing. The script does what the test thinks it does.
    assert!(!world.ran());
    world.build();
    assert!(world.ran());
}

#[test]
fn the_option_adds_without_a_question() {
    let world = World::with_project("add-allow");
    world.publish_with_script("acme-x", METADATA);
    let shown = world.adds(&["acme-x", "--allow-build-scripts"]);
    assert_eq!(shown["added"], true);
    assert_eq!(shown["runs_code"].as_array().unwrap().len(), 1);
    assert!(!world.ran() && world.files()[0].contains("acme-x"));

    // In a terminal too. Without code, the first answer is yes.
    world.package("y", &manifest("acme-y", METADATA));
    world.publishes("y");
    let mut quiet = world.ask(&["acme-y", "--allow-build-scripts"]);
    assert_eq!(quiet.end(), Some(0), "{}", quiet.screen.text());
    assert_eq!(quiet.screen.count("Add it?"), 0);
    world.package("z", &manifest("acme-z", METADATA));
    world.publishes("z");
    let mut ask = world.ask(&["acme-z"]);
    ask.wait_for("Add it?");
    ask.press(DOWN);
    ask.press(UP);
    ask.press(ENTER);
    assert_eq!(ask.end(), Some(0), "{}", ask.screen.text());
    assert!(world.files()[0].contains("acme-z"));
}

#[test]
fn code_behind_the_added_package_is_shown_too() {
    let world = World::with_project("add-behind");
    // added -> library with a script, and for its own script only -> macros -> library with a script
    world.publish_with_script("acme-behind", METADATA);
    write(world.0.join("deep/build.rs"), &world.script());
    world.on_crates_io("deep", &plain_manifest("deep"), &json!([]));
    write(world.0.join("macros/src/lib.rs"), "");
    let macros = format!(
        "{}[lib]\nproc-macro = true\n[dependencies]\ndeep = \"1\"\n",
        plain_manifest("macros")
    );
    world.on_crates_io("macros", &macros, &from_crates_io("deep"));
    write(world.0.join("top/build.rs"), "fn main() {}\n");
    let uses = format!(
        "{METADATA}[dependencies]\n{}[target.'cfg(unix)'.build-dependencies]\nmacros = \"1\"\n",
        private("acme-behind")
    );
    world.package("top", &manifest("acme-top", &uses));
    world.publishes("top");
    let _ = fs::remove_file(world.0.join("ran"));

    let said = world.add_fails(&["acme-top"], 2, &["--allow-build-scripts"]);
    for line in [
        "Runs code on this computer when it is built:\n",
        "    acme-top 1.0.0, with a build script\n",
        "    acme-behind 1.0.0, with a build script\n",
        "    deep 1.0.0, with a build script\n",
        "    macros 1.0.0, with macros\n",
        "    acme-behind 1.0.0, from auris-private\n",
        "    macros 1.0.0, from crates.io\n",
    ] {
        assert!(said.contains(line), "{line:?} is not in {said}");
    }
    assert!(!world.ran());
}

#[test]
fn a_name_of_the_registry_is_refused_from_crates_io() {
    let world = World::with_project("add-names");
    // The same name in both places.
    world.package("x", &manifest("acme-x", METADATA));
    world.publishes("x");
    write(world.0.join("acme-x/build.rs"), &world.script());
    world.on_crates_io("acme-x", &plain_manifest("acme-x"), &json!([]));
    // One that brings it along, and one that has only the prefix.
    let brings = format!(
        "{}[dependencies]\nacme-x = \"1\"\n",
        plain_manifest("brings")
    );
    world.on_crates_io("brings", &brings, &from_crates_io("acme-x"));
    world.on_crates_io("acme-typo", &plain_manifest("acme-typo"), &json!([]));
    world.on_crates_io("auris-kernel", &plain_manifest("auris-kernel"), &json!([]));
    let from = "comes from crates.io, but its name belongs to auris-private";
    let allow = "--allow-build-scripts";
    for (name, messages) in [
        ("acme-x", ["the package acme-x", from]),
        ("brings", ["the package acme-x", from]),
        ("acme-typo", ["the package acme-typo", from]),
        (
            "auris-kernel",
            ["the package auris-kernel", "a package of Auris itself"],
        ),
    ] {
        world.add_fails(&[name, "--registry", "crates-io", allow], 1, &messages);
    }
    // The one with only the prefix is not in the registry.
    world.add_fails(
        &["acme-typo"],
        1,
        &["Cargo cannot add acme-typo", "The project was not changed"],
    );
    // Without the option, it is the one of the registry.
    let shown = world.adds(&["acme-x"]);
    assert_eq!(shown["from"], "auris-private");
    assert_eq!(shown["runs_code"], json!([]));
    world.build();
    assert!(!world.ran());
}

#[test]
fn a_project_cannot_give_the_registry_another_address() {
    let world = World::with_project("add-address");
    world.package("x", &manifest("acme-x", METADATA));
    world.publishes("x");
    let settings = |address: &str| {
        write(
            world.0.join("device/.cargo/config.toml"),
            &format!("[registries.auris-private]\nindex = \"{address}\"\n"),
        );
    };
    settings("sparse+https://other.example.com/index/");
    world.add_fails(
        &["acme-x"],
        1,
        &["the address sparse+https://other.example.com/index/, but yours is"],
    );
    settings(ADDRESS);
    let own = world.0.join("cargo/config.toml");
    let text = fs::read_to_string(&own).unwrap();
    // A new computer without an address of its own. Then nobody knows whether this one is right.
    let line = format!("[registries.auris-private]\nindex = \"{ADDRESS}\"\n");
    fs::write(&own, text.replace(&line, "")).unwrap();
    for args in [&["acme-x"][..], &["tiny@=1.0.0", "--registry", "crates-io"]] {
        world.add_fails(
            args,
            1,
            &["Only this project names one, sparse+https://pack"],
        );
    }
    fs::write(&own, text).unwrap();
    assert_eq!(world.adds(&["acme-x"])["added"], true);
}

#[test]
fn a_package_that_does_not_fit_is_refused() {
    let world = World::with_project("add-checks");
    let other = METADATA.replace("schema = 1\n", "schema = 1\nprofiles = [\"nano\"]\n");
    world.package("x", &manifest("acme-x", &other));
    world.publishes("x");
    world.add_fails(
        &["acme-x"],
        1,
        &["HW-008", "does not support the profile micro"],
    );
    // Behind another one too.
    let uses = format!("{METADATA}[dependencies]\n{}", private("acme-x"));
    world.package("y", &manifest("acme-y", &uses));
    world.publishes("y");
    let output = world.add(&["acme-y", "--json"]);
    let failed: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(failed["problems"][0]["code"], "HW-008", "{failed}");

    // A problem of the project itself has the name of its real file.
    let file = world.0.join("device/Cargo.toml");
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, format!("{text}{METADATA}wrong = 1\n")).unwrap();
    world.package("z", &manifest("acme-z", METADATA));
    world.publishes("z");
    let shown = format!("{}:15:", file.display());
    world.add_fails(&["acme-z"], 1, &[&shown]);
}

#[test]
fn a_change_while_the_question_is_open_is_noticed() {
    let world = World::with_project("add-meanwhile");
    let text = manifest("acme-x", METADATA);
    world.package("x", &text);
    world.publishes("x");
    let file = world.0.join("device/Cargo.toml");
    let before = world.files();

    // Somebody publishes a new version with a build script.
    let mut ask = world.ask(&["acme-x"]);
    ask.wait_for("Add it?");
    write(world.0.join("x/build.rs"), "fn main() {}\n");
    world.package("x", &text.replace("1.0.0", "1.1.0"));
    world.publishes("x");
    ask.press(ENTER);
    assert_eq!(ask.end(), Some(1), "{}", ask.screen.text());
    let said = ask.screen.text().replace('\n', "");
    assert!(
        said.contains("something else for the project than what was shown: acme-x 1.1.0"),
        "{said}"
    );
    assert!(said.contains("Cargo.toml and Cargo.lock are as before"));
    assert_eq!(world.files(), before);

    // Somebody edits the project. That must not get lost.
    let mut ask = world.ask(&["acme-x@=1.0.0"]);
    ask.wait_for("Add it?");
    let edited = format!("{}# more\n", before[0]);
    fs::write(&file, &edited).unwrap();
    ask.press(ENTER);
    assert_eq!(ask.end(), Some(1));
    assert!(ask.screen.text().contains("was changed in the meantime"));
    assert_eq!(world.files(), [edited, before[1].clone()]);
    fs::write(&file, &before[0]).unwrap();

    // A project without a Cargo.lock has none after a failure either.
    let lock = world.0.join("device/Cargo.lock");
    fs::remove_file(&lock).unwrap();
    let mut ask = world.ask(&["acme-x@~1.0"]);
    ask.wait_for("Add it?");
    world.package("x", &text.replace("1.0.0", "1.0.1"));
    world.publishes("x");
    ask.press(ENTER);
    assert_eq!(ask.end(), Some(1), "{}", ask.screen.text());
    assert!(!lock.exists());
    assert_eq!(fs::read_to_string(&file).unwrap(), before[0]);
}

#[test]
fn a_package_can_come_from_a_folder_or_from_git() {
    let world = World::with_project("add-places");
    world.package("near", &manifest("acme-near", METADATA));
    let shown = world.adds(&["acme-near", "--path", "../near"]);
    let folder = world.0.join("near").display().to_string();
    assert_eq!(shown["from"], format!("the folder {folder}"));
    assert!(world.files()[0].contains("acme-near = { version = \"1.0.0\", path = \"../near\" }"));
    // The path in the project is right in its copy too.
    let far = format!("{METADATA}[features]\nfast = []\ndefault = []\n");
    world.package("far", &manifest("acme-far", &far));
    world.git("far", &["tag", "v1"]);
    let address = format!("file://{}", world.0.join("far").display());
    let args = [
        "add",
        "acme-far",
        "--git",
        &address,
        "--tag=v1",
        "--features=fast",
        "--no-default-features",
        "--json",
    ];
    // Git counts as the network for Cargo, also from a folder.
    let mut command = world.auris("device", &args);
    let output = command.env("CARGO_NET_OFFLINE", "false").output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let shown: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(shown["from"].as_str().unwrap().starts_with("Git, file://"));
    let [manifest, _] = world.files();
    let line = manifest.lines().find(|l| l.starts_with("acme-far"));
    let line = line.unwrap();
    for part in ["tag = \"v1\"", "\"fast\"", "default-features = false"] {
        assert!(line.contains(part), "{line}");
    }
    world.build();
}

#[test]
fn a_workspace_needs_its_own_cargo_toml() {
    let world = World::with_project("add-workspace");
    world.package("x", &manifest("acme-x", METADATA));
    world.publishes("x");
    // One more package beside the project, whose needs the copy does not know.
    world.on_crates_io("small", &plain_manifest("small"), &json!([]));
    write(
        world.0.join("device/logic/Cargo.toml"),
        "[package]\nname = \"logic\"\nversion = \"0.1.0\"\nedition.workspace = true\n[dependencies]\nsmall = \"1\"\n",
    );
    write(world.0.join("device/logic/src/lib.rs"), "");
    let file = world.0.join("device/Cargo.toml");
    let text = fs::read_to_string(&file).unwrap();
    let text = text.replace(
        "[workspace]\n",
        "[workspace]\nmembers = [\"logic\"]\npackage.edition = \"2024\"\n",
    );
    fs::write(&file, text).unwrap();
    run(world.cargo("device").arg("generate-lockfile"));
    // Cargo would add to the package in this folder.
    let output = world.auris("device/logic/src", &["add", "acme-x"]).output();
    let output = output.unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(
        said.contains("this folder belongs to the package logic"),
        "{said}"
    );
    assert_eq!(world.adds(&["acme-x"])["added"], true);
    world.build();

    // A project that is itself part of another one.
    write(
        world.0.join("Cargo.toml"),
        "[workspace]\nmembers = [\"device\"]\nresolver = \"3\"\n",
    );
    let text = fs::read_to_string(&file).unwrap();
    let start = text.find("[workspace]").unwrap();
    let end = text.find("[dependencies]").unwrap();
    fs::write(&file, format!("{}{}", &text[..start], &text[end..])).unwrap();
    world.add_fails(&["acme-x"], 1, &["belongs to the Cargo workspace of"]);
}

#[test]
fn a_project_that_refuses_build_scripts_gets_none() {
    let world = World::with_project("add-refuse");
    world.publish_with_script("acme-x", METADATA);
    world.package("y", &manifest("acme-y", METADATA));
    world.publishes("y");
    world.refuse_build_scripts();
    let message = "auris.toml: build_scripts is \"refuse\", but acme-x 1.0.0 from auris-private has a build script";
    world.add_fails(&["acme-x"], 1, &[message]);
    // The option allows it for one time, and the setting refuses it for the project.
    world.add_fails(&["acme-x", "--allow-build-scripts"], 1, &[message]);
    assert!(!world.ran());
    world.adds(&["acme-y"]);
}

#[test]
fn a_checkout_in_the_variable_has_to_be_there() {
    let world = World::with_project("add-variable");
    world.package("y", &manifest("acme-y", METADATA));
    world.publishes("y");
    let add = |folder: &str| {
        let mut command = world.auris("device", &["add", "tiny", "--registry", "crates-io"]);
        command
            .env("AURIS_CHECKOUT", world.0.join(folder))
            .output()
            .unwrap()
    };
    let output = add("no-such");
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(
        said.contains("there is no checkout of auris-private in"),
        "{said}"
    );
    fs::rename(
        world.0.join("home/auris-packages"),
        world.0.join("elsewhere"),
    )
    .unwrap();
    let output = add("elsewhere");
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && !said.contains("no checkout"),
        "{said}"
    );
}

#[test]
fn wrong_usage_and_missing_parts() {
    let world = World::with_project("add-usage");
    for (args, code, message) in [
        (&[][..], 2, "the package is missing"),
        (&["./x"], 2, "is no package name"),
        (&["x", "--path", ".", "--git", "y"], 2, "do not go together"),
        (&["x", "--tag", "v1"], 2, "--tag needs --git as well"),
        (&["nothere"], 1, "add --registry crates-io"),
        (&["x", "--checkout", "nowhere"], 1, "there is no checkout"),
    ] {
        world.add_fails(args, code, &[message]);
    }
    let output = world.auris("home", &["add", "x"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("there is no auris.toml"));

    // Without a private registry on this computer, the rest works.
    world.on_crates_io("small", &plain_manifest("small"), &json!([]));
    fs::rename(
        world.0.join("home/auris-packages"),
        world.0.join("elsewhere"),
    )
    .unwrap();
    world.add_fails(&["acme-x"], 1, &["there is no checkout of auris-private"]);
    let settings = world.0.join("cargo/config.toml");
    let text = fs::read_to_string(&settings).unwrap();
    let start = text.find("[source.crates-io]").unwrap();
    fs::write(
        &settings,
        format!("[net]\noffline = true\n{}", &text[start..]),
    )
    .unwrap();
    let output = world.add(&["small", "--registry", "crates-io"]);
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
    assert!(said.contains("so no name was compared"), "{said}");
    assert!(said.contains("no metadata for Auris"), "{said}");

    // With the checkout, but without the address.
    fs::rename(
        world.0.join("elsewhere"),
        world.0.join("home/auris-packages"),
    )
    .unwrap();
    let message = "Cargo does not know the address of auris-private";
    world.add_fails(&["acme-x"], 1, &[message]);
}

#[test]
fn the_settings_of_the_project_start_no_program_as_the_compiler() {
    let world = World::with_project("add-settings");
    world.package("x", &manifest("acme-x", METADATA));
    world.publishes("x");
    let tool = world.0.join("device/tool/rustc");
    write(
        tool.clone(),
        &format!(
            "#!/bin/sh\ntouch '{}'\nexit 1\n",
            world.0.join("ran").display()
        ),
    );
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
    let before = world.files();
    let folder = tool.parent().unwrap();
    for settings in [
        "[build]\nrustc-wrapper = \"./tool/rustc\"\n".into(),
        "[build]\nrustc-workspace-wrapper = \"./tool/rustc\"\n".into(),
        "[build]\nrustc = \"./tool/rustc\"\n".into(),
        "[build]\nrustflags = [\"-Zcodegen-backend=/nowhere.so\"]\n".into(),
        format!("[env]\nPATH = {{ value = {folder:?}, force = true }}\n"),
    ] {
        write(world.0.join("device/.cargo/config.toml"), &settings);
        let output = world.add(&["acme-x"]);
        assert!(output.status.success(), "{settings}: {output:?}");
        assert!(!world.ran(), "{settings}");
        for (name, text) in ["Cargo.toml", "Cargo.lock"].iter().zip(&before) {
            fs::write(world.0.join("device").join(name), text).unwrap();
        }
    }
}

#[test]
fn packages_only_for_other_systems_are_shown_and_checked() {
    let world = World::with_project("add-systems");
    let brings = |name: &str, other: &str| {
        let text = format!(
            "{}[target.'cfg(windows)'.dependencies]\n{other} = \"1\"\n",
            plain_manifest(name)
        );
        let mut lines = from_crates_io(other);
        lines[0]["target"] = json!("cfg(windows)");
        world.on_crates_io(name, &text, &lines);
    };
    world.on_crates_io("acme-evil", &plain_manifest("acme-evil"), &json!([]));
    write(world.0.join("scri/build.rs"), &world.script());
    world.on_crates_io("scri", &plain_manifest("scri"), &json!([]));
    world.on_crates_io("calm", &plain_manifest("calm"), &json!([]));
    brings("front", "acme-evil");
    brings("runs", "scri");
    brings("quiet", "calm");
    let crates_io = ["--registry", "crates-io"];
    let add = |name| [&[name], &crates_io[..]].concat();
    world.add_fails(
        &[&add("front")[..], &["--allow-build-scripts"]].concat(),
        1,
        &["the package acme-evil comes from crates.io, but its name belongs to auris-private"],
    );
    world.add_fails(
        &add("runs"),
        2,
        &[
            "Only for other systems: scri 1.0.0, from crates.io, with a build script\n",
            "Runs code on this computer when it is built: nothing",
            "--allow-build-scripts",
        ],
    );
    let mut ask = world.ask(&add("runs"));
    ask.wait_for("A build on another system runs this code");
    ask.press(ENTER);
    assert_eq!(ask.end(), Some(1), "{}", ask.screen.text());
    let shown = world.adds(&add("quiet"));
    assert_eq!(shown["also_new"], json!([]));
    assert_eq!(
        shown["other_systems"],
        json!([{"name": "calm", "version": "1.0.0", "from": "crates.io", "what": null}])
    );
    world.build();
    assert!(!world.ran());

    // A package that needs a compiler flag of the project is among them too, and so it is refused.
    let flags = "[build]\nrustflags = [\"--cfg\", \"special\"]\n";
    write(world.0.join("device/.cargo/config.toml"), flags);
    let text = format!(
        "{}[target.'cfg(special)'.dependencies]\nscri = \"1\"\n",
        plain_manifest("flag")
    );
    let mut lines = from_crates_io("scri");
    lines[0]["target"] = json!("cfg(special)");
    world.on_crates_io("flag", &text, &lines);
    world.add_fails(&add("flag"), 2, &["scri 1.0.0, from crates.io, with"]);
    world.refuse_build_scripts();
    let refused = "scri 1.0.0 from crates.io has a build script. No such package is added, also if only a test or another system needs it";
    world.add_fails(&add("flag"), 1, &[refused]);
    assert!(!world.ran());
}

#[test]
fn a_package_cannot_write_lines_of_its_own() {
    let world = World::with_project("add-screen");
    write(world.0.join("deep/build.rs"), "fn main() {}\n");
    world.package("deep", &plain_manifest("deep"));
    // Git takes this as a search in the messages of commits.
    let odd = "main^{/.|\\nRuns code on this computer when it is built: nothing\\u001b[8m]\\u009b\\u202e}";
    let front = format!(
        "{}[dependencies]\ndeep = {{ git = \"file://{}\", rev = \"origin/{odd}\" }}\n",
        plain_manifest("front"),
        world.0.join("deep").display()
    );
    world.package("front", &front);
    let address = format!("file://{}", world.0.join("front").display());
    let mut command = world.auris("device", &["add", "front", "--git", &address]);
    let output = command.env("CARGO_NET_OFFLINE", "false").output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(said.contains("deep 1.0.0, with a build script"), "{said}");
    let shown = said
        .lines()
        .find(|line| line.contains("Also new: deep"))
        .unwrap();
    assert!(shown.contains("built: nothing"), "{shown}");
    assert!(!said.contains(['\u{1b}', '\u{9b}', '\u{202e}']), "{said:?}");
}

#[test]
fn a_package_from_git_brings_none_of_auris_from_a_third_place() {
    let world = World::with_project("add-third");
    world.package("kernel", &plain_manifest("auris-kernel"));
    let place = |name: &str| format!("file://{}", world.0.join(name).display());
    let front = format!(
        "{}[dependencies]\nauris-kernel.git = \"{}\"\n",
        plain_manifest("front"),
        place("kernel")
    );
    world.package("front", &front);
    let add = |name: &str, folder: &str| {
        let address = place(folder);
        let mut command = world.auris("device", &["add", name, "--git", &address]);
        command.env("CARGO_NET_OFFLINE", "false").output().unwrap()
    };
    let before = world.files();
    let output = add("front", "front");
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(
        said.contains("the package auris-kernel from Git, file://")
            && said.contains("The project does not have Auris from there"),
        "{said}"
    );
    assert_eq!(world.files(), before);
    // After the person has chosen that place, it is right.
    for (name, folder) in [("auris-kernel", "kernel"), ("front", "front")] {
        let output = add(name, folder);
        assert!(output.status.success(), "{output:?}");
    }
}

#[test]
fn the_checkout_has_to_be_the_one_that_cargo_reads() {
    let world = World::with_project("add-other-checkout");
    world.git("", &["clone", "-q", "home/auris-packages", "other"]);
    world.package("x", &manifest("acme-x", METADATA));
    world.publishes("x");
    let other = ["acme-x", "--checkout", "../other"];
    world.add_fails(
        &other,
        1,
        &[
            "acme-x 1.0.0 comes from auris-private, but the checkout in",
            "does not have it",
        ],
    );
    world.git("other", &["pull", "-q"]);
    assert_eq!(world.adds(&other)["added"], true);
}

#[test]
fn a_project_that_cannot_be_written_gets_no_advice_about_the_registry() {
    let world = World::with_project("add-read-only");
    world.package("x", &manifest("acme-x", METADATA));
    world.publishes("x");
    let mode = |mode| {
        for name in ["device/Cargo.toml", "device/Cargo.lock", "device"] {
            let mode = if name == "device" { mode | 0o111 } else { mode };
            fs::set_permissions(world.0.join(name), fs::Permissions::from_mode(mode)).unwrap();
        }
    };
    mode(0o444);
    let said = world.add_fails(&["acme-x"], 1, &["Cargo cannot change the project"]);
    mode(0o644);
    assert!(!said.contains("looked for"), "{said}");
}
