//! What `auris provision` writes, and where the label code is not. espflash and the board are stand-ins.
#![cfg(unix)]

mod common;

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use auris_pairing::{FACTORY_DATA, from_factory_data};

const SECTOR: usize = 4096;
/// The profile, and where the layout has its factory data.
const MICRO: (&str, usize, usize) = ("micro", 0x1_3000, 4);
const NANO: (&str, usize, usize) = ("nano", 0xE000, 2);

/// Keeps the flash in the file `board`, and notes its arguments. It finds the label before it writes. OUTCOME says what goes wrong
/// with a write.
const ESPFLASH: &str = r#"if [ "$1" = --version ]; then echo "espflash 4.7.0"; exit; fi
echo "$@" >>"$HERE/log"
for file; do :; done
ls -ld "${file%/*}" | cut -c1-10 >>"$HERE/rights"
case "$1" in
  read-flash)
    size=$(eval "echo \${$(($# - 1))}"); start=$(eval "echo \${$(($# - 2))}")
    dd if="$HERE/board" of="$file" bs=4096 skip=$((start / 4096)) count=$((size / 4096)) 2>/dev/null ;;
  write-bin)
    ls "$HERE"/home/labels/*.txt >/dev/null || { echo "no label yet" >&2; exit 1; }
    if [ "$OUTCOME" = lost ]; then printf 'Error:   \303\227 Communication error\n' >&2; exit 1; fi
    start=$(eval "echo \${$(($# - 1))}")
    dd if="$file" of="$HERE/board" bs=4096 seek=$((start / 4096)) conv=notrunc 2>/dev/null
    if [ "$OUTCOME" = wrong ]; then printf x | dd of="$HERE/board" bs=1 seek=$((start + 30)) conv=notrunc 2>/dev/null; fi ;;
  *) echo "what is $1?" >&2; exit 1 ;;
esac"#;

struct Test {
    folder: PathBuf,
    start: usize,
    /// All that the command and espflash's arguments have shown.
    shown: Vec<u8>,
}

impl Test {
    fn new(name: &str) -> Self {
        Self::with(name, MICRO)
    }

    fn with(name: &str, (profile, start, sectors): (&str, usize, usize)) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("provision-{name}"));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("boards")).unwrap();
        fs::create_dir(folder.join("temporary")).unwrap();
        let here = folder.display();
        let text = format!("HERE='{here}'\n{ESPFLASH}");
        common::program(&folder.join("espflash"), &text);
        let settings = format!("[app]\nprofile = \"{profile}\"\nboard = \"boards/device.toml\"\n");
        for (file, text) in [
            ("port", ""),
            ("auris.toml", &*format!("schema = 1\n{settings}")),
            ("Cargo.toml", "[package]\nname = \"lamp\"\n"),
            (
                "boards/device.toml",
                "schema = 1\n[board]\nname = \"device\"\ntarget = \"esp32-wroom-32\"\n",
            ),
        ] {
            fs::write(folder.join(file), text).unwrap();
        }
        // Something else before and behind the factory data.
        let mut board = vec![0x5A; 0x2_0000];
        board[start..][..sectors * SECTOR].fill(0xFF);
        fs::write(folder.join("board"), board).unwrap();
        Self {
            folder,
            start,
            shown: Vec::new(),
        }
    }

    fn run(&mut self, args: &[&str], outcome: &str) -> Output {
        let output = common::auris(&self.folder)
            .arg("provision")
            .args(args)
            .env("PATH", "/usr/bin:/bin")
            .env("AURIS_ESPFLASH", self.folder.join("espflash"))
            .env("AURIS_HOME", self.folder.join("home"))
            .env("AURIS_PORT", self.folder.join("port"))
            .env("TMPDIR", self.folder.join("temporary"))
            .env("OUTCOME", outcome)
            .output()
            .unwrap();
        self.shown.extend(&output.stdout);
        self.shown.extend(&output.stderr);
        let left = fs::read_dir(self.folder.join("temporary")).unwrap();
        assert_eq!(left.count(), 0, "a file with the record is left");
        output
    }

    fn board(&self) -> Vec<u8> {
        fs::read(self.folder.join("board")).unwrap()
    }

    fn labels(&self) -> Vec<PathBuf> {
        let folder = fs::read_dir(self.folder.join("home/labels"));
        let files = folder.into_iter().flatten();
        files.map(|file| file.unwrap().path()).collect()
    }

    /// The Python in label_keys.py reads the flash and the label a second time.
    fn check(&self, label: &Path) {
        let part = self.folder.join("part.bin");
        fs::write(&part, &self.board()[self.start..][..2 * SECTOR]).unwrap();
        let script = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/label_keys/label_keys.py"
        );
        let mut python = Command::new("/usr/bin/python3");
        python.args(["-I", script, "device"]).args([&part, label]);
        let output = python.output().unwrap();
        assert!(output.status.success(), "{output:?}");
    }

    /// Looks for the code, the salt and w0 of each label in all that was shown.
    fn nothing_was_shown(&self) {
        let mut shown = self.shown.clone();
        shown.extend(fs::read(self.folder.join("log")).unwrap_or_default());
        let text = String::from_utf8_lossy(&shown).to_lowercase();
        for label in self.labels() {
            let label = fs::read_to_string(label).unwrap().to_lowercase();
            let code = label.lines().nth(2).unwrap().strip_prefix("code ").unwrap();
            assert!(!text.contains(code) && !text.contains(&code.replace('-', "")));
        }
        for sector in self.board()[self.start..][..2 * SECTOR].chunks(SECTOR) {
            let Some((_, record)) = from_factory_data(sector.first_chunk().unwrap()) else {
                continue;
            };
            // The salt, w0 and the first bytes of L. Four bytes of each are enough to find them.
            for secret in [&record[4..8], &record[20..24], &record[53..57]] {
                let hex: String = secret.iter().map(|b| format!("{b:02x}")).collect();
                assert!(!text.contains(&hex));
                assert!(!shown.windows(4).any(|part| part == secret));
            }
        }
    }
}

#[track_caller]
fn assert_fails(output: &Output, code: i32, message: &str) {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(text.contains(message), "{message:?} is not in {text:?}");
}

#[test]
fn a_new_device_gets_an_identity_and_keeps_it() {
    for (name, layout) in [("micro", MICRO), ("nano", NANO)] {
        let mut test = Test::with(name, layout);
        let before = test.board();
        let output = test.run(&[], "");
        assert!(output.status.success(), "{output:?}");
        let labels = test.labels();
        let [label] = &labels[..] else {
            panic!("{labels:?}")
        };
        test.check(label);
        let mode = label.metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let after = test.board();
        assert_eq!(after[..test.start], before[..test.start]);
        let end = test.start + 2 * SECTOR;
        assert_eq!(after[end..], before[end..]);

        // The name of the file has the short identity, which the output shows too.
        let short = label.file_stem().unwrap().to_str().unwrap();
        let short = short.strip_prefix("lamp-").unwrap();
        assert!(String::from_utf8_lossy(&output.stdout).contains(short));
        let again = test.run(&[], "");
        assert_fails(&again, 1, &format!("has the identity {short} already"));
        assert!(test.board() == after && test.labels() == labels);
        let rights = fs::read_to_string(test.folder.join("rights")).unwrap();
        assert!(rights.lines().all(|line| line == "drwx------"), "{rights}");
        test.nothing_was_shown();
    }
}

#[test]
fn replace_makes_all_of_it_new() {
    let mut test = Test::new("replace");
    let first = test.run(&["--json"], "");
    let text = String::from_utf8(first.stdout).unwrap();
    assert!(text.contains("\"replaced\":false"), "{text}");
    let old_label = test.labels().remove(0);
    let old = test.board();
    let second = test.run(&["--replace", "--json"], "");
    let text = String::from_utf8(second.stdout).unwrap();
    assert!(text.contains("\"replaced\":true"), "{text}");
    let labels = test.labels();
    assert_eq!(labels.len(), 2);
    test.check(labels.iter().find(|label| **label != old_label).unwrap());
    // Each of the parts that are random: the ID, the salt and w0.
    for (at, length) in [(4, 16), (24, 16), (40, 32)] {
        let at = test.start + at;
        assert_ne!(old[at..][..length], test.board()[at..][..length]);
    }
    test.nothing_was_shown();
}

#[test]
fn damaged_or_unknown_data_is_kept_too() {
    let mut test = Test::new("damaged");
    assert!(test.run(&[], "").status.success());
    let mut board = test.board();
    board[test.start + 50] ^= 1;
    fs::write(test.folder.join("board"), &board).unwrap();
    assert_fails(&test.run(&[], ""), 1, "has the identity");
    board[test.start + SECTOR + FACTORY_DATA - 1] ^= 1;
    fs::write(test.folder.join("board"), &board).unwrap();
    let message = "has factory data that this command cannot read";
    assert_fails(&test.run(&[], ""), 1, message);
    // One byte that is not ours, in the last sector.
    let mut test = Test::new("unknown");
    let mut board = test.board();
    board[test.start + 4 * SECTOR - 1] = 0;
    fs::write(test.folder.join("board"), &board).unwrap();
    assert_fails(&test.run(&[], ""), 1, message);
    assert!(test.board() == board && test.labels().is_empty());
}

#[test]
fn the_label_is_there_when_a_write_fails() {
    for (outcome, code, message) in [
        ("lost", 3, "cannot write to the board"),
        ("wrong", 1, "does not have what was written"),
    ] {
        let mut test = Test::new(outcome);
        let output = test.run(&[], outcome);
        assert_fails(&output, code, message);
        assert_fails(&output, code, "Run `auris provision --replace`");
        assert_eq!(test.labels().len(), 1);
        test.nothing_was_shown();
    }
}

#[test]
fn without_a_place_for_the_label_nothing_is_written() {
    let mut test = Test::new("label");
    let before = test.board();
    fs::write(test.folder.join("there.txt"), "mine").unwrap();
    let taken = test.run(&["--label", "there.txt"], "");
    assert_fails(&taken, 1, "is never overwritten");
    let git = Command::new("git")
        .args(["init", "--quiet"])
        .arg(test.folder.join("repository"))
        .status();
    assert!(git.unwrap().success());
    let public = test.run(&["--label", "repository/label.txt"], "");
    assert_fails(&public, 1, "would take the label code");
    let text = fs::read_to_string(test.folder.join("there.txt")).unwrap();
    assert!(test.board() == before && text == "mine");
}
