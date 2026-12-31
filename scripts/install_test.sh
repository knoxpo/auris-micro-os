#!/bin/bash
# Tests install.sh with a stand-in for the `auris` command, empty home folders and a server on this
# computer. Uses no network, and never the real home folder.
set -euo pipefail
cd "$(dirname "$0")"
script=$PWD/install.sh
python=$(command -v /usr/bin/python3 || command -v python3)
root=$(mktemp -d)
root=$(cd "$root" && pwd -P)
server=
stop() {
  if [ -n "$server" ]; then kill "$server" && wait "$server" 2>/dev/null || true; fi
  rm -rf "${root:?}"
}
trap stop EXIT
name=preparing


fail() {
  echo "FAILED ($name): $*"
  exit 1
}

case $(uname -s)-$(uname -m) in
  Darwin-*) triple=aarch64-apple-darwin login_file=.bash_profile ;;
  Linux-x86_64) triple=x86_64-unknown-linux-musl login_file=.bashrc ;;
  Linux-aarch64) triple=aarch64-unknown-linux-musl login_file=.bashrc ;;
  *) echo "cannot test on this system"; exit 1 ;;
esac

# The files of a release, laid out as on GitHub. Usage: release <version> [version it reports]
export COPYFILE_DISABLE=1
site=$root/site
release() {
  local folder=$site/download/v$1
  mkdir -p "$folder"
  cat >"$folder/auris" <<END
#!/bin/sh
case \$1 in
  --version) echo "auris ${2:-$1}" ;;
  # Only bash and zsh can read the second line.
  completion) printf '%s\n' "# completion of $1 for \$2" 'words=(one two)' ;;
esac
END
  chmod +x "$folder/auris"
  pack "$1" "$folder" auris
}
# Usage: pack <version> <folder> <member>...
pack() {
  local file=auris-$1-$triple.tar.gz
  (cd "$2" && tar -czPf "$file" "${@:3}" && echo "$(shasum -a 256 <"$file" | cut -d ' ' -f 1)  $file" >SHA256SUMS)
}
release 0.1.0
release 0.2.0
release 0.3.0 0.2.9
release 0.4.0
release 0.8.0-preview.1
release 0.8.0-preview.12
mkdir -p "$site/latest"
ln -s ../download/v0.2.0 "$site/latest/download"
# The same, but with a preview as the latest release.
mkdir -p "$site/unmarked/latest"
ln -s ../../download/v0.8.0-preview.12 "$site/unmarked/latest/download"
ln -s ../download "$site/unmarked/download"
echo "0000000000000000000000000000000000000000000000000000000000000000  auris-0.4.0-$triple.tar.gz" \
  >"$site/download/v0.4.0/SHA256SUMS"
# Archives that hold something else: a link, a hard link, a folder, and a path outside.
touch "$root/outside"
for bad in 0.5.0 0.5.1 0.5.2 0.5.3; do mkdir "$site/download/v$bad"; done
ln -s "$root/outside" "$site/download/v0.5.0/auris"
pack 0.5.0 "$site/download/v0.5.0" auris
"$python" -I - "$site/download/v0.5.1/auris-0.5.1-$triple.tar.gz" "$root/outside" <<'END'
import sys, tarfile
with tarfile.open(sys.argv[1], "w:gz") as tar:
    link = tarfile.TarInfo("auris")
    link.type, link.linkname = tarfile.LNKTYPE, sys.argv[2]
    tar.addfile(link)
END
(cd "$site/download/v0.5.1" && echo "$(shasum -a 256 <auris-* | cut -d ' ' -f 1)  $(ls auris-*)" >SHA256SUMS)
mkdir "$site/download/v0.5.2/auris"
cp "$site/download/v0.1.0/auris" "$site/download/v0.5.2/auris/auris"
pack 0.5.2 "$site/download/v0.5.2" auris/auris
cp "$site/download/v0.1.0/auris" "$site/download/escaped"
pack 0.5.3 "$site/download/v0.5.3" ../escaped
rm "$site/download/escaped"
# A release whose archive is gone.
release 0.6.0
rm "$site/download/v0.6.0/"auris-*
# Its list names another version, or a path.
release 0.7.0
sed 's/auris-0.7.0/auris-0.7.1/' "$site/download/v0.7.0/SHA256SUMS" >"$root/sums"
cp "$root/sums" "$site/download/v0.7.0/SHA256SUMS"
release 0.8.0
sed 's/  auris/  ..\/auris/' "$site/download/v0.8.0/SHA256SUMS" >"$root/sums"
cp "$root/sums" "$site/download/v0.8.0/SHA256SUMS"

# The tests run side by side, so many ask at once.
cat >"$root/server.py" <<'END'
import functools, http.server, sys
http.server.ThreadingHTTPServer.request_queue_size = 128
files = functools.partial(http.server.SimpleHTTPRequestHandler, directory=sys.argv[1])
server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), files)
print("port", server.server_port, flush=True)
server.serve_forever()
END
# Made first: the loop below may read it before the server's shell has opened it.
: >"$root/server.log"
"$python" -I "$root/server.py" "$site" >"$root/server.log" 2>&1 &
server=$!
for _ in $(seq 200); do
  port=$(sed -n 's/^port //p' "$root/server.log")
  [ -z "$port" ] || break
  sleep 0.05
done
[ -n "$port" ] || { cat "$root/server.log"; exit 1; }

# Programs that stand in for others. `github` sends the addresses on GitHub to the server here.
real_curl=$(command -v curl)
mkdir "$root/github" "$root/empty" "$root/wget" "$root/tools"
cat >"$root/github/curl" <<END
#!/bin/bash
args=()
for arg in "\$@"; do
  arg=\${arg/#https:\/\/github.com\/knoxpo\/auris-micro-os\/releases/http:\/\/127.0.0.1:\${TEST_PORT:-$port}\${TEST_SITE:-}}
  [ "\$arg" != =https ] || arg==http
  args+=("\$arg")
done
exec "$real_curl" "\${args[@]}"
END
# As GNU wget reports it. The real one is not on every Mac.
cat >"$root/wget/wget" <<END
#!/bin/bash
code=\$("$real_curl" -sL -w '%{http_code}' -o "\$2" "\$3") && [ "\$code" = 200 ] && exit
echo "HTTP request sent, awaiting response... \$code Not Found" >&2
exit 8
END
# All that the script needs, but nothing that can load a file.
for tool in sh uname sysctl sed grep cut tar gzip mktemp cp mv rm rmdir mkdir chmod cat tail head awk id shasum sha256sum; do
  path=$(command -v "$tool") || continue
  ln -s "$path" "$root/tools/$tool"
done
chmod +x "$root"/*/curl "$root"/*/wget 2>/dev/null || true

# Usage: system <uname -s> <uname -m> [Rosetta: 1]. Makes a folder with a stand-in uname.
system() {
  local folder=$root/$1-$2-${3:-0}
  mkdir "$folder"
  printf '#!/bin/sh\n[ "$1" = -s ] && echo "%s" || echo "%s"\n' "$1" "$2" >"$folder/uname"
  printf '#!/bin/sh\necho %s\n' "${3:-0}" >"$folder/sysctl"
  chmod +x "$folder"/*
}
system Darwin x86_64
system Darwin x86_64 1
system Linux x86_64
system Linux riscv64
system FreeBSD amd64
system MINGW64_NT x86_64

# Runs the script without a terminal, or answers its question in a pseudo terminal.
# Usage: run.py <answer, or - for no terminal> <command>...
cat >"$root/run.py" <<'END'
import os, pty, select, signal, sys, time
answer, command = sys.argv[1], sys.argv[2:]
# Bash starts its background jobs with Ctrl-C ignored.
signal.signal(signal.SIGINT, signal.SIG_DFL)
if answer == "-":
    os.setsid()
    os.execvp(command[0], command)
pid, terminal = pty.fork()
if pid == 0:
    os.execvp(command[0], command)
out, sent, end = b"", False, time.time() + 20
while time.time() < end:
    if not select.select([terminal], [], [], 0.1)[0]:
        continue
    try:
        data = os.read(terminal, 4096)
    except OSError:
        break
    if not data:
        break
    out += data
    if b"[Y/n]" in out and not sent:
        os.write(terminal, answer.encode().decode("unicode_escape").encode())
        sent = True
else:
    os.kill(pid, 9)
sys.stdout.write(out.decode().replace("\r\n", "\n"))
status = os.waitpid(pid, 0)[1]
sys.exit(os.WEXITSTATUS(status) if os.WIFEXITED(status) else 128 + os.WTERMSIG(status))
END

# A new, empty home folder with a space and a quote in its name.
fresh() {
  home="$work/$1 it's"
  mkdir "$home"
  folder=$home/.auris
  login=/bin/zsh version=0.1.0 tools='' answer=- more=()
}
# Runs the script and keeps what it says in $out. Usage: install <exit code> [option]...
install() {
  local code=0
  out=$(env -i HOME="$home" PATH="${tools:+$tools:}/usr/bin:/bin:/usr/sbin:/sbin" SHELL="$login" TMPDIR="$work" \
    ${version:+AURIS_VERSION="$version" AURIS_BASE_URL="http://127.0.0.1:$port/download/v$version"} \
    ${more[@]+"${more[@]}"} \
    "$python" -I "$root/run.py" "$answer" "${shell[@]}" "$script" "${@:2}" 2>&1) || code=$?
  [ "$code" -eq "$1" ] || { echo "$out"; fail "exit code $code instead of $1"; }
  # Nothing may stay behind in the temporary folder.
  [ -z "$(find "$work" -maxdepth 1 -name 'auris-install.*')" ] || fail "it left a temporary folder"
}
says() { grep -qF -- "$1" <<<"$out" || { echo "$out"; fail "it does not say: $1"; }; }
silent() { ! grep -qF -- "$1" <<<"$out" || { echo "$out"; fail "it says: $1"; }; }
holds() { [ "$("$folder/bin/auris" --version)" = "auris $1" ] || fail "not version $1"; }
empty() { [ -z "$(ls -A "$home")" ] || { ls -A "$home"; fail "the home folder is not empty"; }; }
lines() { [ "$(grep -c 'added by the Auris installer$' "$1")" -eq "$2" ] || { cat "$1"; fail "not $2 lines"; }; }

# Without a terminal it changes no file of the shell, and prints the line.
test_plain() {
  fresh plain
  install 0
  holds 0.1.0
  says "Installed auris 0.1.0"
  says "file: $home/.zshrc"
  says "Your files were not changed"
  says "/.auris/bin/auris' setup"
  [ ! -e "$home/.zshrc" ] || fail "it wrote .zshrc"
  # The same again, then an update, which also brings the completion up to date.
  install 0
  version=0.2.0
  install 0 --no-modify-path
  says "Updated auris 0.1.0 to 0.2.0"
  grep -q "completion of 0.2.0 for zsh" "$folder/shell.zsh" || fail "old completion"

  # Everything that goes wrong leaves the old command.
  damaged() {
    version=$1
    install 1
    says "$2"
    [ ! -e "$home/.auris" ] || holds 0.2.0
  }
  for start in installed nothing; do
    damaged 0.3.0 "is not version 0.3.0"
    damaged 0.4.0 "its checksum is wrong"
    for bad in 0.5.0 0.5.1 0.5.2 0.5.3; do damaged "$bad" "does not hold a plain file"; done
    damaged 0.6.0 "although its list names it"
    damaged 0.7.0 "has a file for version 0.7.1"
    damaged 0.8.0 "has no file for $triple"
    damaged 0.9.0 "there is no release 0.9.0 of Auris"
    for bad in ../0.1.0 0.1 0.01.0 0.1.0-preview 0.1.0-preview.0 0.1.0-preview.01 0.1.0-preview.1.2 0.1.0-Preview.1 \
      0.1.0-rc.1 0.1.0preview.1 0.1.0-preview.1/..; do damaged "$bad" "is not a version"; done
    [ "$(ls -A "$folder/bin" 2>/dev/null)" = "$([ $start = nothing ] || echo auris)" ] || fail "leftovers"
    [ $start = nothing ] || fresh broken
  done
  empty
  [ ! -s "$root/outside" ] && [ ! -e "$site/download/escaped" ] || fail "it wrote outside"
}

# The latest release, from GitHub's addresses. The archive comes from that exact version.
test_latest() {
  fresh latest
  version='' tools=$root/github
  install 0
  holds 0.2.0
  install 0 --version v0.1.0
  holds 0.1.0
  install 1 --version 0.9.0
  says "there is no release 0.9.0"
  grep -q '"GET /download/v0.2.0/auris-' "$root/server.log" || fail "the archive came from 'latest'"
}

# A preview comes only from its own script, or by its version. The script here is as release.py makes it.
test_preview() {
  fresh preview
  version='' tools=$root/github
  sed 's/^preview=$/preview=0.8.0-preview.1/' "$script" >"$work/preview.sh"
  local normal=$script
  script=$work/preview.sh
  install 0
  holds 0.8.0-preview.1
  # A named version still wins.
  install 0 --version v0.8.0-preview.12
  holds 0.8.0-preview.12
  says "Updated auris 0.8.0-preview.1 to 0.8.0-preview.12"
  # The normal script brings the latest release, also over a preview, and names one that is asked for.
  script=$normal
  install 0
  holds 0.2.0
  install 0 --version 0.8.0-preview.1
  holds 0.8.0-preview.1
  more=(TEST_SITE=/none)
  install 1
  holds 0.8.0-preview.1
  # A preview that GitHub calls the latest release by mistake.
  more=(TEST_SITE=/unmarked)
  install 1
  says "the latest release is a preview"
  holds 0.8.0-preview.1
  install 0 --version 0.8.0-preview.12
  holds 0.8.0-preview.12
}

# No release, no server, no curl, and wget in its place.
test_nothing() {
  fresh nothing
  version='' tools=$root/github more=(TEST_SITE=/none)
  install 1
  says "Auris has no normal release yet"
  more=(TEST_PORT=9)
  install 1
  says "could not load https://github.com"
  silent "no normal release"
  version=0.1.0 more=(PATH="$root/tools")
  install 1
  says "curl or wget is needed"
  empty
  more=(PATH="$root/wget:$root/tools:/nowhere")
  ln -sf /bin/bash "$root/wget/bash"
  install 0
  holds 0.1.0
  version=0.9.0
  install 1
  says "there is no release 0.9.0"
}

# Systems without an Auris.
test_systems() {
  fresh systems
  tools=$root/Darwin-x86_64-0
  install 1
  says "Espressif has no ESP32 compiler"
  tools=$root/Linux-riscv64-0
  install 1
  says "no auris for Linux on riscv64"
  tools=$root/FreeBSD-amd64-0
  install 1
  says "no auris for FreeBSD"
  tools=$root/MINGW64_NT-x86_64-0
  install 1
  says "install.ps1 | iex"
  # Another system than this one has another file. Under Rosetta, a Mac says that it is an Intel Mac.
  if [ "$triple" = aarch64-apple-darwin ]; then
    tools=$root/Linux-x86_64-0
    install 1
    says "no file for x86_64-unknown-linux-musl"
    empty
    tools=$root/Darwin-x86_64-1
    install 0
    holds 0.1.0
  fi
}

# zsh, with a linked .zshrc whose last line has no end.
test_zsh() {
  fresh zsh
  mkdir "$home/dotfiles"
  printf 'mine=1' >"$home/dotfiles/zshrc"
  ln -s dotfiles/zshrc "$home/.zshrc"
  install 0 --modify-path
  says "Added."
  says "in a new terminal"
  install 0 --modify-path
  says "are set up in"
  [ -L "$home/.zshrc" ] || fail ".zshrc is no link any more"
  lines "$home/.zshrc" 1
  if command -v zsh >/dev/null; then
    found=$(env -i HOME="$home" PATH=/usr/bin:/bin zsh -c '. "$HOME/.zshrc"; . "$HOME/.zshrc"; echo "$mine $PATH"')
    [ "$found" = "1 $folder/bin:/usr/bin:/bin" ] || fail "zsh has: $found"
  fi
  # Uninstall leaves the files of others.
  mkdir -p "$folder/tools/espup-1" "$folder/tools/espflash-1" "$folder/tools/.download-1" "$folder/tools/cli"
  touch "$folder/tools/cli/mine" "$folder/export-esp.sh" "$folder/mine" "$folder/bin/mine" "$folder/shell.mine"
  touch "$folder/tools.toml" "$folder/tools.lock"
  # Compilers: two of Auris, one without its mark, and those of others in rustup.
  local in_rustup=$home/.rustup/toolchains place
  mkdir -p "$folder/toolchains/one" "$folder/toolchains/two" "$folder/toolchains/foreign" "$folder/toolchains/.download-1"
  touch "$folder/toolchains/one/auris-tool.toml" "$folder/toolchains/two/auris-tool.toml"
  mkdir -p "$in_rustup/esp" "$in_rustup/auris-esp32-folder" "$home/elsewhere"
  touch "$in_rustup/esp/mine" "$in_rustup/auris-esp32-folder/mine" "$home/elsewhere/mine"
  ln -s "$folder/toolchains/one" "$in_rustup/auris-esp32-1"
  ln -s "$in_rustup/esp" "$in_rustup/auris-esp32-2"
  ln -s "$home/elsewhere" "$in_rustup/auris-esp32-foreign"
  ln -s "$home/elsewhere" "$in_rustup/auris-path-1"
  # Those of another AURIS_HOME, which this one does not list.
  ln -s "$in_rustup/esp" "$in_rustup/auris-esp32-other"
  ln -s "$home/elsewhere" "$in_rustup/auris-path-other"
  printf '%s\n' auris-esp32-2 auris-path-1 auris-esp32-foreign >"$folder/rustup-names"
  # An espflash that somebody else has put there.
  mkdir -p "$folder/tools/espflash-2"
  touch "$folder/tools/espflash-2/espflash" "$folder/tools/espflash-2/notes"
  # rustup is only where `auris setup` puts it. It fills the folder with spaces.
  mkdir -p "$home/.cargo/bin"
  cat >"$home/.cargo/bin/rustup" <<'END'
#!/bin/sh
case "$1 $2" in
  'override list') printf '%-40s\t%-20s\n' /a auris-esp32-1 '/b (not a directory)' auris-esp32-2 /c esp ;;
  'override unset') echo "[$4]" >>"$HOME/unset" ;;
esac
END
  chmod +x "$home/.cargo/bin/rustup"
  install 0 --uninstall
  says "Removed the name auris-esp32-1 from rustup"
  says "espflash-2 stays"
  [ "$(paste -sd ' ' "$home/unset")" = "[/a] [/b]" ] || fail "wrong overrides unset: $(cat "$home/unset")"
  rm -r "$home/.cargo" "$home/unset"
  [ -f "$folder/tools/espflash-2/notes" ] || fail "an espflash of somebody else is gone"
  rm -r "$folder/tools/espflash-2"
  rm "$in_rustup/auris-esp32-other" "$in_rustup/auris-path-other" || fail "a name of another AURIS_HOME is gone"
  [ "$(ls "$in_rustup" | paste -sd ' ' -)" = "auris-esp32-folder auris-esp32-foreign esp" ] || fail "wrong toolchains left"
  [ "$(ls -A "$folder/toolchains")" = foreign ] || fail "wrong compilers left"
  for place in "$in_rustup/esp" "$in_rustup/auris-esp32-folder" "$home/elsewhere"; do
    [ -f "$place/mine" ] || fail "$place of somebody else is not as it was"
  done
  rmdir "$folder/toolchains/foreign" "$folder/toolchains"
  says "rustup toolchain uninstall esp"
  says "holds other files"
  [ "$(cat "$home/.zshrc")" = mine=1 ] && [ -L "$home/.zshrc" ] || fail "wrong .zshrc"
  [ "$(cd "$folder" && find . -type f | sort | tr '\n' ' ')" = "./bin/mine ./mine ./shell.mine ./tools/cli/mine " ] || fail "wrong files left"
  [ "$(ls -A "$folder/tools")" = cli ] || fail "tools of auris are left"
  install 0 --uninstall
}

# Its own folder for zsh, and one for Auris.
test_folders() {
  fresh folders
  mkdir "$home/zsh"
  folder="$home/my auris"
  more=(ZDOTDIR="$home/zsh" AURIS_HOME="$folder/")
  install 0 --modify-path
  holds 0.1.0
  says "Keep AURIS_HOME set"
  lines "$home/zsh/.zshrc" 1
  install 0 --uninstall
  [ ! -e "$folder" ] && [ ! -s "$home/zsh/.zshrc" ] || fail "something is left"
  # AURIS_HOME as a link, and a name in rustup that leads to the real folder behind it.
  local in_rustup=$home/.rustup/toolchains
  mkdir -p "$home/disk/toolchains/one" "$in_rustup"
  touch "$home/disk/toolchains/one/auris-tool.toml"
  ln -s "$home/disk" "$home/linked"
  ln -s "$(cd "$home/disk/toolchains/one" && pwd -P)" "$in_rustup/auris-esp32-1"
  more=(AURIS_HOME="$home/linked")
  install 0 --uninstall
  [ ! -L "$in_rustup/auris-esp32-1" ] || fail "the name behind a linked AURIS_HOME is left"
  # A folder that never was one of Auris, such as a copy of the repository, keeps all it has.
  mkdir -p "$home/code/tools/cli" "$home/code/bin"
  touch "$home/code/tools/cli/main.rs" "$home/code/bin/mine"
  more=(AURIS_HOME="$home/code")
  install 0 --uninstall
  [ -e "$home/code/tools/cli/main.rs" ] && [ -e "$home/code/bin/mine" ] || fail "it removed foreign files"
  # Folders that are not only for Auris.
  ln -s "$home" "$work/link to home"
  for bad in "" / // "$home" "$home/" "$home/." "$work/link to home" "$home/a/.." auris "$home/a:b"; do
    more=(AURIS_HOME="$bad")
    install 1
    install 1 --uninstall
    says "AURIS_HOME"
  done
  [ -d "$home/zsh" ] || fail "it removed something else"
}

# bash. On a Mac a new .bash_profile would hide a .profile.
test_bash() {
  fresh bash
  login=/bin/bash
  install 0 --modify-path
  lines "$home/$login_file" 1
  found=$(env -i HOME="$home" PATH=/usr/bin:/bin /bin/bash -c '. "$HOME/$0"; echo "$PATH"' "$login_file")
  [ "$found" = "$folder/bin:/usr/bin:/bin" ] || fail "bash has: $found"
  install 0 --uninstall
  [ "$(ls -A "$home")" = "$login_file" ] && [ ! -s "$home/$login_file" ] || fail "something is left"
  if [ "$login_file" = .bash_profile ]; then
    rm "$home/.bash_profile"
    echo mine=1 >"$home/.profile"
    install 0 --modify-path
    [ ! -e "$home/.bash_profile" ] || fail "it hid .profile"
    lines "$home/.profile" 1
    # Other shells read this file too.
    found=$(env -i HOME="$home" PATH=/usr/bin:/bin "$(command -v dash || echo /bin/sh)" -c '. "$HOME/.profile"; echo "$PATH"')
    [ "$found" = "$folder/bin:/usr/bin:/bin" ] || fail "sh has: $found"
  fi
}

# fish has a file of its own. One from somebody else stays.
test_fish() {
  fresh fish
  login=/usr/local/bin/fish
  conf="$home/config/fish/conf.d/auris.fish"
  more=(XDG_CONFIG_HOME="$home/config")
  install 0
  [ ! -e "$conf" ] || fail "it wrote the fish file"
  install 0 --modify-path
  grep -q "completion of 0.1.0 for fish" "$conf" || fail "no completion"
  version=0.2.0
  install 0
  grep -q "completion of 0.2.0 for fish" "$conf" || fail "old completion"
  # Another folder does not take over the file of this one, whatever the shell.
  cp "$conf" "$work/conf"
  more+=(AURIS_HOME="$home/other")
  install 0 --modify-path
  says "not from this installation"
  login=/bin/zsh
  install 0 --no-modify-path
  install 0 --uninstall
  cmp "$conf" "$work/conf" || fail "it changed the fish file of another installation"
  login=/usr/local/bin/fish more=(XDG_CONFIG_HOME="$home/config")
  install 0 --uninstall
  [ ! -e "$conf" ] || fail "the fish file is left"
  echo mine >"$conf"
  install 0 --modify-path
  says "stays as it is"
  install 0 --uninstall
  [ "$(cat "$conf")" = mine ] || fail "it changed a file of somebody else"
}

# Any other shell only gets text.
test_other() {
  fresh other
  login=/bin/tcsh
  install 0 --modify-path
  says "In most shells: export PATH="
  [ "$(ls -A "$home")" = .auris ] || fail "it wrote more"
}

# The question in a terminal: no, Ctrl-C, end of input, Enter.
test_terminal() {
  fresh terminal
  for answer in 'n\n' '\x04'; do
    install 0
    says "Add it now?"
    says "Your files were not changed"
  done
  answer='\x03'
  install 130
  holds 0.1.0
  [ ! -e "$home/.zshrc" ] || fail "it wrote .zshrc"
  answer='\n'
  install 0
  says "Added."
  lines "$home/.zshrc" 1
  install 0
  silent "Add it now?"

  # Nobody is asked in an automatic run, or if what they would agree to goes to a file.
  fresh quiet
  answer='\n'
  for more in CI=true AURIS_NO_INPUT=1; do
    install 0
    says "line: "
    silent "Add it now?"
    [ ! -e "$home/.zshrc" ] || fail "it wrote .zshrc"
  done
  more=()
  local shell=(/bin/sh -c '"$@" >"$HOME/log"' - "${shell[@]}")
  install 0
  [ -z "$out" ] && grep -q "Your files were not changed" "$home/log" || fail "it asked: $out"
  shell=("${shell[@]:4}") more=(CI=false AURIS_NO_INPUT=0)
  install 0
  says "Added."
}

# Another auris in PATH. And one that is in PATH already is not asked about.
test_path() {
  fresh path
  mkdir "$work/npm"
  cp "$site/download/v0.1.0/auris" "$work/npm/auris"
  tools=$work/npm
  install 0
  says "another auris comes first in PATH: $work/npm/auris"
  # Both are in PATH, and the other one is first.
  tools=$work/npm:$folder/bin
  install 0
  says "It is the one that starts"
  says "/.auris/bin/auris' setup"
  silent "comes first."
  tools=$folder/bin answer='\n'
  install 0
  silent "Add it now?"
  silent "another auris"
  says "  auris setup"
  # A .zshrc that cannot be written does not stop the rest.
  answer=-
  mkdir "$home/.zshrc"
  install 0 --modify-path
  says "Could not write"
  holds 0.1.0

  # Wrong options.
  install 1 --nonsense
  says "there is no option --nonsense"
  install 1 --version
  install 0 --help
  says "--uninstall"
  more=(SUDO_USER=somebody PATH="$work/root:/usr/bin:/bin:/usr/sbin:/sbin")
  mkdir "$work/root"
  printf '#!/bin/sh\necho 0\n' >"$work/root/id"
  chmod +x "$work/root/id"
  install 1
  says "without sudo"
}

# Read from a pipe, as with curl. Half of it does nothing, wherever it was cut.
test_pipe() {
  fresh pipe
  local size
  size=$(wc -c <"$script")
  piped() {
    head -c "$1" "$script" | env -i HOME="$home" PATH=/usr/bin:/bin:/usr/sbin:/sbin SHELL=/bin/zsh TMPDIR="$work" \
      AURIS_VERSION=0.1.0 AURIS_BASE_URL="http://127.0.0.1:$port/download/v0.1.0" \
      "$python" -I "$root/run.py" - "${shell[@]}" -s -- --no-modify-path 2>&1
  }
  for cut in 5 2000 $((size / 2)) $((size - 40)) $((size - 6)) $((size - 5)) $((size - 4)) $((size - 3)); do
    piped "$cut" >/dev/null || true
    empty
  done
  out=$(piped "$size")
  says "Installed auris 0.1.0"
  holds 0.1.0
}

# Each test has its own folder, so they all run side by side.
tests=(plain latest preview nothing systems zsh folders bash fish other terminal path pipe)
pids=()
# Usage: suite <name> <shell>...
suite() {
  shell=("${@:2}")
  for test in "${tests[@]}"; do
    name="$1, $test"
    work=$root/work-$1/$test
    mkdir -p "$work"
    (cd "$work" && "test_$test") & pids+=($!)
  done
}
shells="sh, bash --posix"
suite sh /bin/sh
suite bash "$(command -v bash)" --posix
if [ -x /bin/dash ]; then
  shells="$shells, dash"
  suite dash /bin/dash
else
  echo "skip  install.sh with dash, which is not here"
fi
status=0
for pid in "${pids[@]}"; do wait "$pid" || status=1; done
[ $status -ne 0 ] || echo "ok    install.sh: ${#tests[@]} tests, each with $shells"
exit $status
