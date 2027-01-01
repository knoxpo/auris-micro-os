//! A computer with toolchains of its own: a stand-in for rustup that keeps them in folders, as the real one
//! does. It also replaces a name without asking, so a test sees when `auris` lets it.

use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use super::{archives, auris, program};

const RUSTUP: &str = r#"[ "$RUSTUP_AUTO_INSTALL" = 0 ] || { echo 'this rustup would install Rust' >&2; exit 1; }
all=$RUSTUP_HOME/toolchains
case "$1 $2" in
  '--version ') echo 'rustup 1.29.4 (2026-11-02)' ;;
  'run '*)
    case $2 in /*) folder=$2 ;; *) folder=$all/$2 ;; esac
    [ -x "$folder/bin/$3" ] || { echo "error: toolchain '$2' is not installed" >&2; exit 1; }
    program=$folder/bin/$3; shift 3; exec "$program" "$@" ;;
  'toolchain link') /bin/rm -rf "$all/$3"; /bin/mkdir -p "$all"; /bin/ln -s "$4" "$all/$3" ;;
  'toolchain uninstall') /bin/rm -rf "$all/$3" ;;
  # The file has a folder, a tab and a name in each line. The list fills both with spaces, as rustup does up
  # to 40 and 20 columns. Here the columns are wider, so that every folder of a test is a short one.
  'override list') [ ! -s "$RUSTUP_HOME/overrides" ] && echo 'no overrides' ||
    /usr/bin/awk -F '\t' '{ printf "%-250s\t%-80s\n", $1, $2 }' "$RUSTUP_HOME/overrides" ;;
  'override set'|'override unset')
    [ "$2" = set ] && folder=$5 || folder=$4
    /usr/bin/awk -F '\t' -v folder="$folder" '$1 != folder' "$RUSTUP_HOME/overrides" >"$RUSTUP_HOME/new" 2>/dev/null
    /bin/mv "$RUSTUP_HOME/new" "$RUSTUP_HOME/overrides"
    [ "$2" = unset ] || printf '%s\t%s\n' "$5" "$3" >>"$RUSTUP_HOME/overrides" ;;
  'show active-toolchain') echo 'error: no active toolchain' >&2; exit 1 ;;
  *) echo "unexpected: $*" >&2; exit 1 ;;
esac"#;

pub const RUST: &str = "1.100.0.0";
pub const GCC: &str = "16.1.0_20260609";
pub const NAME: &str = "auris-esp32-1.100.0.0-gcc-16.1.0_20260609";

pub struct Computer(pub PathBuf);

impl Computer {
    /// With rustup, espflash and the Rust for this computer, and a project in `device`.
    pub fn new(test: &str) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("computer-{test}"));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let computer = Self(folder.canonicalize().unwrap());
        program(&computer.0.join("bin/rustup"), RUSTUP);
        archives::prepare(&computer.0, RUST);
        computer.espflash("bin/espflash", "4.7.0");
        program(&computer.0.join("bin/cc"), "");
        program(
            &computer.0.join("rustup/toolchains/1.100.1/bin/rustc"),
            "echo 'rustc 1.100.1 (20ddd0171 2026-11-25)'",
        );
        computer.project("device", "esp");
        computer
    }

    pub fn espflash(&self, file: &str, version: &str) {
        program(&self.0.join(file), &format!("echo 'espflash {version}'"));
    }

    pub fn project(&self, name: &str, channel: &str) {
        for (file, text) in [
            (
                "rust-toolchain.toml",
                format!("[toolchain]\nchannel = \"{channel}\"\n"),
            ),
            (
                "auris.toml",
                "schema = 1\n[app]\nprofile = \"micro\"\nboard = \"boards/device.toml\"\n".into(),
            ),
            (
                "boards/device.toml",
                "schema = 1\n[board]\nname = \"device\"\ntarget = \"esp32-wroom-32\"\n".into(),
            ),
        ] {
            let file = self.0.join(name).join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
    }

    /// Puts a compiler there, as somebody else would.
    pub fn compiler(&self, folder: &str, version: &str, gccs: &[&str]) {
        let mut make = Command::new(self.0.join("make"));
        make.arg(self.0.join(folder)).arg(version).args(gccs);
        assert!(make.status().unwrap().success());
    }

    pub fn command(&self, folder: &str, args: &[&str]) -> Command {
        let mut command = auris(&self.0.join(folder));
        command.env("PATH", self.0.join("bin"));
        command.env("AURIS_HOME", self.0.join("home"));
        command.env("RUSTUP_HOME", self.0.join("rustup"));
        command.env("HOME", self.0.join("person"));
        command.env("AURIS_TEST_VERSIONS", self.0.join("versions.env"));
        // `auris` has to set this itself.
        command.env_remove("RUSTUP_AUTO_INSTALL");
        command.args(args);
        command
    }

    pub fn run(&self, folder: &str, args: &[&str]) -> Output {
        self.command(folder, args).output().unwrap()
    }

    pub fn has(&self, file: &str) -> bool {
        self.0.join(file).exists()
    }

    pub fn read(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).unwrap()
    }

    /// Where a name in rustup leads.
    pub fn leads(&self, name: &str) -> PathBuf {
        let link = fs::read_link(self.0.join("rustup/toolchains").join(name)).unwrap();
        link.canonicalize().unwrap()
    }

    /// Every file and folder in this one: its place on the disk, when it changed, and its contents. Also
    /// a file that was replaced by the same one differs.
    pub fn everything(&self, folder: &str) -> BTreeMap<PathBuf, (u64, i64, i64, Vec<u8>)> {
        let mut all = BTreeMap::new();
        let mut open = vec![self.0.join(folder)];
        while let Some(place) = open.pop() {
            let about = fs::symlink_metadata(&place).unwrap();
            if about.is_dir() {
                open.extend(
                    fs::read_dir(&place)
                        .unwrap()
                        .map(|entry| entry.unwrap().path()),
                );
            }
            let contents = match about.is_file() {
                true => fs::read(&place).unwrap(),
                false => Vec::new(),
            };
            all.insert(
                place,
                (about.ino(), about.mtime(), about.mtime_nsec(), contents),
            );
        }
        assert!(all.len() > 3, "{all:?}");
        all
    }
}
