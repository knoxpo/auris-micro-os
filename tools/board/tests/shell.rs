//! The shell in `auris.toml`: each setting that passes, and each that does not.

use auris_board::{Project, Refused, SETTINGS, Shell, TARGETS, lines, read_with};

const APP: &str = "schema = 1\n[app]\nprofile = \"micro\"\nboard = \"board.toml\"\n";
const BOARD: &str = "schema = 1\n[board]\nname = \"x\"\ntarget = \"esp32-wroom-32\"\n";

fn read(settings: &str) -> Result<Project, Refused> {
    let open = |file: &str| match file {
        SETTINGS => Ok(format!("{APP}{settings}")),
        "board.toml" => Ok(BOARD.to_owned()),
        _ => Err("no such file".to_owned()),
    };
    read_with(open, TARGETS)
}

#[test]
fn a_release_has_a_signed_shell_or_none() {
    let look = Some(Shell::Signed { control: false });
    let control = Some(Shell::Signed { control: true });
    for (settings, shell) in [
        ("", None),
        ("[services]\n", None),
        ("[services.shell]\n", None),
        ("[services.shell]\ncommands = [\"look\"]\n", None),
        ("[services.shell]\nrelease = \"off\"\n", Some(Shell::Off)),
        ("[services.shell]\nrelease = \"signed\"\n", look),
        ("[services]\nshell = { release = \"signed\" }\n", look),
        (
            "[services.shell]\nrelease = \"signed\"\ncommands = [\"look\"]\n",
            look,
        ),
        (
            "[services.shell]\nrelease = \"signed\"\ncommands = [\"look\", \"control\"]\n",
            control,
        ),
        (
            "[services.shell]\nrelease = \"signed\"\n[services.power]\nsource = \"mains\"\n",
            look,
        ),
    ] {
        let project =
            read(settings).unwrap_or_else(|r| panic!("{settings}: {}", lines(&r.problems)));
        assert_eq!(project.shell, shell, "{settings}");
    }
}

#[test]
fn everything_else_is_refused() {
    let signed = "release = \"signed\"\n";
    for (settings, line, message) in [
        ("release = \"open\"\n", 6, "a release has no open shell"),
        (
            "release = \"on\"\n",
            6,
            "release is signed or off, and not on",
        ),
        (
            "release = true\n",
            6,
            "release in [services.shell] has to be text",
        ),
        (
            "key = \"x\"\n",
            6,
            "unknown setting key in [services.shell]",
        ),
        (
            &format!("{signed}commands = [\"control\"]\n"),
            7,
            "commands always has look",
        ),
        (
            &format!("{signed}commands = [\"look\", \"pins\"]\n"),
            7,
            "the group pins of commands is planned",
        ),
        (
            &format!("{signed}commands = [\"look\", \"settings\"]\n"),
            7,
            "there is no group settings of built-in commands",
        ),
        (
            &format!("{signed}commands = [\"look\", \"files\"]\n"),
            7,
            "the group files of commands is planned",
        ),
        (
            &format!("{signed}commands = [\"look\", \"lamp\"]\n"),
            7,
            "there is no group lamp of built-in commands",
        ),
        (
            &format!("{signed}commands = []\n"),
            7,
            "commands in [services.shell] has to be a list",
        ),
        (
            "release = \"off\"\ncommands = [\"look\"]\n",
            7,
            "a release without a shell has no commands",
        ),
    ] {
        let refused = read(&format!("[services.shell]\n{settings}"));
        let Err(Refused { problems, .. }) = refused else {
            panic!("{settings} passes");
        };
        let text = lines(&problems);
        let expected = format!("auris.toml:{line}: {message}");
        assert!(text.starts_with(&expected), "{text}");
    }
}

/// A signed shell takes random numbers from the ADC, so its start disturbs the same pins as an analog input.
#[test]
fn a_signed_shell_warns_of_every_input_that_the_adc_disturbs() {
    let inputs = "[buses.uart2]\ntype = \"uart\"\nbind = { rx = 39 }\nbaud = 9600\n\
        [buses.spi2]\ntype = \"spi\"\nbind = { sck = 18, miso = 36 }\n";
    let pulses = "[devices.light]\ndriver = \"auris-pulse-input\"\nbind = { input = 39 }\n";
    let warnings = |board: &str, settings: &str| {
        let open = |file: &str| match file {
            SETTINGS => Ok(format!("{APP}{settings}")),
            "board.toml" => Ok(format!("{BOARD}{board}")),
            _ => Err("no such file".to_owned()),
        };
        let project = read_with(open, TARGETS).unwrap_or_else(|r| panic!("{}", lines(&r.problems)));
        project.warnings
    };
    let signed = "[services.shell]\nrelease = \"signed\"\n";
    for (board, count) in [(inputs, 2), (pulses, 1)] {
        let found = warnings(board, signed);
        assert_eq!(found.len(), count, "{}", lines(&found));
        for warning in found {
            assert_eq!(warning.code, Some("HW-102"));
            assert!(warning.text.contains("signed shell"), "{warning}");
        }
        for settings in ["", "[services.shell]\nrelease = \"off\"\n"] {
            assert_eq!(lines(&warnings(board, settings)), "");
        }
    }
}
