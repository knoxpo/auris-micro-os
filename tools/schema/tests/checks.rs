//! Schemas that are refused, and versions that do not fit a change.

use auris_schema::{Schema, compare, read, read_auris};

const LAMP: &str = include_str!("../../../crates/protocol/tests/lamp/messages.toml");
const EVERYTHING: &str = include_str!("../../../crates/protocol/tests/everything/messages.toml");
const AURIS: &str = include_str!("../../../crates/protocol/messages.toml");

fn change(text: &str, from: &str, to: &str) -> String {
    assert_eq!(text.matches(from).count(), 1, "{from}");
    text.replace(from, to)
}

/// Why the lamp is refused after this change, with the line.
#[track_caller]
fn refused(from: &str, to: &str, line: usize, reason: &str) {
    let text = change(LAMP, from, to);
    let problem = match read("lamp.toml", &text) {
        Ok(_) => panic!("{to} was taken"),
        Err(problem) => problem,
    };
    assert!(problem.text.contains(reason), "{problem}");
    assert_eq!(problem.line, Some(line), "{problem}");
}

#[test]
fn good_schemas() {
    assert_eq!(read("lamp.toml", LAMP).unwrap().version, [1, 1]);
    assert_eq!(
        read("all.toml", EVERYTHING).unwrap().messages.len(),
        6 * 2 + 4
    );
    assert_eq!(read_auris("auris.toml", AURIS).unwrap().messages.len(), 18);
    // A product cannot write messages of Auris.
    assert!(read("auris.toml", AURIS).is_err());
}

#[test]
fn a_command_needs_a_role() {
    refused(
        "role = \"user\"\n",
        "",
        10,
        "role has to say who may send this",
    );
    refused("role = \"user\"", "role = \"none\"", 13, "user or owner");
    refused("role = \"user\"", "role = 1", 13, "user or owner");
}

#[test]
fn names_and_ids() {
    let twice = "\n[[command]]\nid = 1\nname = \"Other\"\nrole = \"user\"\n";
    refused(
        "name = \"light\"\n",
        &format!("name = \"light\"\n{twice}"),
        41,
        "the same id",
    );
    refused(
        "name = \"Supply\"",
        "name = \"Light\"",
        31,
        "is there twice",
    );
    // Every command has a reply with such a name.
    refused(
        "name = \"Supply\"",
        "name = \"SetLightReply\"",
        31,
        "is there twice",
    );
    refused(
        "name = \"SetLight\"",
        "name = \"set_light\"",
        12,
        "like SetLight",
    );
    refused(
        "name = \"SetLight\"",
        "name = \"Result\"",
        12,
        "uses the name Result",
    );
    refused(
        "name = \"SetLight\"",
        "name = \"Switch\"",
        12,
        "the name switch",
    );
    refused(
        "name = \"voltage\"",
        "name = \"Voltage\"",
        33,
        "like fade_ms",
    );
    refused("name = \"voltage\"", "name = \"type\"", 33, "the name type");
    refused(
        "name = \"voltage\"",
        "name = \"at_ms\"",
        33,
        "Auris adds at_ms",
    );
    refused(
        "name = \"voltage\"",
        "name = \"temperature\"",
        34,
        "there twice",
    );
    refused("{ off = 0,", "{ off = 1,", 8, "same number or name");
    refused("{ off = 0,", "{ off = 256,", 8, "from 0 to 255");
    for id in ["id = 0", "id = 127"] {
        let text = change(
            LAMP,
            "id = 1\nname = \"Supply\"",
            &format!("{id}\nname = \"Supply\""),
        );
        assert!(
            read("a", &text)
                .err()
                .unwrap()
                .text
                .contains("from 1 to 126")
        );
    }
    refused(
        "lease = \"light\"",
        "lease = \"dark\"",
        14,
        "no [[lease]] with the name dark",
    );
}

/// Two names that Dart would write in the same way, or one that it already has.
#[test]
fn names_that_dart_gets_twice() {
    let first = "[[lease]]\nid = 1\nname = \"light\"";
    for (one, two, taken) in [
        ("zone_a_1", "zone_a1", false),
        ("zone_a", "zone_a", false),
        ("zone_a", "zone_b", true),
    ] {
        let leases = format!(
            "{first}\n[[lease]]\nid = 2\nname = \"{one}\"\n[[lease]]\nid = 3\nname = \"{two}\""
        );
        let got = read("a", &change(LAMP, first, &leases));
        assert_eq!(got.is_ok(), taken, "{one} and {two}");
        if let Err(problem) = got {
            assert!(problem.text.contains("same id or name"), "{problem}");
            assert_eq!(problem.line, Some(44), "{problem}");
        }
    }

    for name in ["LampReason", "LampCommands"] {
        let to = format!("name = \"{name}\"");
        let reason = format!("uses the name {name}");
        refused("name = \"Mode\"", &to, 7, &reason);
        refused("name = \"SetLight\"", &to, 12, &reason);
        refused("name = \"Light\"", &to, 23, &reason);
        refused("name = \"Supply\"", &to, 31, &reason);
    }
    let requests = change(AURIS, "name = \"GetDevice\"", "name = \"AurisRequests\"");
    let problem = read_auris("auris.toml", &requests).err().unwrap();
    assert!(
        problem.text.contains("uses the name AurisRequests"),
        "{problem}"
    );
}

/// What the generated tests or the Dart package use without a path.
#[test]
fn names_of_the_tests() {
    for name in ["VERSION", "NUMBER", "Read", "StateError", "Session"] {
        let to = format!("name = \"{name}\"");
        refused("name = \"Light\"", &to, 23, "uses the name");
    }
}

#[test]
fn fields() {
    refused("type = \"i16\"", "type = \"f32\"", 34, "there is no type");
    refused("type = \"i16\"", "type = \"u64\"", 34, "there is no type");
    refused(
        "type = \"i16\"",
        "type = \"[text; 2]\"",
        34,
        "there is no type",
    );
    refused(
        "type = \"i16\"",
        "type = \"[u8; 0]\"",
        34,
        "there is no type",
    );
    refused("type = \"i16\"", "type = \"text\"", 34, "max is missing");
    refused(
        "type = \"i16\"",
        "type = \"text\", max = 256",
        34,
        "from 1 to 255",
    );
    refused(
        "type = \"i16\"",
        "type = \"bool\", max = 1",
        34,
        "has no max",
    );
    refused(
        "type = \"i16\"",
        "type = \"i16\", min = 2, max = 1",
        34,
        "larger than max",
    );
    refused("max = 100", "max = 256", 17, "from 0 to 255");
    refused("max = 100", "most = 100", 17, "unknown setting most");
    refused(", default = 0", "", 18, "needs a default");
    refused("default = 0", "default = 65536", 18, "inside its limits");
    refused("since = 1, ", "", 18, "only a field with a `since`");
    refused("since = 1", "since = 2", 18, "newer than the version 1.1");
    let first = "type = \"u8\", unit = \"%\", max = 100";
    let newer = format!("{first}, since = 1, default = 1");
    let text = change(LAMP, first, &newer);
    let text = change(&text, "since = 1, default = 0", "");
    // The comma before it is still there, so this is a wrong file first.
    assert!(read("a", &text).is_err());
    let text = change(&text, "unit = \"ms\",  }", "unit = \"ms\" }");
    let problem = read("a", &text).err().unwrap();
    assert!(
        problem.text.contains("New fields go to the end"),
        "{problem}"
    );
}

#[test]
fn sizes() {
    let number = "type = \"i16\"";
    refused(
        number,
        "type = \"text\", max = 52",
        31,
        "Supply can have 65 bytes. At most 64",
    );
}

#[test]
fn versions_of_the_format() {
    refused("schema = 1", "schema = 2", 2, "knows only 1");
    refused(
        "version = [1, 1]",
        "version = [1]",
        4,
        "major and the minor",
    );
}

fn lamp(changes: &[(&str, &str)]) -> Schema {
    let mut text = LAMP.to_owned();
    for (from, to) in changes {
        text = change(&text, from, to);
    }
    read("new.toml", &text).map_err(|p| p.to_string()).unwrap()
}

#[track_caller]
fn compared(changes: &[(&str, &str)], reasons: &[&str]) {
    let problems = compare(&lamp(&[]), &lamp(changes));
    let problems: Vec<_> = problems.iter().map(ToString::to_string).collect();
    assert_eq!(problems.len(), reasons.len(), "{problems:#?}");
    for (problem, reason) in problems.iter().zip(reasons) {
        assert!(problem.contains(reason), "{problem}");
    }
}

#[test]
fn changes_need_a_version() {
    let next = ("version = [1, 1]", "version = [1, 2]");
    let major = ("version = [1, 1]", "version = [2, 1]");
    let old = ("version = [1, 1]", "version = [1, 0]");
    compared(&[], &[]);
    compared(&[next], &[]);

    // At the end, with a newer minor version.
    let end = "{ name = \"temperature\", type = \"i16\", unit = \"0.1 C\" },";
    let added = |since| {
        let field = "{ name = \"load\", type = \"u8\", default = 0, since = ";
        format!("{end}\n  {field}{since} }},")
    };
    compared(&[next, (end, &added(2))], &[]);
    compared(&[next, (end, &added(1))], &["needs `since = 2`"]);
    compared(
        &[(end, &added(1))],
        &["load of Supply is new. This needs the version 1.2"],
    );

    let mode = "blink = 2 }";
    compared(&[next, (mode, "blink = 2, dim = 3 }")], &[]);
    compared(&[(mode, "blink = 2, dim = 3 }")], &["Mode got a new name"]);
    compared(
        &[next, (mode, "blink = 3 }")],
        &["Mode had blink = 2. This needs the version 2.0"],
    );

    let lease = "[[lease]]\nid = 1";
    let state = |since| format!("[[state]]\nid = 2\nname = \"New\"\n{since}\n{lease}");
    compared(&[next, (lease, &state("since = 2"))], &[]);
    compared(
        &[next, (lease, &state(""))],
        &["New is new, so it needs `since = 2`"],
    );
    compared(
        &[(lease, &state(""))],
        &["New is new. This needs the version 1.2"],
    );

    for (from, to, reason) in [
        ("max = 100", "max = 99", "the field level"),
        ("type = \"i16\"", "type = \"u16\"", "the field temperature"),
        ("unit = \"mV\"", "unit = \"V\"", "the field voltage"),
        ("role = \"user\"", "role = \"owner\"", "role of SetLight"),
        ("lease = \"light\"\n", "", "lease of SetLight"),
        ("repeat = true ", "repeat = false ", "repeat of SetLight"),
        (
            "name = \"SetLight\"",
            "name = \"Shine\"",
            "name of SetLight",
        ),
        (
            "  { name = \"voltage\", type = \"u16\", unit = \"mV\" },\n",
            "",
            "voltage",
        ),
    ] {
        let expected = if to.contains("Shine") {
            // Its reply has another name with it, and is named so in two places.
            vec![reason, "reply of SetLight", "name of SetLightReply"]
        } else {
            vec![reason]
        };
        compared(&[next, (from, to)], &expected);
        compared(&[major, (from, to)], &[]);
    }
    let fade = "\n  { name = \"fade_ms\", type = \"u16\", unit = \"ms\", since = 1, default = 0 },";
    compared(&[old, (fade, "")], &["lower than the released one"]);
}
