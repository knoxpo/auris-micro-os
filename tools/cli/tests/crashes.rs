//! `auris inspect crashes`, with a stand-in for espflash that has the flash of a board in a file.
#![cfg(unix)]

mod common;

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Output,
};

use auris_crash::{Kind, Record, StackUse, Text};
use auris_pack::layout::{FlashLayout, MICRO, NANO};

const ESPFLASH: &str = r#"if [ "$1" = --version ]; then echo "espflash 4.7.0"; exit; fi
echo "$@" >>"$HERE/log"
for file; do start=$size; size=$last; last=$file; done
/bin/dd if="$HERE/flash" of="$file" bs=1 skip=$(($start)) count=$(($size)) 2>/dev/null"#;

fn folder(name: &str, layout: &FlashLayout, records: &[Record]) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("crashes-{name}"));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join("boards")).unwrap();
    fs::create_dir_all(folder.join("bin")).unwrap();
    let write = |file: &str, text: &str| fs::write(folder.join(file), text).unwrap();
    write("port", "");
    write(
        "auris.toml",
        &format!(
            "schema = 1\n[app]\nprofile = \"{}\"\nboard = \"boards/device.toml\"\n",
            layout.name
        ),
    );
    write(
        "boards/device.toml",
        "schema = 1\n[board]\nname = \"device\"\ntarget = \"esp32-wroom-32\"\n",
    );
    let here = folder.display();
    write(
        "bin/espflash",
        &format!("#!/bin/sh\nHERE='{here}'\n{ESPFLASH}\n"),
    );
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(folder.join("bin/espflash"), mode).unwrap();

    let mut flash = vec![0xFF; layout.size as usize];
    let area = layout.crash_and_logs;
    for (sector, record) in (area.start..area.end).step_by(4096).zip(records) {
        flash[sector as usize..][..200].copy_from_slice(&record.to_bytes());
    }
    fs::write(folder.join("flash"), flash).unwrap();
    folder
}

fn inspect(folder: &Path, args: &[&str]) -> Output {
    let mut command = common::auris(folder);
    command.env("PATH", folder.join("bin"));
    command.env("AURIS_PORT", folder.join("port"));
    command
        .args(["inspect", "crashes"])
        .args(args)
        .output()
        .unwrap()
}

fn records() -> [Record; 2] {
    let hang = Record {
        sequence: 7,
        ..Record::new(Kind::Watchdog, 0, Text::new("motor"), "no sign of life")
    };
    let panic = Record {
        sequence: 6,
        address: Some(0x400D_1234),
        build: [0x15, 0xB2, 0x4A, 0x11, 0xE0, 0x30, 0xFA, 0x0B],
        stack: StackUse::new(900, 4096),
        fullest: (Text::new("sensor"), StackUse::new(1000, 1024)),
        ..Record::new(Kind::Panic, 1_234_567, Text::new("main"), "a\x1b[2Jb")
    };
    [hang, panic]
}

#[test]
fn the_latest_comes_first() {
    for layout in [MICRO, NANO] {
        // The oldest place is the next one to be used, so the order in flash says nothing.
        let [hang, panic] = records();
        let folder = folder(layout.name, &layout, &[panic, hang]);
        let output = inspect(&folder, &[]);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let text = String::from_utf8(output.stdout).unwrap();
        let expected = "\
7. hang in \"motor\", at an unknown time
   no sign of life

6. panic in \"main\", 1.235 s after the start
   a [2Jb
   at       0x400d1234
   build    15b24a11e030fa0b
   stack    900 of 4096 bytes used
   least room left on the stack of \"sensor\", 1000 of 1024 bytes used";
        assert!(text.trim_end().ends_with(expected), "{text}");
        // It only reads, and only this area.
        let log = fs::read_to_string(folder.join("log")).unwrap();
        let area = layout.crash_and_logs;
        let end = format!(" {:#x} {:#x} ", area.start, area.end - area.start);
        assert!(
            log.starts_with("read-flash ") && log.contains(&end),
            "{log}"
        );
        assert!(log.contains("--after hard-reset"));
        assert_eq!(log.lines().count(), 1);
        let file = log.trim_end().rsplit(' ').next().unwrap();
        assert!(!Path::new(file).exists(), "{file} is still there");
    }
}

#[test]
fn json_has_everything() {
    let folder = folder("json", &MICRO, &records());
    let output = inspect(&folder, &["--json"]);
    let text = String::from_utf8(output.stdout).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let [hang, panic] = [0, 1].map(|n| &json["crashes"][n]);
    assert_eq!(hang["number"], 7);
    assert_eq!(hang["reason"], "hang");
    for unknown in ["uptime_us", "address", "build_id", "stack", "fullest_stack"] {
        assert!(hang[unknown].is_null(), "{text}");
    }
    assert_eq!(panic["message"], "a\x1b[2Jb");
    assert_eq!(panic["uptime_us"], 1_234_567);
    assert_eq!(panic["address"], 0x400D_1234);
    assert_eq!(panic["build_id"], "15b24a11e030fa0b");
    assert_eq!(panic["stack"]["used_bytes"], 900);
    assert_eq!(panic["fullest_stack"]["thread"], "sensor");
}

#[test]
fn a_board_without_records() {
    let folder = folder("none", &MICRO, &[]);
    let output = inspect(&folder, &[]);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        text.starts_with("No crash records on the board on "),
        "{text}"
    );
}
