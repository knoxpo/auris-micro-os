//! `auris publish` with the real Cargo and real Git, in a world of its own.
#![cfg(unix)]

mod common;

use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    thread::sleep,
    time::{Duration, Instant},
};

use common::{
    CTRL_C, Terminal,
    registry::{ADDRESS, METADATA, World, hex, manifest, run, write},
};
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
    let checkout = world.0.join("auris/marketplaces/acme/auris-packages");
    let packed = fs::read(checkout.join("acme-bus-1.0.0.crate")).unwrap();
    for text in [
        "Added acme-bus 1.0.0 to acme",
        "            src/lib.rs",
        &hex(&packed),
        "The checkout has no remote to push to.",
    ] {
        assert!(out.contains(text), "{text:?} is not in {out}");
    }
    assert!(!out.contains(" push\n") && err.contains("nothing was pulled"));
    assert!(world.git("bus", &["status", "--porcelain"]).is_empty());

    let user = format!(
        "{METADATA}[dependencies]\nacme-bus = {{ path = \"../bus\", version = \"1\", registry = \"acme\", features = [\"fast\"] }}\n"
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
        world.git("auris/marketplaces/acme/auris-packages", &shown),
        "Add acme-pressure 1.0.0\n\nacme-pressure-1.0.0.crate\nindex/ac/me/acme-pressure"
    );
    let status = ["status", "--porcelain"];
    assert_eq!(
        world.git("auris/marketplaces/acme/auris-packages", &status),
        ""
    );

    // Cargo itself takes it from here.
    write(
        world.0.join("device/Cargo.toml"),
        "[package]\nname = \"device\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    write(
        world.0.join("device/src/main.rs"),
        "fn main() { println!(\"{}\", acme_pressure::value()) }\n",
    );
    let add = ["add", "acme-pressure", "--registry", "acme"];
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
    let already = "acme-bus 1.0.0 is in acme/auris-packages already";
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
    let publish = "publish = [\"acme\"]\n";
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
        (right.replace(publish, ""), "Write publish = [\"acme\"]"),
        (
            right.replace(publish, "publish = false\n"),
            "Write publish = [\"acme\"]",
        ),
        (
            right.replace(publish, "publish = [\"acme\", \"crates-io\"]\n"),
            "Write publish = [\"acme\"]",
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
            "the dependency acme-typo does not come from acme/auris-packages",
        ),
        (
            with(
                "dependencies",
                "short = { package = \"acme_typo\", version = \"1\" }",
            ),
            "the dependency acme_typo does not come from acme/auris-packages",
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
    let several = right.replace(METADATA, "").replace("acme-x", "x");
    world.package("x", &several);
    world.refuses(
        "x",
        &[
            "there is no [package.metadata.auris]",
            "has to start with acme-",
        ],
    );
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
fn a_marketplace_owns_only_the_names_with_its_prefix() {
    let world = World::new("names");
    write(
        world
            .0
            .join("auris/marketplaces/acme/auris-packages/index/ti/ny/tiny"),
        "{\"name\":\"tiny\",\"vers\":\"0.1.0\",\"deps\":[],\"cksum\":\"\",\"features\":{},\"yanked\":false}\n",
    );
    world.commit("auris/marketplaces/acme/auris-packages");
    let uses = format!("{METADATA}[dependencies]\ntiny = \"1\"\n");
    world.package("x", &manifest("acme-x", &uses));
    world.publishes("x");
}

#[test]
fn nothing_says_where_a_package_goes() {
    let world = World::new("target");
    let text = manifest("pressure", METADATA).replace("publish = [\"acme\"]\n", "");
    world.package("x", &text);
    world.refuses("x", &["nothing says which marketplace the package goes to"]);
    world.package(
        "x",
        &manifest("auris-x", METADATA).replace("[\"acme\"]", "[\"auris\"]"),
    );
    world.refuses(
        "x",
        &["Run `auris marketplace add knoxpo/auris-packages` first"],
    );
}

#[test]
fn the_official_marketplace_takes_no_name_of_auris_itself() {
    let world = World::new("auris");
    world.official();
    let manifest =
        |name: &str, rest: &str| manifest(name, rest).replace("[\"acme\"]", "[\"auris\"]");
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
            "the dependency auris-typo does not come from knoxpo/auris-packages",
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
    let index = "auris/marketplaces/knoxpo/auris-packages/index/au/ri/auris-pressure";
    assert!(
        fs::read_to_string(world.0.join(index))
            .unwrap()
            .contains("\"vers\":\"1.0.0\"")
    );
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

/// `auris publish` as somebody else, whose Auris home is `other-home`.
fn other(world: &World, folder: &str) -> std::process::Output {
    let mut command = world.auris(folder, &["publish"]);
    command.env("AURIS_HOME", world.0.join("other-home"));
    command.output().unwrap()
}

#[test]
fn it_pulls_and_never_pushes() {
    let world = World::new("remote");
    let mine = "auris/marketplaces/acme/auris-packages";
    world.git("", &["clone", "-q", "--bare", mine, "remote.git"]);
    let theirs_at = "other-home/marketplaces/acme/auris-packages";
    fs::create_dir_all(world.0.join("other-home/marketplaces/acme")).unwrap();
    fs::copy(
        world.0.join("auris/marketplaces.toml"),
        world.0.join("other-home/marketplaces.toml"),
    )
    .unwrap();
    world.git("", &["clone", "-q", "remote.git", theirs_at]);
    let remote = world.0.join("remote.git").display().to_string();
    world.git(mine, &["remote", "add", "origin", &remote]);
    world.git(mine, &["fetch", "-q"]);
    world.git(mine, &["branch", "-q", "-u", "origin/main"]);
    let head = || world.git("remote.git", &["rev-parse", "main"]);

    // Somebody else publishes, on a computer with a clone of their own.
    world.package("a", &manifest("acme-a", METADATA));
    let output = other(&world, "a");
    assert!(output.status.success(), "{output:?}");
    world.git(theirs_at, &["push", "-q"]);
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
    assert!(other(&world, "a").status.success());
    world.git(theirs_at, &["push", "-q"]);
    world.package("b", &manifest("acme-b2", METADATA));
    let reset = format!(
        "git -C {} reset --hard '@{{upstream}}'",
        world.0.join(mine).display()
    );
    let faster = "somebody else has published in the meantime";
    let output = world.publish("b", &[]);
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{said}");
    for text in [faster, "Add acme-b 1.0.0\n", &reset] {
        assert!(said.contains(text), "{text:?} is not in {said}");
    }
    assert!(
        !said.contains("rebase") && !said.contains("merge"),
        "{said}"
    );
    assert!(!said.contains("acme-a2"), "{said}");

    // Thrown away and made again, as the message says. Then somebody rewrites the history.
    world.git(mine, &["reset", "-q", "--hard", "origin/main"]);
    let shown = world.publishes("b");
    assert_eq!(
        (&shown["pulled"], &shown["pushed"]),
        (&json!(true), &json!(false))
    );
    assert_eq!(shown["next"], push);
    world.git(mine, &["push", "-q"]);
    world.git(theirs_at, &["commit", "-q", "--amend", "-m", "Rewritten"]);
    world.git(theirs_at, &["push", "-q", "--force"]);
    world.package("b", &manifest("acme-b3", METADATA));
    let rewritten = "somebody has rewritten the history of the remote";
    world.refuses("b", &[rewritten]);
    // The next time too, when Git has already seen it, and with a commit that was not pushed.
    world.refuses("b", &[rewritten]);
    world.git(mine, &["commit", "-q", "--allow-empty", "-m", "Mine"]);
    world.refuses("b", &[rewritten]);
    // For any other reason, what Git says.
    fs::rename(world.0.join("remote.git"), world.0.join("away.git")).unwrap();
    world.git(mine, &["reset", "-q", "--hard", "origin/main"]);
    world.refuses("b", &["cannot pull with --ff-only. Git says:"]);
}

#[test]
fn files_from_outside_the_package_are_refused() {
    let world = World::new("outside");
    let secret = world.0.join("home/secret/credentials.toml");
    write(secret.clone(), "token = \"SECRET\"\n");
    let text = manifest("acme-x", METADATA);
    world.package("x", &text);
    let at = |name: &str| world.0.join("x").join(name);

    symlink("../../home/secret/credentials.toml", at("src/notes.txt")).unwrap();
    world.commit("x");
    let link = "which is a link or in a linked folder";
    world.refuses("x", &[&format!("src/notes.txt, {link}")]);
    fs::remove_file(at("src/notes.txt")).unwrap();

    symlink("../home/secret", at("data")).unwrap();
    world.commit("x");
    world.refuses("x", &[&format!("data/credentials.toml, {link}")]);
    // Through a link, these two are inside at first sight.
    fs::write(at(".gitignore"), "target\ndata\n").unwrap();
    for key in ["license-file", "readme"] {
        let through = format!("license = \"MIT\"\n{key} = \"data/credentials.toml\"");
        world.package("x", &text.replace("license = \"MIT\"", &through));
        fs::write(at(".gitignore"), "target\ndata\n").unwrap();
        world.commit("x");
        world.refuses("x", &[&format!("data/credentials.toml, {link}")]);
    }
    fs::remove_file(at("data")).unwrap();

    for key in ["license-file", "readme"] {
        let out = format!("license = \"MIT\"\n{key} = \"../home/secret/credentials.toml\"");
        world.package("x", &text.replace("license = \"MIT\"", &out));
        world.refuses("x", &["credentials.toml, which is not in its folder"]);
    }

    // On a screen, only the end of this name would be there.
    let odd = at("src/credentials.toml\r            pins.rs");
    write(odd.clone(), "");
    world.package("x", &text);
    world.refuses(
        "x",
        &["src/credentials.toml\\u{d}            pins.rs, a name with"],
    );
    fs::remove_file(odd).unwrap();
    world.commit("x");
    world.publishes("x");
}

#[test]
fn what_the_workspace_says_has_to_be_committed_too() {
    let world = World::new("workspace");
    let root = |description: &str| {
        write(
            world.0.join("all/Cargo.toml"),
            &format!(
                "[workspace]\nmembers = [\"a\"]\nresolver = \"3\"\n[workspace.package]\ndescription = \"{description}\"\n"
            ),
        );
    };
    root("old");
    let member = manifest("acme-a", METADATA);
    let member = member.replace("description = \"A test\"", "description.workspace = true");
    write(world.0.join("all/a/Cargo.toml"), &member);
    write(world.0.join("all/a/src/lib.rs"), "");
    write(world.0.join("all/.gitignore"), "target\n");
    run(world.cargo("all").args(["generate-lockfile", "-q"]));
    world.commit("all");
    root("NEW");
    world.refuses(
        "all/a",
        &["all/Cargo.toml has changes that are not committed"],
    );
    root("old");

    // The one Cargo.lock is that of the workspace.
    let lock = world.0.join("all/Cargo.lock");
    let text = fs::read_to_string(&lock).unwrap();
    fs::write(&lock, format!("{text}\n")).unwrap();
    world.refuses(
        "all/a",
        &["all/Cargo.lock has changes that are not committed"],
    );
    fs::write(&lock, text).unwrap();

    // The settings of the workspace are in no repository, or in another one.
    fs::rename(world.0.join("all/.git"), world.0.join("away")).unwrap();
    world.commit("all/a");
    world.refuses(
        "all/a",
        &["all/Cargo.toml is not in the Git repository of the package"],
    );
    fs::remove_dir_all(world.0.join("all/a/.git")).unwrap();
    fs::rename(world.0.join("away"), world.0.join("all/.git")).unwrap();
    world.publishes("all/a");
    assert_eq!(world.git("all", &["status", "--porcelain"]), "");
}

#[test]
fn cargo_lock_has_to_fit_and_to_be_committed() {
    let world = World::new("lock");
    let text = manifest("acme-x", METADATA);
    world.package("x", &text);
    // A new version, committed without the change in Cargo.lock.
    write(
        world.0.join("x/Cargo.toml"),
        &text.replace("1.0.0", "1.1.0"),
    );
    world.commit("x");
    world.refuses(
        "x",
        &[
            "Cargo.lock does not fit Cargo.toml",
            "`cargo update --workspace`",
        ],
    );
    assert_eq!(world.git("x", &["status", "--porcelain"]), "");
    run(world.cargo("x").args(["update", "-q", "--workspace"]));
    world.refuses("x", &["Cargo.lock", "Commit all changes first"]);
    world.commit("x");

    let missing = "Cargo.lock is not in the Git repository of the package";
    fs::write(world.0.join("x/.gitignore"), "target\nCargo.lock\n").unwrap();
    world.git("x", &["rm", "-q", "--cached", "Cargo.lock"]);
    world.commit("x");
    world.refuses("x", &[missing]);
    fs::remove_file(world.0.join("x/Cargo.lock")).unwrap();
    world.refuses("x", &[missing]);
    assert!(!world.0.join("x/Cargo.lock").exists());
    world.package("x", &text.replace("1.0.0", "1.1.0"));
    world.publishes("x");
}

#[test]
fn only_changes_that_are_not_committed_get_that_advice() {
    let world = World::new("advice");
    write(world.0.join("x/src/lib.rs"), "fn broken(\n");
    world.package("x", &manifest("acme-x", METADATA));
    let output = world.publish("x", &[]);
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1));
    assert!(said.contains("Cargo cannot pack acme-x"), "{said}");
    assert!(!said.contains("Commit all changes"), "{said}");

    // Another package of the owner that was not published yet.
    world.package("bus", &manifest("acme-bus", METADATA));
    let uses = format!(
        "{METADATA}[dependencies]\nacme-bus = {{ path = \"../bus\", version = \"1\", registry = \"acme\" }}\n"
    );
    world.package("y", &manifest("acme-y", &uses));
    world.refuses(
        "y",
        &["acme-bus is not in acme/auris-packages yet. Publish it first"],
    );
    world.publishes("bus");
    world.publishes("y");
}

#[test]
fn ctrl_c_takes_everything_back() {
    let world = World::new("ctrl-c");
    let begun = world.0.join("begun");
    let slow = format!("echo begun > '{}'; sleep 60", begun.display());
    let hook = world
        .0
        .join("auris/marketplaces/acme/auris-packages/.git/hooks/pre-commit");
    write(hook.clone(), &format!("#!/bin/sh\n{slow}\n"));
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    world.package("x", &manifest("acme-x", METADATA));
    let before = world.state();
    let start = |folder: &str| {
        let _ = fs::remove_file(&begun);
        let screen = Terminal::start(world.auris(folder, &["publish"]), 40, 200);
        let end = Instant::now() + Duration::from_secs(60);
        while !begun.exists() {
            assert!(Instant::now() < end, "the slow part did not begin");
            sleep(Duration::from_millis(20));
        }
        screen
    };

    // While Git makes the commit, and after it has made it.
    for name in ["pre-commit", "post-commit"] {
        let other = hook.with_file_name(name);
        if other != hook {
            fs::rename(&hook, &other).unwrap();
        }
        let mut screen = start("x");
        screen.press(CTRL_C);
        assert_eq!(screen.end(), Some(130), "{}", screen.screen.text());
        assert_eq!(screen.screen.count("Nothing was changed"), 1);
        assert!(world.state() == before, "{name} left something");
        world.leaves_nothing();
    }
    let hook = hook.with_file_name("post-commit");

    // While Cargo builds the package.
    let script = format!(
        "fn main() {{ std::process::Command::new(\"sh\").args([\"-c\", {slow:?}]).status().unwrap(); }}\n"
    );
    write(world.0.join("y/build.rs"), &script);
    world.package("y", &manifest("acme-y", METADATA));
    let mut screen = start("y");
    screen.press(CTRL_C);
    assert_eq!(screen.end(), Some(130), "{}", screen.screen.text());
    assert!(world.state() == before);
    world.leaves_nothing();

    // What a killed one leaves is named, and the command there puts it aside.
    fs::remove_file(hook).unwrap();
    let checkout = world.0.join("auris/marketplaces/acme/auris-packages");
    write(checkout.join("acme-x-1.0.0.crate"), "half");
    write(checkout.join("index/ac/me/acme-x"), "{}\n");
    world.git("auris/marketplaces/acme/auris-packages", &["add", "index"]);
    let stash = format!("git -C {} stash --include-untracked", checkout.display());
    world.refuses("x", &["acme-x-1.0.0.crate", "do not commit them", &stash]);
    world.git("", &stash.split(' ').skip(1).collect::<Vec<_>>());
    assert!(world.state().0 == before.0);
    world.publishes("x");
}

#[test]
fn a_link_in_the_index_is_not_followed() {
    let world = World::new("index-link");
    let checkout = world.0.join("auris/marketplaces/acme/auris-packages");
    let profile = world.0.join("home/profile");
    write(profile.clone(), "mine\n");
    world.package("x", &manifest("acme-x", METADATA));
    // The file itself, and a folder above it.
    fs::create_dir_all(checkout.join("index/ac/me")).unwrap();
    symlink(&profile, checkout.join("index/ac/me/acme-x")).unwrap();
    world.commit("auris/marketplaces/acme/auris-packages");
    world.refuses("x", &["index/ac/me/acme-x is a link"]);
    fs::remove_dir_all(checkout.join("index/ac")).unwrap();
    fs::create_dir(world.0.join("home/ac")).unwrap();
    symlink(world.0.join("home/ac"), checkout.join("index/ac")).unwrap();
    world.commit("auris/marketplaces/acme/auris-packages");
    world.refuses("x", &["index/ac is a link"]);
    assert_eq!(fs::read_to_string(profile).unwrap(), "mine\n");
    assert_eq!(fs::read_dir(world.0.join("home/ac")).unwrap().count(), 0);
}

#[test]
fn settings_beside_the_temporary_files_have_no_say() {
    let world = World::new("above");
    let tool = world.0.join("tool.sh");
    let ran = world.0.join("ran");
    write(
        tool.clone(),
        &format!("#!/bin/sh\ntouch '{}'\nexec \"$@\"\n", ran.display()),
    );
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
    let settings = format!("[build]\nrustc-wrapper = {tool:?}\n");
    write(world.0.join("tmp/.cargo/config.toml"), &settings);
    write(world.0.join("x/build.rs"), "fn main() {}\n");
    world.package("x", &manifest("acme-x", METADATA));
    world.publishes("x");
    assert!(!ran.exists());
    fs::remove_dir_all(world.0.join("tmp/.cargo")).unwrap();
    world.leaves_nothing();

    // The next run deletes what a killed one has left, but not what another one uses now.
    let work = |name: &str| world.0.join("auris/work").join(name).join("file");
    write(work("auris-publish-1-0"), "");
    write(work("auris-publish-2-0"), "");
    let old = work("auris-publish-1-0").parent().unwrap().to_owned();
    run(std::process::Command::new("touch")
        .args(["-t", "202001010000"])
        .arg(&old));
    world.package("y", &manifest("acme-y", METADATA));
    world.publishes("y");
    assert!(!old.exists() && work("auris-publish-2-0").exists());
}

#[test]
fn a_failure_at_the_end_takes_everything_back() {
    let world = World::new("undo");
    world.package("x", &manifest("acme-x", METADATA));
    let hook = world
        .0
        .join("auris/marketplaces/acme/auris-packages/.git/hooks/pre-commit");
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
    let line = world
        .0
        .join("auris/marketplaces/acme/auris-packages/index/ac/me/acme-x");
    fs::set_permissions(&line, fs::Permissions::from_mode(0o444)).unwrap();
    world.refuses(
        "x",
        &["cannot write to", "The checkout is as it was before"],
    );
    fs::set_permissions(&line, fs::Permissions::from_mode(0o644)).unwrap();
    world.publishes("x");
}

#[test]
fn a_clone_that_is_not_right_is_refused() {
    let world = World::new("checkout");
    world.package("x", &manifest("acme-x", METADATA));
    let checkout = world.0.join("auris/marketplaces/acme/auris-packages");
    // It says something else than when it was added.
    let values = checkout.join("marketplace.toml");
    let text = fs::read_to_string(&values).unwrap();
    for changed in [
        text.replace("acme-", "other-"),
        text.replace("packages.example.com", "evil.example.com"),
        format!("{text}private = true\n"),
    ] {
        fs::write(&values, changed).unwrap();
        world.commit("auris/marketplaces/acme/auris-packages");
        world.refuses("x", &["than when you added it", "auris marketplace remove"]);
    }
    fs::remove_file(&values).unwrap();
    world.commit("auris/marketplaces/acme/auris-packages");
    world.refuses("x", &["there is no file marketplace.toml"]);
    fs::write(&values, text).unwrap();
    world.commit("auris/marketplaces/acme/auris-packages");

    // A half-done change of somebody must not get into the commit.
    write(checkout.join("index/ac/me/acme-x"), "{}\n");
    world.refuses("x", &["has changes that are not committed", "index/"]);
    fs::remove_dir_all(checkout.join("index/ac")).unwrap();

    // Not a repository of its own.
    fs::rename(checkout.join(".git"), world.0.join("gitaway")).unwrap();
    let output = world.publish("x", &[]);
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        said.contains("is not the top folder of a Git repository"),
        "{said}"
    );
    fs::rename(world.0.join("gitaway"), checkout.join(".git")).unwrap();
    // Auris tells Cargo the address, so the settings need not have it.
    let settings = world.0.join("cargo/config.toml");
    let text = fs::read_to_string(&settings).unwrap();
    let line = format!("[registries.acme]\nindex = \"{ADDRESS}\"\n");
    fs::write(&settings, text.replace(&line, "")).unwrap();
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
        (&["--checkout"], "does not take --checkout"),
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
