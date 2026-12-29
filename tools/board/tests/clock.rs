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
