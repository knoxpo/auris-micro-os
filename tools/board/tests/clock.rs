//! The time of day in `auris.toml`: each zone that does not pass, and the code that the board module gets.

use auris_board::{Project, Refused, SETTINGS, TARGETS, lines, read_with};

const APP: &str = "schema = 1\n[app]\nprofile = \"micro\"\nboard = \"board.toml\"\n";
const BOARD: &str = "schema = 1\n[board]\nname = \"x\"\ntarget = \"esp32-wroom-32\"\n";

fn read(services: &str) -> Result<Project, Refused> {
    let open = |file: &str| match file {
        SETTINGS => Ok(format!("{APP}{services}")),
        "board.toml" => Ok(BOARD.to_owned()),
        _ => Err("no such file".to_owned()),
    };
    read_with(open, TARGETS)
}

#[test]
fn the_board_module_sets_the_zone() {
    let module = |services| read(services).unwrap().module();
    assert!(!module("").contains("clock"));
    let without = module("[services.clock]\n");
    assert!(without.contains("::auris::clock::__set_up(::core::option::Option::None);"));
    let with = module("[services.clock]\ntime_zone = \"CET-1CEST,M3.5.0,M10.5.0/3\"\n");
    assert!(
        with.contains(r#"const { ::auris::clock::Zone::new("CET-1CEST,M3.5.0,M10.5.0/3") }"#),
        "{with}"
    );
}

#[test]
fn it_works_beside_sleep() {
    let both = read("[services.clock]\n[services.sleep]\nmode = \"light\"\n").unwrap();
    assert!(both.board.sleep.is_some() && both.board.clock.is_some());
}

#[test]
fn a_wrong_setting_is_refused_with_its_line() {
    for (setting, texts) in [
        (
            "time_zone = \"Europe/Berlin\"",
            ["auris.toml:6:", "`auris time zone Europe/Berlin`"],
        ),
        (
            "time_zone = \"CET-1CEST\"",
            ["auris.toml:6:", "not when that begins and ends"],
        ),
        ("time_zone = 1", ["auris.toml:6:", "time_zone"]),
        ("zone = \"UTC0\"", ["auris.toml:6:", "time_zone"]),
    ] {
        let refused = read(&format!("[services.clock]\n{setting}\n")).unwrap_err();
        let text = lines(&refused.problems);
        assert!(texts.iter().all(|t| text.contains(t)), "{setting}: {text}");
    }
}

#[test]
fn a_zone_is_said_in_words() {
    for (line, words) in [
        ("UTC0", "the same as UTC"),
        ("UTC+2", "2 hours behind UTC"),
        (
            "CET-1CEST,M3.5.0,M10.5.0/3",
            "1 hour ahead of UTC, and 2 hours in summer",
        ),
        (
            "GMT0BST,M3.5.0/1,M10.5.0",
            "the same as UTC, and 1 hour ahead of UTC in summer",
        ),
        (
            "EST5EDT,M3.2.0,M11.1.0",
            "5 hours behind UTC, and 4 hours in summer",
        ),
        (
            "<-01>1<+00>,M3.5.0/0,M10.5.0/1",
            "1 hour behind UTC, and the same in summer",
        ),
        // In the south.
        (
            "AEST-10AEDT,M10.1.0,M4.1.0/3",
            "10 hours ahead of UTC, and 11 hours in summer",
        ),
        ("IST-5:30", "5 hours and 30 minutes ahead of UTC"),
    ] {
        let project = read(&format!("[services.clock]\ntime_zone = \"{line}\"\n")).unwrap();
        let clock = project.board.clock.unwrap();
        assert_eq!(clock.zone_in_words().as_deref(), Some(words), "{line}");
    }
    let without = read("[services.clock]\n").unwrap().board.clock.unwrap();
    assert_eq!(without.zone_in_words(), None);
}

#[test]
fn a_zone_that_people_read_the_wrong_way_round_gets_a_warning() {
    let warnings = |line: &str| {
        let project = read(&format!("[services.clock]\ntime_zone = \"{line}\"\n"));
        lines(&project.unwrap().warnings)
    };
    assert_eq!(
        warnings("UTC+2"),
        "auris.toml:6: time_zone is \"UTC+2\", and that is 2 hours behind UTC, because the number in it counts to the west. Write \"<-02>2\" for a place that is 2 hours behind UTC, or \"<+02>-2\" for one that is 2 hours ahead of UTC"
    );
    let text = warnings("GMT-5:30");
    for part in [
        "that is 5 hours and 30 minutes ahead of UTC",
        "Write \"<+0530>-5:30\" for a place that is 5 hours and 30 minutes ahead",
        "\"<-0530>5:30\" for one that is 5 hours and 30 minutes behind",
    ] {
        assert!(text.contains(part), "{part}\nis not in\n{text}");
    }
    // What it suggests, and zones with names of their own.
    for line in [
        "<-02>2",
        "<+02>-2",
        "<+0530>-5:30",
        "UTC0",
        "GMT0",
        "IST-5:30",
        "GMT0BST,M3.5.0/1,M10.5.0",
    ] {
        assert_eq!(warnings(line), "", "{line}");
    }
}
