//! `auris publish` with the real Cargo and real Git, in a world of its own.
#![cfg(unix)]

mod common;

use std::{fs, os::unix::fs::PermissionsExt};

use common::registry::{ADDRESS, METADATA, World, hex, manifest, run, write};
use serde_json::{Value, json};

/// What is refused stops before Cargo packs anything, so nothing has to be there.
const OUTSIDE: &str = "git = \"https://example.com/x\"";

#[test]
fn cargo_finds_and_unpacks_what_was_published() {
    let world = World::new("whole");
    // The helper for tests has no version, so Cargo leaves it out.
    let bus = format!(
        "{METADATA}[features]\nfast = [\"dep:small\"]\n[dependencies]\nsmall = {{ package = \"tiny\", version = \"1\", optional = true }}\n[dev-dependencies]\nhelper = {{ path = \"../helper\" }}\n"
    );
    world.package("helper", &manifest("helper", ""));
    write(
        world.0.join("bus/src/lib.rs"),
        "#[cfg(feature = \"fast\")]\npub use small::TINY;\n",
    );
    world.package("bus", &manifest("acme-bus", &bus));
    let output = world.publish("bus/src", &[]);
    let (out, err) = (
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert!(output.status.success(), "{err}");
    let checkout = world.0.join("home/auris-packages");
    let packed = fs::read(checkout.join("acme-bus-1.0.0.crate")).unwrap();
    for text in [
        "Added acme-bus 1.0.0 to auris-private",
        "            src/lib.rs",
        &hex(&packed),
        "The checkout has no remote to push to.",
    ] {
        assert!(out.contains(text), "{text:?} is not in {out}");
    }
    assert!(!out.contains(" push\n") && err.contains("nothing was pulled"));
    assert!(world.git("bus", &["status", "--porcelain"]).is_empty());

    let user = format!(
        "{METADATA}[dependencies]\nacme-bus = {{ path = \"../bus\", version = \"1\", registry = \"auris-private\", features = [\"fast\"] }}\n"
    );
    world.package("pressure", &manifest("acme-pressure", &user));
    write(
        world.0.join("pressure/src/lib.rs"),
        "pub fn value() -> u8 { acme_bus::TINY }\n",
    );
    world.commit("pressure");
    let shown = world.publishes("pressure");
    assert_eq!(shown["ok"], true);
    assert_eq!(shown["next"], Value::Null);
    assert_eq!(shown["pulled"], false);
    let files = shown["files"].as_array().unwrap();
    assert!(files.contains(&json!("src/lib.rs")), "{shown}");

    // null means another thing in an index than in `cargo metadata`.
    let bus = &world.index("ac/me/acme-bus")[0];
    assert_eq!(bus["cksum"], hex(&packed));
    assert_eq!(bus["deps"].as_array().unwrap().len(), 1);
    assert_eq!(bus["deps"][0]["name"], "small");
    assert_eq!(bus["deps"][0]["package"], "tiny");
    let crates_io = "https://github.com/rust-lang/crates.io-index";
    assert_eq!(bus["deps"][0]["registry"], crates_io);
    let pressure = &world.index("ac/me/acme-pressure")[0];
    assert_eq!(pressure["deps"][0]["name"], "acme-bus");
    assert!(pressure["deps"][0].get("registry").unwrap().is_null());

    // One commit with two files, and nothing else left.
    let shown = ["show", "--format=%s", "--name-only", "HEAD"];
    assert_eq!(
        world.git("home/auris-packages", &shown),
        "Add acme-pressure 1.0.0\n\nacme-pressure-1.0.0.crate\nindex/ac/me/acme-pressure"
    );
    let status = ["status", "--porcelain"];
    assert_eq!(world.git("home/auris-packages", &status), "");

    // Cargo itself takes it from here.
    write(
        world.0.join("device/Cargo.toml"),
        "[package]\nname = \"device\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    write(
        world.0.join("device/src/main.rs"),
        "fn main() { println!(\"{}\", acme_pressure::value()) }\n",
    );
    let add = ["add", "acme-pressure", "--registry", "auris-private"];
    run(world.cargo("device").args(add));
    assert_eq!(run(world.cargo("device").args(["run", "-q"])), "7\n");
    let lock = fs::read_to_string(world.0.join("device/Cargo.lock")).unwrap();
    assert!(lock.contains(&format!("source = \"{ADDRESS}\"")), "{lock}");
    assert!(lock.contains(&hex(&packed)), "{lock}");
    let unpacked = world.0.join("cargo/registry/src");
    let folders: Vec<_> = fs::read_dir(unpacked)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert!(
        folders
            .iter()
            .any(|f| f.join("acme-pressure-1.0.0/src/lib.rs").exists()),
        "{folders:?}"
    );

    // Never the same version again, not even with another content.
    let already = "acme-bus 1.0.0 is in auris-private already";
    world.refuses("bus", &[already]);
    let text = fs::read_to_string(world.0.join("bus/Cargo.toml")).unwrap();
    world.package("bus", &text.replace("A test", "Another"));
    world.refuses("bus", &[already]);
    world.package(
        "bus",
        &text.replace("version = \"1.0.0\"", "version = \"1.1.0\""),
    );
    world.publishes("bus");
    let versions = world.index("ac/me/acme-bus");
    assert_eq!(&versions[0], bus);
    assert_eq!((versions.len(), &versions[1]["vers"]), (2, &json!("1.1.0")));
    // The new version reaches a project with an ordinary update.
    run(world.cargo("device").arg("update"));
    let lock = fs::read_to_string(world.0.join("device/Cargo.lock")).unwrap();
    assert!(lock.contains("name = \"acme-bus\"\nversion = \"1.1.0\""));
    assert_eq!(run(world.cargo("device").args(["run", "-q"])), "7\n");
}

#[test]
fn what_is_refused_changes_nothing() {
    let world = World::new("refusals");
    let right = manifest("acme-x", METADATA);
    let publish = "publish = [\"auris-private\"]\n";
    let with = |table: &str, dependency: &str| format!("{right}[{table}]\n{dependency}\n");
    for (change, message) in [
        (
            right.replace(METADATA, ""),
            "Cargo.toml: there is no [package.metadata.auris]",
        ),
        (
            right.replace("library", "tool"),
            "Cargo.toml:11: the kind tool is planned",
        ),
        (
            right.replace(publish, ""),
            "Write publish = [\"auris-private\"]",
        ),
        (
            right.replace(publish, "publish = false\n"),
            "Write publish = [\"auris-private\"]",
        ),
        (
            right.replace(publish, "publish = [\"auris-private\", \"crates-io\"]\n"),
            "Write publish = [\"auris-private\"]",
        ),
        (
            with("dependencies", &format!("x = {{ {OUTSIDE} }}")),
            "the dependency x comes from Git",
        ),
        (
            with(
                "dependencies",
                &format!("x = {{ {OUTSIDE}, version = \"1\" }}"),
            ),
            "the dependency x comes from Git",
        ),
        (
            with(
                "build-dependencies",
                &format!("x = {{ {OUTSIDE}, version = \"1\" }}"),
            ),
            "the dependency x comes from Git",
        ),
        (
            with("dependencies", "helper = { path = \"../helper\" }"),
            "the dependency helper comes from a folder",
        ),
        (
            with(
                "dependencies",
                "helper = { path = \"../helper\", version = \"1\" }",
            ),
            "the dependency helper comes from a folder",
        ),
        (
            with(
                "dev-dependencies",
                "helper = { path = \"../helper\", version = \"1\" }",
            ),
            "the dependency helper comes from a folder",
        ),
        (
            with("dependencies", "acme-typo = \"1\""),
            "the dependency acme-typo does not come from auris-private",
        ),
        (
            with(
                "dependencies",
                "short = { package = \"acme_typo\", version = \"1\" }",
            ),
            "the dependency acme_typo does not come from auris-private",
        ),
        (
            right.replace("acme-x", "pressure"),
            "has to start with acme-",
        ),
        (
            right.replace("acme-x", "auris-x"),
            "has to start with acme-",
        ),
        (right.replace("acme-x", "acme-"), "has to start with acme-"),
        (right.replace("acme-x", "acme_x"), "only small letters"),
        (right.replace("acme-x", "acme-X"), "only small letters"),
    ] {
        assert_ne!(change, right);
        world.package("helper", &manifest("helper", ""));
        world.package("x", &change);
        world.refuses("x", &[message]);
    }

    // All at once, and for a script.
    let several = right.replace(publish, "").replace("acme-x", "x");
    world.package("x", &several);
    world.refuses("x", &["Write publish =", "has to start with acme-"]);
    let output = world.publish("x", &["--json"]);
    assert_eq!(output.status.code(), Some(1));
    let shown: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        (&shown["ok"], &shown["exit_code"]),
        (&json!(false), &json!(1))
    );
    assert_eq!(shown["problems"].as_array().unwrap().len(), 2, "{shown}");
}

#[test]
fn a_name_that_the_registry_has_is_refused_from_crates_io_without_the_prefix_too() {
    let world = World::new("names");
    write(
        world.0.join("home/auris-packages/index/ti/ny/tiny"),
        "{\"name\":\"tiny\",\"vers\":\"0.1.0\",\"deps\":[],\"cksum\":\"\",\"features\":{},\"yanked\":false}\n",
    );
    world.commit("home/auris-packages");
    let uses = format!("{METADATA}[dependencies]\ntiny = \"1\"\n");
    world.package("x", &manifest("acme-x", &uses));
    world.refuses(
        "x",
        &["the dependency tiny does not come from auris-private"],
    );
}

#[test]
fn the_prefix_can_be_auris_and_names_of_auris_itself_stay_free() {
    let world = World::new("auris");
    fs::write(world.0.join("home/auris-packages/prefix"), "auris-\n").unwrap();
    world.commit("home/auris-packages");
    for name in ["auris-kernel", "auris-example-esp32-hello", "auris-auris"] {
        world.package("x", &manifest(name, METADATA));
        world.refuses("x", &[&format!("the name {name} belongs to Auris itself")]);
    }
    let uses = |dependency: &str| {
        let rest = format!("{METADATA}[dependencies]\n{dependency} = \"1\"\n");
        manifest("auris-pressure", &rest)
    };
    for (dependency, message) in [
        (
            "auris-typo",
            "the dependency auris-typo does not come from auris-private",
        ),
        (
            "auris-kernel",
            "the dependency auris-kernel belongs to Auris itself",
        ),
    ] {
        world.package("x", &uses(dependency));
        world.refuses("x", &[message]);
    }
    world.package("x", &uses("tiny"));
    world.publishes("x");
    assert_eq!(world.index("au/ri/auris-pressure")[0]["vers"], "1.0.0");
}

#[test]
fn files_that_must_not_be_packed_are_refused() {
    let world = World::new("files");
    world.package("x", &manifest("acme-x", METADATA));
    let settings = world.0.join("x/tests/a/.cargo/config.toml");
    write(settings.clone(), "");
    world.commit("x");
    let message = "the package would contain tests/a/.cargo/config.toml";
    world.refuses("x", &[message]);
    fs::remove_file(settings).unwrap();
    world.commit("x");

    // Changes that are not committed: a changed file, a new one, and no repository at all.
    let code = world.0.join("x/src/lib.rs");
    let text = fs::read_to_string(&code).unwrap();
    fs::write(&code, format!("{text}// more\n")).unwrap();
    let uncommitted = "contain changes that were not yet committed into git";
    world.refuses(
        "x",
        &[uncommitted, "src/lib.rs", "Commit all changes first"],
    );
    fs::write(&code, &text).unwrap();
    write(world.0.join("x/src/new.rs"), "");
    world.refuses("x", &[uncommitted, "src/new.rs"]);
    fs::remove_file(world.0.join("x/src/new.rs")).unwrap();
    fs::rename(world.0.join("x/.git"), world.0.join("away")).unwrap();
    world.refuses(
        "x",
        &["the Cargo.toml is not committed in a Git repository"],
    );
    fs::rename(world.0.join("away"), world.0.join("x/.git")).unwrap();

    // The packed copy has to build, not only the folder.
    write(
        world.0.join("x/src/lib.rs"),
        "include!(\"../../secret.rs\");\n",
    );
    write(world.0.join("secret.rs"), "");
    world.commit("x");
    world.refuses("x", &["Cargo cannot pack acme-x. Its message is above"]);
    fs::write(&code, &text).unwrap();
    world.commit("x");
    world.publishes("x");
}

#[test]
fn a_dependency_for_tests_that_cargo_keeps_is_refused() {
    let world = World::new("star");
    world.package("tiny2", &manifest("tiny", ""));
    let star = format!(
        "{METADATA}[dev-dependencies]\ntiny = {{ path = \"../tiny2\", version = \"*\" }}\n"
    );
    world.package("x", &manifest("acme-x", &star));
    world.refuses(
        "x",
        &["the dependency tiny for tests has a path or a Git address, and a version"],
    );
}

#[test]
fn a_package_with_c_code_has_to_say_so() {
    let world = World::new("c-code");
    write(
        world.0.join("x/build.rs"),
        "fn main() { println!(\"cargo:rustc-link-lib=something\"); }\n",
    );
    let text = manifest("acme-x", METADATA);
    world.package("x", &text);
    world.refuses(
        "x",
        &["acme-x contains C code or a finished library, but does not say so"],
    );
    world.package("x", &format!("{text}c_code = true\n"));
    world.publishes("x");
}

#[test]
fn it_pulls_and_never_pushes() {
    let world = World::new("remote");
    let mine = "home/auris-packages";
    world.git("", &["clone", "-q", "--bare", mine, "remote.git"]);
    world.git("", &["clone", "-q", "remote.git", "other"]);
    let remote = world.0.join("remote.git").display().to_string();
    world.git(mine, &["remote", "add", "origin", &remote]);
    world.git(mine, &["fetch", "-q"]);
    world.git(mine, &["branch", "-q", "-u", "origin/main"]);
    let head = || world.git("remote.git", &["rev-parse", "main"]);

    // Somebody else publishes, in a checkout with another place.
    world.package("a", &manifest("acme-a", METADATA));
    let output = world.publish("a", &["--checkout", "../other"]);
    assert!(output.status.success(), "{output:?}");
    world.git("other", &["push", "-q"]);
    let theirs = head();

    world.package("b", &manifest("acme-b", METADATA));
    let output = world.publish("b", &[]);
    let out = String::from_utf8_lossy(&output.stdout);
    let push = format!("git -C {} push", world.0.join(mine).display());
    assert!(output.status.success(), "{output:?}");
    assert!(out.trim_end().ends_with(&push), "{out}");
    assert_eq!(head(), theirs, "it was pushed");
    assert_eq!(world.git(mine, &["rev-parse", "HEAD~"]), theirs);
    assert!(world.0.join(mine).join("acme-a-1.0.0.crate").exists());

    // Not pushed yet, and somebody else was faster.
    world.package("a", &manifest("acme-a2", METADATA));
    assert!(
        world
            .publish("a", &["--checkout", "../other"])
            .status
            .success()
    );
    world.git("other", &["push", "-q"]);
    world.package("b", &manifest("acme-b2", METADATA));
    world.refuses("b", &["cannot pull with --ff-only. Git says:"]);

    // Thrown away and made again, as the plan says. Then somebody rewrites the history.
    world.git(mine, &["reset", "-q", "--hard", "origin/main"]);
    let shown = world.publishes("b");
    assert_eq!(
        (&shown["pulled"], &shown["pushed"]),
        (&json!(true), &json!(false))
    );
    assert_eq!(shown["next"], push);
    world.git(mine, &["push", "-q"]);
    world.git("other", &["commit", "-q", "--amend", "-m", "Rewritten"]);
    world.git("other", &["push", "-q", "--force"]);
    world.package("b", &manifest("acme-b3", METADATA));
    world.refuses("b", &["cannot pull with --ff-only"]);
}

#[test]
fn a_failure_at_the_end_takes_everything_back() {
    let world = World::new("undo");
    world.package("x", &manifest("acme-x", METADATA));
    let hook = world.0.join("home/auris-packages/.git/hooks/pre-commit");
    let refuse = |on| {
        write(
            hook.clone(),
            "#!/bin/sh\necho no commits today >&2\nexit 1\n",
        );
        let mode = if on { 0o755 } else { 0o644 };
        fs::set_permissions(&hook, fs::Permissions::from_mode(mode)).unwrap();
    };
    let messages = ["no commits today", "The checkout is as it was before"];
    // The first version makes new folders, and the second one changes a file.
    refuse(true);
    world.refuses("x", &messages);
    refuse(false);
    world.publishes("x");
    let next = manifest("acme-x", METADATA).replace("1.0.0", "1.0.1");
    world.package("x", &next);
    refuse(true);
    world.refuses("x", &messages);

    // The package is written, but the index cannot be.
    refuse(false);
    let line = world.0.join("home/auris-packages/index/ac/me/acme-x");
    fs::set_permissions(&line, fs::Permissions::from_mode(0o444)).unwrap();
    world.refuses(
        "x",
        &["cannot write to", "The checkout is as it was before"],
    );
    fs::set_permissions(&line, fs::Permissions::from_mode(0o644)).unwrap();
    world.publishes("x");
}

#[test]
fn a_checkout_that_is_not_right_is_refused() {
    let world = World::new("checkout");
    world.package("x", &manifest("acme-x", METADATA));
    let checkout = world.0.join("home/auris-packages");
    let prefix = |text: &str| {
        fs::write(checkout.join("prefix"), text).unwrap();
        world.commit("home/auris-packages");
    };
    for (text, message) in [
        ("", "has to hold one word"),
        ("two words", "has to hold one word"),
        ("Acme", "has to hold one word"),
        ("other-", "has to start with other-"),
    ] {
        prefix(text);
        world.refuses("x", &[message]);
    }
    fs::remove_file(checkout.join("prefix")).unwrap();
    world.commit("home/auris-packages");
    world.refuses("x", &["cannot read", "such as acme"]);
    prefix("acme-");

    // A half-done change of somebody must not get into the commit.
    write(checkout.join("index/ac/me/acme-x"), "{}\n");
    world.refuses("x", &["has changes that are not committed", "index/"]);
    fs::remove_dir_all(checkout.join("index/ac")).unwrap();

    let fails = |args: &[&str], message: &str| {
        let output = world.publish("x", args);
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        assert_eq!(output.status.code(), Some(1), "{said}");
        assert!(said.contains(message), "{message:?} is not in {said}");
    };
    fails(
        &["--checkout", "../nowhere"],
        "there is no checkout of auris-private in",
    );
    let inside = world.0.join("home/auris-packages/inside/index/config.json");
    write(inside, "{}");
    fails(
        &["--checkout", "../home/auris-packages/inside"],
        "is not the top folder of a Git repository",
    );
    fs::remove_dir_all(checkout.join("inside")).unwrap();

    let settings = world.0.join("cargo/config.toml");
    let text = fs::read_to_string(&settings).unwrap();
    fs::write(&settings, "[net]\noffline = true\n").unwrap();
    world.refuses("x", &["Cargo does not know the address of auris-private"]);
    fs::write(&settings, text).unwrap();
    world.publishes("x");
}

#[test]
fn wrong_usage() {
    let world = World::new("usage");
    for (args, message) in [
        (
            &["--allow-dirty"][..],
            "`publish` does not take --allow-dirty",
        ),
        (&["--checkout"], "--checkout needs a value"),
        (&[], "there is no Cargo.toml in"),
    ] {
        let output = world.publish("home", args);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stderr).contains(message));
    }
    // A workspace alone is no package.
    write(world.0.join("all/Cargo.toml"), "[workspace]\n");
    world.refuses(
        "all",
        &["has no [package]. Go to the folder of one package"],
    );
}
