#!/bin/bash
# Several versions of the ESP32 compiler side by side, with the real rustup and the real compiler, and all of
# it in home folders of its own. It copies the pinned compiler of this computer, which takes almost no space on
# a Mac, and downloads nothing: a stand-in for curl brings archives of it, with checksums of their own. The
# other version is a copy too, which
# only calls itself something else. Takes a few minutes. Never touches a board.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
fail() { echo "FAILED: $*" >&2; exit 1; }
check_esp || exit 1
repo=$PWD
unset AURIS_TEST_VERSIONS AURIS_ESP32_COMPILER AURIS_ESPFLASH RUSTUP_TOOLCHAIN CARGO_TARGET_DIR RUSTFLAGS CARGO_ENCODED_RUSTFLAGS
toolchains=${RUSTUP_HOME:-$HOME/.rustup}/toolchains
compiler=$(cd "$toolchains/$ESP" && pwd -P)
rustup_folder=$(dirname "$(command -v rustup)")
downloads=${CARGO_HOME:-$HOME/.cargo}/registry
espflash=$(command -v espflash)
cargo build --quiet --locked --target-dir target/host -p auris-cli
auris=$repo/target/host/debug/auris

work=$(mktemp -d "${TMPDIR:-/tmp}/auris-toolchains-XXXXXX")
work=$(cd "$work" && pwd -P)
home=$work/home
mkdir -p "$home/.rustup/toolchains" "$home/.cargo" "$work/bin"
ln -s "$downloads" "$home/.cargo/registry"
for toolchain in "$toolchains/$RUST_VERSION"-*; do ln -s "$toolchain" "$home/.rustup/toolchains"; done
ln -s "$espflash" "$work/bin/espflash"

# On a Mac, -c shares the space with the original.
clone() { cp -Rc "$1" "$2" 2>/dev/null || cp -R "$1" "$2"; }
# The pinned compiler as its makers ship it: without the two files that `auris setup` adds. One of them has
# the version of GCC in it.
# Usage: plain <folder>
plain() {
  clone "$compiler" "$1"
  rm -f "$1/auris-tool.toml" "$1"/lib/rustlib/*/bin/xtensa-esp32-elf-gcc
}
# Only rustup, Cargo and the system, and no variable of this computer.
clean() {
  env -i ${AURIS_TEST_VERSIONS:+AURIS_TEST_VERSIONS="$AURIS_TEST_VERSIONS"} HOME="$home" TMPDIR="${TMPDIR:-/tmp}" CARGO_NET_OFFLINE=true \
    PATH="$rustup_folder:/usr/bin:/bin:/usr/sbin:/sbin" ${CARGO_BUILD_JOBS:+CARGO_BUILD_JOBS="$CARGO_BUILD_JOBS"} "$@"
}
in_project() { (cd "$work/$1" && clean env PATH="$work/bin:$rustup_folder:/usr/bin:/bin:/usr/sbin:/sbin" "$auris" "${@:2}"); }
build() { in_project "$1" build "${@:2}" >"$work/$1.log" 2>&1 || { cat "$work/$1.log"; fail "$1 does not build"; }; }
images() { (cd "$work/$1/target/auris" && shasum -a 256 app.bin bootloader.bin flash.bin); }
says() { grep -qF -- "$2" "$work/$1.log" || { cat "$work/$1.log"; fail "$1 does not say: $2"; }; }
# Every file of a folder, with its contents, its time and its place on the disk.
state() {
  (cd "$1" && find . -type f -print0 | sort -z | xargs -0 shasum -a 256 && find . -print0 | sort -z | xargs -0 ls -dil) |
    shasum -a 256
}

# Usage: other <folder> <version> <GCC version>
other() {
  local folder=$1 gcc=$1/xtensa-esp-elf/esp-$3 program=xtensa-esp-elf/bin/xtensa-esp32-elf-gcc
  plain "$folder"
  if [ "$3" != "$XTENSA_GCC_VERSION" ]; then mv "$folder/xtensa-esp-elf/esp-$XTENSA_GCC_VERSION" "$gcc"; fi
  call_itself "$gcc/$program" "$XTENSA_GCC_VERSION" "$3"
  mv "$folder/bin/rustc" "$folder/bin/rustc-real"
  printf '#!/bin/bash\nif [[ "$*" =~ ^(-V|--version)$ ]]; then "${0%%/*}/rustc-real" "$@" | sed "s/(%s)/(%s)/"; exit; fi\nexec "${0%%/*}/rustc-real" "$@"\n' \
    "$XTENSA_VERSION" "$2" >"$folder/bin/rustc"
  chmod +x "$folder/bin/rustc"
}
# A GCC that says another version. With an option, it also makes other code. The real one stays in a folder
# beside it, because it looks for its parts by its own name and place.
# Usage: call_itself <program> <old version> <new version> [option]
call_itself() {
  local bin=${1%/*}
  [ -d "$bin-real" ] || clone "$bin" "$bin-real"
  printf '#!/bin/bash\nreal=${0%%/*}-real/${0##*/}\nif [ "$1" = --version ]; then "$real" "$@" | sed "s/%s/%s/"; exit; fi\nexec "$real" "$@" %s\n' \
    "$2" "$3" "${4:-}" >"$bin/new"
  chmod +x "$bin/new"
  mv -f "$bin/new" "$1"
}

# The name is in the image, and all projects here have to give the same. So each is a `device` in a folder.
project() {
  mkdir "$work/$1.new"
  (cd "$work/$1.new" && clean "$auris" new device --profile micro --target esp32-wroom-32 --os-path "$repo" >/dev/null)
  mv "$work/$1.new/device" "$work/$1"
  cp "$repo/examples/esp32/hello/src/main.rs" "$work/$1/src/main.rs"
}
channel() { perl -pi -e "s/^channel = .*/channel = \"$2\"/" "$work/$1/rust-toolchain.toml"; }
# Takes the last build of a project away.
forget() { rm -r "${work:?}/${1:?}/target"; }

esp=$home/.rustup/toolchains/esp
echo "1. The image as before: an older project, and a right toolchain under the old name"
ln -s "$compiler" "$esp"
project old
channel old esp
build old
images old | tee "$work/expected"
same() { diff "$work/expected" <(images "$1") || fail "$1 is another image"; echo "   $1 is the same image"; }
unlink "$esp"

echo "2. Another version is esp now. auris setup installs the pinned one beside it"
other "$esp" 1.99.0.0 15.2.0_1
before=$(state "$esp")
echo "export PATH=$esp/xtensa-esp-elf/esp-15.2.0_1/xtensa-esp-elf/bin:\$PATH" >"$home/export-esp.sh"
forget old
if in_project old build >"$work/old.log" 2>&1; then fail "it took a wrong compiler"; fi
says old "(1.99.0.0). Run \`auris setup\`"
# Three archives as the real ones are, but not compressed.
archives=$work/archives
mkdir -p "$archives" "$work/pack/rust-nightly" "$work/pack/rust-src-nightly"
cat >"$work/pack/rust-nightly/install.sh" <<'END'
for word; do case $word in --prefix=*) to=${word#--prefix=} ;; esac; done
[ "$to" = new ] || exit 1
mkdir -p "$to"
cp -R "${0%/*}/part/." "$to"
END
cp "$work/pack/rust-nightly/install.sh" "$work/pack/rust-src-nightly"
plain "$work/pack/rust-nightly/part"
rm -rf "$work"/pack/rust-nightly/part/{xtensa-esp-elf,xtensa-esp32-elf-clang}
mkdir -p "$work/pack/rust-src-nightly/part/lib/rustlib"
mv "$work/pack/rust-nightly/part/lib/rustlib/src" "$work/pack/rust-src-nightly/part/lib/rustlib"
tar -cf "$archives/rust" -C "$work/pack" rust-nightly
tar -cf "$archives/source" -C "$work/pack" rust-src-nightly
tar -cf "$archives/gcc" -C "$compiler/xtensa-esp-elf/esp-$XTENSA_GCC_VERSION" xtensa-esp-elf
rm -r "${work:?}/pack"
digest() { shasum -a 256 "$archives/$1" | cut -d' ' -f1; }
sed -E -e "s/^(XTENSA_SHA256_.*)=.*/\1=$(digest rust)/" -e "s/^(XTENSA_SRC_SHA256)=.*/\1=$(digest source)/" \
  -e "s/^(XTENSA_GCC_SHA256_.*)=.*/\1=$(digest gcc)/" scripts/versions.env >"$work/versions.env"
cat >"$work/bin/curl" <<END
#!/bin/bash
while [ "\$1" != --output ]; do shift; done
case \${3##*/} in
  rust-src-$XTENSA_VERSION.*) from=source ;;
  rust-$XTENSA_VERSION-*) from=rust ;;
  xtensa-esp-elf-$XTENSA_GCC_VERSION-*) from=gcc ;;
  *) echo "no archive for \$3" >&2; exit 22 ;;
esac
cp "$archives/\$from" "\$2"
END
chmod +x "$work/bin/curl"
# A wrong file is refused before anything is unpacked.
if AURIS_TEST_VERSIONS='' in_project old setup --yes >"$work/old.log" 2>&1; then fail "it took archives with other checksums"; fi
says old "is not the expected file, so it was deleted"
[ -z "$(ls "$home/.auris/toolchains")" ] || fail "something of a wrong file is left"
export AURIS_TEST_VERSIONS=$work/versions.env
in_project old setup --yes >"$work/setup.log" 2>&1 || { cat "$work/setup.log"; fail "setup"; }
rm -r "${archives:?}"
name=auris-esp32-$XTENSA_VERSION-gcc-$XTENSA_GCC_VERSION
own=$home/.auris/toolchains/${name#auris-}
[ "$(cd "$home/.rustup/toolchains/$name" && pwd -P)" = "$own" ] || fail "the name does not lead to $own"
project new
grep -qx "channel = \"$name\"" "$work/new/rust-toolchain.toml" || fail "auris new names another compiler"
for one in new old; do build $one; same $one; done
[ "$(state "$esp")" = "$before" ] || fail "esp was changed"

echo "3. Two projects with two versions, one after the other"
project two
channel two auris-esp32-1.99.0.0-gcc-15.2.0_1
for _ in 1 2; do
  build two
  says two "1.99.0.0 with GCC 15.2.0_1"
  build new
  same new
done
if grep -q "1.99.0.0" "$work/new.log"; then fail "new took the version of the other project"; fi

echo "4. Cargo without auris, with only rustup and the system in PATH"
(cd "$work/new" && clean cargo build --locked --release >"$work/cargo.log" 2>&1) || { cat "$work/cargo.log"; fail "plain Cargo"; }
[ "$(cd "$work/new" && clean rustup show active-toolchain | cut -d' ' -f1)" = "$name" ] || fail "rustup takes another one"

echo "5. The scripts of this repository, beside a foreign export-esp.sh"
found=$(clean bash -c '. scripts/env.sh; check_esp; echo "$ESP $(command -v xtensa-esp32-elf-gcc)"')
[ "$found" = "$name $home/.rustup/toolchains/$name/xtensa-esp-elf/esp-$XTENSA_GCC_VERSION/xtensa-esp-elf/bin/xtensa-esp32-elf-gcc" ] ||
  fail "the scripts take $found"

echo "6. A finished compiler in another folder, with a space in its name"
moved="$work/my tools/compiler"
mkdir "$work/my tools"
clone "$own" "$moved"
# The first one must not help.
mv "$own" "$own.away"
in_project new tools use "esp32-compiler@$moved" >"$work/use.log" 2>&1 || { cat "$work/use.log"; fail "tools use"; }
forget new
build new
same new
says new "set on this computer for this project"
# Cargo itself shows where it compiles Rust's library. Nothing that Auris says or writes has the path.
grep -v '^ *Compiling ' "$work/new.log" >"$work/said"
if grep -rlaF "$moved" "$work/said" "$work"/new/target/auris/*.{json,bin,txt}; then fail "the path is in the output"; fi
forget new
(cd "$work/new" && clean cargo build --locked --release >"$work/cargo.log" 2>&1) || { cat "$work/cargo.log"; fail "plain Cargo with a path"; }
mv "$own.away" "$own"
in_project new tools use esp32-compiler --reset >/dev/null

echo "7. Only the GCC changes, and there is C code. The next build without cleaning is like a clean one"
project with_c
mkdir -p "$work/part/src"
printf '[package]\nname = "part"\nversion = "1.0.0"\nedition = "2024"\n[package.metadata.auris]\nschema = 1\nkind = "library"\nc_code = true\n[build-dependencies]\nauris-c = { path = "%s/tools/c" }\n' "$repo" >"$work/part/Cargo.toml"
echo 'fn main() { auris_c::compile(&["src/part.c"], &[]); }' >"$work/part/build.rs"
echo 'int part(int n) { int all = 0; for (int i = 0; i < n; i++) all += i * i ^ n; return all; }' >"$work/part/src/part.c"
printf '#![no_std]\nunsafe extern "C" { safe fn part(n: i32) -> i32; }\npub fn go(n: i32) -> i32 { part(n) }\n' >"$work/part/src/lib.rs"
PART=$work/part perl -pi -e 's|^(auris = .*)|$1\npart = { path = "$ENV{PART}" }|' "$work/with_c/Cargo.toml"
echo '#[used] static PART: fn(i32) -> i32 = part::go;' >>"$work/with_c/src/main.rs"
changing=$home/.rustup/toolchains/changing
other "$changing" 1.98.0.0 15.2.0_1
in_project with_c tools use esp32-compiler@changing >"$work/use.log" 2>&1 || { cat "$work/use.log"; fail "tools use"; }
build with_c
says with_c "GCC 15.2.0_1"
images with_c >"$work/first"
gcc=$changing/xtensa-esp-elf/esp-15.2.0_1/xtensa-esp-elf/bin/xtensa-esp32-elf-gcc
mv "$changing/xtensa-esp-elf/esp-15.2.0_1" "$changing/xtensa-esp-elf/esp-15.3.0_1"
call_itself "${gcc/15.2.0_1/15.3.0_1}" "$XTENSA_GCC_VERSION" 15.3.0_1 -O0
build with_c
says with_c "GCC 15.3.0_1"
images with_c >"$work/second"
if cmp -s "$work/first" "$work/second"; then fail "the C code of the first GCC is still in the image"; fi
forget with_c
build with_c
images with_c | diff "$work/second" - || fail "a clean build gives another image"
echo "   the same image"
# A report compiles into the same target folder as a build. After one with another GCC, the old one is back,
# with its file as it was, and the next build must not take what that other one has made.
gcc=${gcc/15.2.0_1/15.3.0_1}
mv "$gcc" "$work/gcc-as-before"
call_itself "$gcc" "$XTENSA_GCC_VERSION" 15.3.0_1
in_project with_c inspect memory >"$work/report.log" 2>&1 || { cat "$work/report.log"; fail "inspect memory"; }
mv -f "$work/gcc-as-before" "$gcc"
build with_c
images with_c | diff "$work/second" - || fail "after a report with another GCC, its C code is in the image"
echo "   the same image after a report with another GCC"

echo "8. Uninstalling takes away what is from Auris, and nothing else"
in_project new tools use "esp32-compiler@$XTENSA_VERSION" >/dev/null 2>&1
(cd "$work/two" && clean rustup override set esp >/dev/null 2>&1)
# A folder with a short path, which rustup fills with spaces. This only notes it in its own settings.
clean rustup override set "$name" --path /usr >/dev/null 2>&1
clean rustup override list >"$work/overrides"
grep -qF "$name" "$work/overrides" || fail "rustup does not follow the choice"
clean sh scripts/install.sh --uninstall >"$work/uninstall.log" 2>&1 || { cat "$work/uninstall.log"; fail "uninstall"; }
[ ! -e "$home/.auris" ] || { find "$home/.auris" -maxdepth 2; fail "something of Auris is left"; }
if ls "$home/.rustup/toolchains" | grep ^auris-; then fail "a name in rustup is left"; fi
clean rustup override list >"$work/overrides"
if cut -f 2 "$work/overrides" | grep ^auris-; then fail "an override is left"; fi
[ "$(grep -cE '(esp|changing) *$' "$work/overrides")" = 2 ] || { cat "$work/overrides"; fail "an override of somebody else is gone"; }
[ "$(state "$esp")" = "$before" ] || fail "esp was changed"
echo "   every file of esp is as it was"
rm -rf "${work:?}"
echo "ok    several versions side by side"
