//! The table `[tools]` in `auris.toml`, which only a project with another espflash than its release needs.

use auris_board::{SETTINGS, TARGETS, lines, read_with};

#[test]
fn only_a_version_of_espflash_can_be_there() {
    let read = |tools: &str| {
        let open = |file: &str| match file {
            SETTINGS => Ok(format!(
                "schema = 1\n[app]\nprofile = \"micro\"\nboard = \"board.toml\"\n{tools}"
            )),
            _ => Ok("schema = 1\n[board]\nname = \"x\"\ntarget = \"esp32-wroom-32\"\n".into()),
        };
        read_with(open, TARGETS)
            .err()
            .map_or(String::new(), |refused| lines(&refused.problems))
    };
    assert_eq!(read(""), "");
    assert_eq!(read("[tools]\nespflash = \"4.8.0\"\n"), "");
    for (tools, message) in [
        ("[tools]\n", "auris.toml:5: espflash in [tools] is missing"),
        (
            "[tools]\nespflash = \"/opt/espflash\"\n",
            "auris.toml:6: espflash in [tools] is /opt/espflash, but has to be a version",
        ),
        (
            "[tools]\nespflash = 4\n",
            "auris.toml:6: espflash in [tools] has to be text",
        ),
        (
            "[tools]\nesp32-compiler = \"1.0\"\n",
            "auris.toml:6: unknown setting esp32-compiler in [tools]",
        ),
    ] {
        let found = read(tools);
        assert!(found.starts_with(message), "{found}");
    }
}
