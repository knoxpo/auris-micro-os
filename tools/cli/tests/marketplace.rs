//! `auris marketplace`, and `add` and `publish` with more than one marketplace, with the real Cargo and
//! real Git in a world of its own. GitHub is a folder there, which Git takes in its place.
#![cfg(unix)]

mod common;

use std::{fs, process::Output};

use common::{
    ENTER, Terminal, UP,
    registry::{ADDRESS, METADATA, OFFICIAL, World, manifest, private, run, write},
};
use serde_json::{Value, json};

const OTHER: &str = "sparse+https://other.example.com/index/";
const INSIDE: &str = "sparse+https://raw.githubusercontent.com/other/p/main/index/";
const CLONE: &str = "auris/marketplaces/other/p";

/// A world whose GitHub is the folder `github`.
fn world(test: &str) -> World {
    let world = World::with_project(test);
    let file = world.0.join("home/.gitconfig");
    let text = fs::read_to_string(&file).unwrap();
    let github = world.0.join("github").display().to_string();
    write(
        file,
        &format!("{text}[url \"file://{github}/\"]\ninsteadOf = https://github.com/\n"),
    );
    world
}

/// Puts a repository on the GitHub of the world, or changes it.
fn repository(world: &World, id: &str, values: &str) {
    let folder = format!("github/{id}");
    let at = world.0.join(&folder);
    write(at.join("marketplace.toml"), values);
    write(
        at.join("index/config.json"),
        "{\"dl\":\"https://other.example.com/{crate}-{version}.crate\"}\n",
    );
    write(at.join(".gitattributes"), "* -text\n");
    world.commit(&folder);
}

fn values(prefix: &str, address: &str) -> String {
    format!("prefix = \"{prefix}\"\naddress = \"{address}\"\n")
}

fn auris(world: &World, args: &[&str]) -> Output {
    world.auris("device", args).output().unwrap()
}

#[track_caller]
fn passes(world: &World, args: &[&str]) -> (String, String) {
    let output = auris(world, args);
    assert!(output.status.success(), "{args:?}: {output:?}");
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    (text(output.stdout), text(output.stderr))
}

#[track_caller]
fn fails(world: &World, args: &[&str], code: i32, message: &str) -> String {
    let output = auris(world, args);
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.code(), Some(code), "{args:?}: {said}");
    assert!(said.contains(message), "{message:?} is not in {said}");
    said
}

/// The list, the settings of Cargo, and whether a clone is there.
fn state(world: &World) -> (String, String, bool) {
    let read = |file: &str| fs::read_to_string(world.0.join(file)).unwrap();
    (
        read("auris/marketplaces.toml"),
        read("cargo/config.toml"),
        world.0.join("auris/marketplaces/other").exists(),
    )
}

#[test]
fn a_marketplace_is_added_listed_and_removed() {
    let world = world("market-add");
    repository(&world, "other/p", &values("other-", INSIDE));
    let before = state(&world);

    // Nothing without a yes.
    let said = fails(
        &world,
        &["marketplace", "add", "Other/P"],
        2,
        "nothing was added",
    );
    for line in [
        &format!("other/p has the names other-... at {INSIDE}"),
        "Its packages can run code on this computer when they are built.",
        "Nobody at Auris checks them. Its owner can change what it offers at any time.",
    ] {
        assert!(said.contains(line), "{said}");
    }
    assert_eq!(state(&world), before);
    world.leaves_nothing();

    // At the keyboard, no is first.
    let command = world.auris("device", &["marketplace", "add", "other/p"]);
    let mut ask = Terminal::start(command, 40, 100);
    ask.wait_for("Add it?");
    ask.press(ENTER);
    assert_eq!(ask.end(), Some(1), "{}", ask.screen.text());
    assert_eq!(state(&world), before);
    let command = world.auris("device", &["marketplace", "add", "other/p"]);
    let mut ask = Terminal::start(command, 40, 100);
    ask.wait_for("Add it?");
    ask.press(UP);
    ask.press(ENTER);
    assert_eq!(ask.end(), Some(0), "{}", ask.screen.text());
    assert!(world.0.join(CLONE).join("marketplace.toml").exists());
    // A public one leaves the settings of Cargo alone.
    assert_eq!(state(&world).1, before.1);
    fails(
        &world,
        &["marketplace", "add", "other/p"],
        1,
        "is added already",
    );

    let (out, _) = passes(&world, &["marketplace", "list", "--json"]);
    let shown: Value = serde_json::from_str(&out).unwrap();
    let names: Vec<_> = shown["marketplaces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| &m["name"])
        .collect();
    assert_eq!(
        names,
        [
            &json!("knoxpo/auris-packages"),
            &json!("acme/auris-packages"),
            &json!("other/p")
        ]
    );
    let (out, _) = passes(&world, &["marketplace", "list"]);
    assert!(out.contains("built in") && out.contains(INSIDE), "{out}");

    passes(&world, &["marketplace", "remove", "OTHER/p"]);
    assert_eq!(state(&world), before);
    fails(
        &world,
        &["marketplace", "remove", "other/p"],
        1,
        "is not added",
    );
    fails(
        &world,
        &["marketplace", "remove", "knoxpo/auris-packages"],
        1,
        "cannot be removed",
    );
}

#[test]
fn a_marketplace_that_must_not_be_added_leaves_nothing() {
    let world = world("market-refusals");
    let before = state(&world);
    for (values, message) in [
        (String::new(), "has no line prefix"),
        (values("auris-", OTHER), "belongs to knoxpo/auris-packages"),
        (values("crates-io-", OTHER), "would look like crates.io"),
        (
            values("embedded-", OTHER),
            "which Auris itself brings from crates.io",
        ),
        (values("acme-x-", OTHER), "would own the same names"),
        (values("other", OTHER), "has to be small letters"),
        (values("other-", ADDRESS), "has the same address"),
        (
            values("other-", "https://other.example.com/index/"),
            "has to be such as sparse+https",
        ),
        (
            values("other-", "sparse+https://index.crates.io/"),
            "that of crates.io",
        ),
        (
            values("other-", "sparse+https://pkg.auris.knoxpo.com/index/"),
            "that of knoxpo/auris-packages",
        ),
        (
            format!("{}private = \"yes\"\n", values("other-", OTHER)),
            "true or false",
        ),
        (
            values(
                "other-",
                "sparse+https://raw.githubusercontent.com/acme/p/main/index/",
            ),
            "not in a repository of the owner of other/p",
        ),
    ] {
        repository(&world, "other/p", &values);
        fails(
            &world,
            &["marketplace", "add", "other/p", "--yes"],
            1,
            message,
        );
        assert_eq!(state(&world), before, "{values}");
        world.leaves_nothing();
    }
    fails(
        &world,
        &["marketplace", "add", "other/none", "--yes"],
        1,
        "cannot clone",
    );
    for word in ["other", "../p", "other/..", "other/-p", "a/b/c"] {
        fails(
            &world,
            &["marketplace", "add", word],
            2,
            "is no marketplace",
        );
    }
    fails(
        &world,
        &["marketplace", "add"],
        2,
        "the marketplace is missing",
    );

    // An address outside the repository needs its own yes.
    repository(&world, "other/p", &values("other-", OTHER));
    let message = "its address is outside the repository, at other.example.com";
    fails(
        &world,
        &["marketplace", "add", "other/p", "--yes"],
        2,
        message,
    );
    assert_eq!(state(&world), before);
    passes(
        &world,
        &[
            "marketplace",
            "add",
            "other/p",
            "--yes",
            "--allow-other-address",
        ],
    );
}

#[test]
fn a_private_marketplace_is_read_from_its_clone() {
    let world = world("market-private");
    repository(
        &world,
        "other/p",
        &format!("{}private = true\n", values("other-", INSIDE)),
    );
    let settings = world.0.join("cargo/config.toml");
    let before = state(&world);
    let add = ["marketplace", "add", "other/p", "--yes"];

    // A mirror of this address is not overwritten.
    let mirror = format!(
        "{}[source.mirror]\nregistry = \"{INSIDE}\"\nreplace-with = \"checkout\"\n",
        before.1
    );
    fs::write(&settings, &mirror).unwrap();
    fails(
        &world,
        &add,
        1,
        "has a [source] table for this address already",
    );
    assert_eq!(fs::read_to_string(&settings).unwrap(), mirror);

    // Settings that Cargo cannot work with are taken out again.
    let twice = format!(
        "{}[source.twice]\nlocal-registry = \"{}\"\n",
        before.1,
        world.0.join(CLONE).display()
    );
    fs::write(&settings, &twice).unwrap();
    fails(&world, &add, 1, "Cargo does not work with these lines");
    assert_eq!(fs::read_to_string(&settings).unwrap(), twice);
    fs::write(&settings, &before.1).unwrap();
    assert_eq!(state(&world), before);

    let (_, said) = passes(&world, &add);
    let after = fs::read_to_string(&settings).unwrap();
    assert!(after.starts_with(&before.1), "{after}");
    let added = &after[before.1.len()..];
    assert!(
        added.contains("[source.auris-mp-") && said.contains(added.trim()),
        "{said}{added}"
    );

    // Published into the clone, and built from there without a network.
    let text = manifest("other-x", METADATA).replace("[\"acme\"]", "[\"other\"]");
    world.package("x", &text);
    let output = world.publish("x", &[]);
    assert!(output.status.success(), "{output:?}");
    // Its commit is not pushed, so removing would lose it.
    fails(
        &world,
        &["marketplace", "remove", "other/p"],
        1,
        "are not pushed",
    );
    passes(&world, &["add", "other-x"]);
    let [manifest, lock] = world.files();
    assert!(
        manifest.contains(&format!("registry-index = \"{INSIDE}\"")),
        "{manifest}"
    );
    assert!(lock.contains(&format!("source = \"{INSIDE}\"")), "{lock}");
    run(world.cargo("device").args(["build", "-q"]));

    // What was in the settings before stays, also if somebody has written between the tables.
    let changed = fs::read_to_string(&settings)
        .unwrap()
        .replace("\n\n[source.auris-mp-", "\n\n\n[source.auris-mp-");
    fs::write(&settings, changed).unwrap();
    // Also comments of somebody, under and between the tables, with the line ends of Windows.
    let changed = fs::read_to_string(&settings).unwrap().replacen(
        "\nreplace-with = \"auris-mp-",
        "\n# why\nreplace-with = \"auris-mp-",
        1,
    );
    let changed = format!("{changed}# after\n[http]\n# last\n").replace('\n', "\r\n");
    fs::write(&settings, changed).unwrap();
    passes(&world, &["marketplace", "remove", "other/p", "--discard"]);
    let left = fs::read_to_string(&settings).unwrap();
    for kept in ["# why\r\n", "# after\r\n[http]\r\n# last\r\n"] {
        assert!(left.contains(kept), "{left}");
    }
    assert!(!left.contains("auris-mp-"), "{left}");
    assert!(!world.0.join(CLONE).exists());
    // The project stays.
    assert_eq!(world.files()[1], lock);
}

#[test]
fn a_package_can_need_one_of_another_marketplace() {
    let world = world("market-two");
    repository(&world, "other/p", &values("other-", INSIDE));
    passes(&world, &["marketplace", "add", "other/p", "--yes"]);
    // Cargo reads this one from its clone, as if it were the address.
    let settings = world.0.join("cargo/config.toml");
    let text = fs::read_to_string(&settings).unwrap();
    fs::write(
        &settings,
        format!(
            "{text}[source.second]\nregistry = \"{INSIDE}\"\nreplace-with = \"second-clone\"\n[source.second-clone]\nlocal-registry = \"{}\"\n",
            world.0.join(CLONE).display()
        ),
    )
    .unwrap();

    world.package("x", &manifest("acme-x", METADATA));
    world.publishes("x");
    let other = |name: &str, rest: &str| manifest(name, rest).replace("[\"acme\"]", "[\"other\"]");
    let uses = format!("{METADATA}[dependencies]\n{}", private("acme-x"));
    world.package("y", &other("other-y", &uses));
    let output = world.publish("y", &[]);
    assert!(output.status.success(), "{output:?}");
    let index = fs::read_to_string(world.0.join(CLONE).join("index/ot/he/other-y")).unwrap();
    assert!(
        index.contains(&format!("\"registry\":\"{ADDRESS}\"")),
        "{index}"
    );

    // A name of one marketplace does not go into another one.
    world.package("z", &other("acme-z", METADATA));
    let output = world.publish("z", &[]);
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(said.contains("has to start with other-"), "{said}");

    // The second address is new for the project, so it needs a yes.
    let before = world.files();
    let said = fails(
        &world,
        &["add", "other-y"],
        2,
        "from an address that it does not have yet",
    );
    assert!(said.contains(ADDRESS), "{said}");
    assert!(said.contains("New address for the project"), "{said}");
    assert_eq!(world.files(), before);
    passes(&world, &["add", "other-y", "--allow-addresses"]);
    let [manifest_after, lock] = world.files();
    assert!(
        manifest_after.contains(INSIDE) && !manifest_after.contains(ADDRESS),
        "{manifest_after}"
    );
    assert!(lock.contains(ADDRESS) && lock.contains(INSIDE), "{lock}");
    run(world.cargo("device").args(["build", "-q"]));
    // Then the project has it, and nothing is asked.
    passes(&world, &["add", "acme-x"]);
}

#[test]
fn without_a_network_the_clone_is_used() {
    let world = world("market-offline");
    repository(&world, "other/p", &values("other-", INSIDE));
    passes(&world, &["marketplace", "add", "other/p", "--yes"]);
    // Nothing listens on this port of this computer.
    world.git(
        CLONE,
        &["remote", "set-url", "origin", "https://127.0.0.1:1/p"],
    );
    let said = fails(&world, &["add", "other-none"], 1, "could not be reached");
    assert!(said.contains("Cargo cannot add other-none"), "{said}");
    // Any other reason stops.
    world.git(
        CLONE,
        &[
            "remote",
            "set-url",
            "origin",
            "https://github.com/other/gone",
        ],
    );
    fails(
        &world,
        &["add", "other-none"],
        1,
        "cannot pull with --ff-only",
    );
}

#[test]
fn an_add_that_was_stopped_is_cleaned_up_by_remove() {
    let world = world("market-stopped");
    repository(
        &world,
        "other/p",
        &format!("{}private = true\n", values("other-", INSIDE)),
    );
    let before = fs::read_to_string(world.0.join("cargo/config.toml")).unwrap();
    // This one stops `auris` where it asks Cargo about the new lines.
    let rustup = world.0.join("bin/rustup");
    let works = fs::read_to_string(&rustup).unwrap();
    write(
        rustup.clone(),
        &works.replace("cargo) shift 3;", "cargo) kill -KILL $PPID; exit 1;"),
    );
    let output = auris(&world, &["marketplace", "add", "other/p", "--yes"]);
    assert_eq!(output.status.code(), None, "{output:?}");
    let left = fs::read_to_string(world.0.join("cargo/config.toml")).unwrap();
    assert!(left.contains("[source.auris-mp-"), "{left}");
    write(rustup, &works);
    fails(
        &world,
        &["marketplace", "add", "other/p", "--yes"],
        1,
        "is added already",
    );
    passes(&world, &["marketplace", "remove", "other/p"]);
    assert_eq!(
        fs::read_to_string(world.0.join("cargo/config.toml")).unwrap(),
        before
    );
    assert!(!world.0.join(CLONE).exists());
    passes(&world, &["marketplace", "add", "other/p", "--yes"]);
}

#[test]
fn a_marketplace_that_says_something_else_stops_and_can_be_added_again() {
    let world = world("market-changed");
    let id = "knoxpo/auris-packages";
    let clone = world.0.join("auris/marketplaces").join(id);
    let right = values("auris-", OFFICIAL);
    repository(&world, "other/p", &values("other-", INSIDE));
    repository(&world, id, &right);
    passes(&world, &["marketplace", "add", "other/p", "--yes"]);
    passes(&world, &["marketplace", "add", id, "--yes"]);

    repository(&world, "other/p", &values("else-", INSIDE));
    let project = world.files();
    fails(
        &world,
        &["add", "other-none"],
        1,
        "has another prefix, address or `private`",
    );
    assert_eq!(world.files(), project);

    // The official one too: its clone is gone, or says something else.
    fs::remove_dir_all(&clone).unwrap();
    fails(
        &world,
        &["add", "auris-none"],
        1,
        "Remove the marketplace and add it again",
    );
    passes(&world, &["marketplace", "remove", id]);
    passes(&world, &["marketplace", "add", id, "--yes"]);
    repository(&world, id, &format!("{right}private = true\n"));
    fails(
        &world,
        &["add", "auris-none"],
        1,
        "has another prefix, address or `private`",
    );
    passes(&world, &["marketplace", "remove", id]);
    assert!(!clone.exists());
    fails(
        &world,
        &["marketplace", "remove", id],
        1,
        "cannot be removed",
    );
    let (out, _) = passes(&world, &["marketplace", "list"]);
    assert!(out.contains(id) && out.contains("built in"), "{out}");
}
