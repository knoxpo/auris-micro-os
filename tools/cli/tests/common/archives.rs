//! Small archives in place of the ones that `auris setup` downloads for the ESP32 compiler, and a stand-in
//! for curl that brings them. They have checksums of their own, so `auris` compares them as it does the
//! real ones.

use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
};

use sha2::{Digest, Sha256};

use super::program;

/// In MB, for this computer.
pub const SIZE: u32 = if cfg!(target_os = "macos") {
    237
} else if cfg!(target_arch = "aarch64") {
    272
} else {
    282
};
const RUST_COMPUTER: &str = if cfg!(target_os = "macos") {
    "aarch64-apple-darwin"
} else if cfg!(target_arch = "aarch64") {
    "aarch64-unknown-linux-gnu"
} else {
    "x86_64-unknown-linux-gnu"
};

/// Makes a toolchain: `make <folder> <version> <GCC>...`. It finds its own place each time, so it can move.
const MAKE: &str = r#"folder=$1; version=$2; shift 2
/bin/mkdir -p "$folder/bin"
/bin/cat >"$folder/bin/rustc" <<END
#!/bin/sh
case "\$1" in
  --version) echo 'rustc 1.100.0-nightly (0123 2026-11-16) ($version)' ;;
  --print=sysroot) cd "\${0%/*}/.." && /bin/pwd -P ;;
esac
END
printf '#!/bin/sh\necho "cargo of %s" >&2\nexit 1\n' "$version" >"$folder/bin/cargo"
/bin/chmod +x "$folder"/bin/*
for gcc; do
  bin=$folder/xtensa-esp-elf/esp-$gcc/xtensa-esp-elf/bin
  /bin/mkdir -p "$bin"
  printf '#!/bin/sh\necho "xtensa-esp-elf-gcc (crosstool-NG esp-%s) 1"\n' "$gcc" >"$bin/xtensa-esp32-elf-gcc"
  /bin/chmod +x "$bin/xtensa-esp32-elf-gcc"
done"#;

/// `pack <name of an archive> [version inside]`. The script in an archive joins its part with the others, as
/// the real one does.
const PACK: &str = r#"name=$1; work=$HERE/pack; to=$HERE/archives/$name
/bin/rm -rf "$work"; /bin/mkdir -p "$work" "$HERE/archives"
script() {
  /bin/cat >"$work/$1/install.sh" <<'END'
echo "$*" >>"$HERE/scripts.log"
echo 'text on the normal output'
[ ! -e "$HERE/broken" ] || exit 1
# The real one also splits its options at a space, and a value at a `=`.
for word in $*; do case $word in --prefix=*) to=$(echo "$word" | /usr/bin/cut -d= -f2) ;; --*) ;; *) exit 1 ;; esac; done
[ -n "$to" ] && /bin/mkdir -p "$to" && /bin/cp -R $(/usr/bin/dirname $0)/part/. "$to"
END
  /usr/bin/tar -cf "$to" -C "$work" "$1"
}
case $name in
  rust-src-*)
    /bin/mkdir -p "$work/rust-src-nightly/part/lib/rustlib/src"
    echo source >"$work/rust-src-nightly/part/lib/rustlib/src/lib.rs"
    script rust-src-nightly ;;
  rust-*)
    version=${name#rust-}; version=${2:-${version%%-*}}
    /bin/sh "$HERE/make" "$work/rust-nightly/part" "$version"
    script rust-nightly ;;
  xtensa-esp-elf-*)
    gcc=${name#xtensa-esp-elf-}; gcc=${gcc%%-*}
    /bin/sh "$HERE/make" "$work/all" 0 "$gcc"
    /usr/bin/tar -cf "$to" -C "$work/all/xtensa-esp-elf/esp-$gcc" xtensa-esp-elf ;;
  *) echo "no archive $name" >&2; exit 1 ;;
esac"#;

const CURL: &str = r#"echo "$*" >>"$HERE/curl.log"
while [ "$1" != --output ]; do shift; done
to=$2; name=${3##*/}
[ ! -e "$HERE/junk" ] || { echo 'another file' >"$to"; exit; }
[ -e "$HERE/archives/$name" ] || /bin/sh "$HERE/pack.sh" "$name" || exit 22
/bin/cp "$HERE/archives/$name" "$to""#;

/// Puts the archives of the pinned versions into this folder, and the programs that `auris setup` needs for
/// them into `bin`. `inside` is the version that the compiler in the archive has.
pub fn prepare(folder: &Path, inside: &str) {
    let here = format!("HERE='{}'; export HERE\n", folder.display());
    program(&folder.join("make"), MAKE);
    program(&folder.join("pack.sh"), &format!("{here}{PACK}"));
    program(&folder.join("bin/curl"), &format!("{here}{CURL}"));
    program(&folder.join("bin/tar"), "exec /usr/bin/tar \"$@\"");
    program(
        &folder.join("bin/bash"),
        &format!("{here}exec /bin/bash \"$@\""),
    );
    for name in ["xz", "unzip"] {
        program(&folder.join("bin").join(name), "exit 1");
    }
    let real = include_str!("../../../../scripts/versions.env");
    let of = |key: &str| {
        let line = real.lines().find_map(|line| line.strip_prefix(key));
        line.unwrap().strip_prefix('=').unwrap()
    };
    let (rust, gcc) = (of("XTENSA_VERSION"), of("XTENSA_GCC_VERSION"));
    let gcc_computer = RUST_COMPUTER.replace("-unknown", "");
    let files = [
        (
            "XTENSA_SHA256",
            format!("rust-{rust}-{RUST_COMPUTER}.tar.xz"),
        ),
        ("XTENSA_SRC_SHA256", format!("rust-src-{rust}.tar.xz")),
        (
            "XTENSA_GCC_SHA256",
            format!("xtensa-esp-elf-{gcc}-{gcc_computer}.tar.xz"),
        ),
    ];
    let digests = files.map(|(key, name)| {
        let mut pack = Command::new("/bin/sh");
        pack.arg(folder.join("pack.sh")).arg(&name).arg(inside);
        assert!(pack.stdout(Stdio::null()).status().unwrap().success());
        let digest = Sha256::digest(fs::read(folder.join("archives").join(name)).unwrap());
        let digest: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        (key, digest)
    });
    let lines = real.lines().map(|line| {
        let (key, _) = line.split_once('=').unwrap_or_default();
        let found = digests.iter().find(|(start, _)| key.starts_with(start));
        found.map_or(line.to_owned(), |(_, digest)| format!("{key}={digest}"))
    });
    let text = lines.collect::<Vec<_>>().join("\n");
    fs::write(folder.join("versions.env"), text).unwrap();
}
