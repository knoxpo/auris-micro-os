//! The completion scripts in the shells that this computer has. Fish and PowerShell are not
//! tested: no computer of the project has them yet.
#![cfg(unix)]

mod common;

use std::{fs, os::unix::fs::symlink, path::PathBuf, process::Command};

use common::{BOARD_1, BOARD_2, Terminal, auris};

/// A folder with two boards in `dev`, and `auris` in `my bin`.
fn folder(test: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("completion-{test}"));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join("my bin")).unwrap();
    fs::create_dir(folder.join("dev")).unwrap();
    for name in [BOARD_1, BOARD_2] {
        fs::write(folder.join("dev").join(name), "").unwrap();
    }
    symlink(env!("CARGO_BIN_EXE_auris"), folder.join("my bin/auris")).unwrap();
    folder
}

fn shell(folder: &PathBuf, program: &str) -> Command {
    let settings = auris(folder);
    let mut shell = Command::new(program);
    shell.current_dir(folder);
    shell.envs(
        settings
            .get_envs()
            .filter_map(|(name, value)| Some((name, value?))),
    );
    let path = format!("{}:/usr/bin:/bin", folder.join("my bin").display());
    shell.env("PATH", path).env("HOME", folder);
    shell.env("AURIS_TEST_DEV", folder.join("dev"));
    shell
}

#[test]
fn bash_completes() {
    let folder = folder("bash");
    let port = |name| folder.join("dev").join(name).display().to_string();
    let ports = format!("{} {}", port(BOARD_1), port(BOARD_2));
    for (line, expected) in [
        ("auris fl", "flash"),
        ("auris flash --dr", "--dry-run"),
        ("auris flash --port ", &ports),
        // Bash replaces only what follows the `=`.
        ("auris flash --port=", &ports),
        ("auris new x --profile=mi", "micro"),
        ("~/my\\ bin/auris fl", ""),
        ("auris nothing ", ""),
        ("auris board ", "check init"),
        ("auris board init x --board esp32-b", "esp32-bench"),
        (
            "auris explain HW-00",
            "HW-001 HW-002 HW-003 HW-004 HW-005 HW-006 HW-007 HW-008 HW-009",
        ),
    ] {
        let script = r#"set -u
            eval "$(auris completion bash)"
            COMP_LINE=$1 COMP_POINT=${#1} COMPREPLY=()
            _auris
            echo "${COMPREPLY[*]-}""#;
        let mut bash = shell(&folder, "/bin/bash");
        let output = bash.args(["--norc", "-c", script, "bash", line]).output();
        let output = output.unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stderr), "", "{line}");
        let found = String::from_utf8(output.stdout).unwrap();
        assert_eq!(
            found.split_whitespace().collect::<Vec<_>>().join(" "),
            expected,
            "{line}"
        );
    }
}

#[test]
fn zsh_completes_when_its_settings_read_the_script() {
    if !std::path::Path::new("/bin/zsh").exists() {
        println!("not tested: this computer has no zsh");
        return;
    }
    let folder = folder("zsh");
    let settings = "PS1='ready> '\neval \"$(auris completion zsh)\"\n";
    fs::write(folder.join(".zshrc"), settings).unwrap();
    let mut zsh = shell(&folder, "/bin/zsh");
    // Without the settings of this computer.
    zsh.args(["-d", "-i"]).env("ZDOTDIR", &folder);
    let mut zsh = Terminal::start(zsh, 24, 200);
    zsh.wait_for("ready>");
    zsh.press("auris flash --dr\t");
    zsh.wait_for("auris flash --dry-run");
    zsh.press("\x15auris mo\t");
    zsh.wait_for("auris monitor");
    zsh.press("--port=\t\t");
    zsh.wait_for(BOARD_2);
    zsh.press("\x15auris inspect m\t");
    zsh.wait_for("auris inspect memory");
    zsh.press("\x15auris \t\t");
    zsh.wait_for("Compile and check the program, without a board");
    zsh.press("\x15exit\r");
    zsh.end();
}

#[test]
fn it_says_nothing_wrong() {
    let folder = folder("hidden");
    for words in [
        &[][..],
        &["update", ""],
        &["flash", "--port", "--json", ""],
        &["é"],
    ] {
        let output = auris(&folder)
            .arg("__complete")
            .args(words)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0));
        assert!(output.stderr.is_empty(), "{output:?}");
    }
    // PowerShell passes the word at the cursor in an option.
    let output = auris(&folder)
        .args(["__complete", "--word=", "flash", "--port"])
        .output();
    // Without the folder of stand-ins, there is no board.
    assert!(output.unwrap().stdout.is_empty());
    let output = auris(&folder)
        .args(["__complete", "--word=--mon", "flash"])
        .output();
    let text = String::from_utf8(output.unwrap().stdout).unwrap();
    assert!(
        text.starts_with("--monitor\tshow the output afterwards"),
        "{text}"
    );

    let output = auris(&folder).args(["completion", "zhs"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Did you mean zsh?"));
}
