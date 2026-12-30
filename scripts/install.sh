#!/bin/sh
# Installs the `auris` command from a release on GitHub, for macOS and Linux:
#
#   curl -fsSL https://github.com/knoxpo/auris-micro-os/releases/latest/download/install.sh | sh
#   curl -fsSL <the same address> | sh -s -- --uninstall
#
# The script on the page of a preview installs that preview. See docs/install.md.
# Everything is in functions, and only the last line starts them. So half a download does nothing.
set -eu

releases=https://github.com/knoxpo/auris-micro-os/releases
mark='# added by the Auris installer'
# scripts/release.py writes the version here, only in the copy that belongs to a preview.
preview=

usage() {
  cat <<'END'
Installs the auris command, or updates it.

  --version <X.Y.Z>   this release instead of the latest one, or a preview such as 0.1.0-preview.1
  --modify-path       set up PATH and completion for your shell without asking
  --no-modify-path    do not touch the files of your shell
  --uninstall         remove the command and what `auris setup` put beside it
  --help              show this

AURIS_VERSION   the same as --version
AURIS_HOME      the folder for everything, by default ~/.auris. Keep it set if you change it
AURIS_NO_INPUT  if it is 1, never ask. CI=1 does the same
AURIS_BASE_URL  for tests: load the files of AURIS_VERSION from this address
END
}

say() { printf '%s\n' "$*"; }
fail() {
  printf 'auris install: %s\n' "$*" >&2
  exit 1
}
has() { command -v "$1" >/dev/null 2>&1; }

# As text that a shell reads back as one word.
quote() { printf "'%s'" "$(printf %s "$1" | sed "s/'/'\\\\''/g")"; }
fish_quote() { printf "'%s'" "$(printf %s "$1" | sed "s/[\\\\']/\\\\&/g")"; }

# Sets `home` to the folder for everything, and refuses one that is not only for Auris.
find_home() {
  [ -n "${HOME:-}" ] || fail "HOME is not set"
  home=${AURIS_HOME-$HOME/.auris}
  case $home in
    *:* | *'
'* | */../* | */..) fail "AURIS_HOME cannot have a colon, a line break or .. in it: $home" ;;
    /*) ;;
    *) fail "AURIS_HOME has to be a full path, not '$home'" ;;
  esac
  while [ "$home" != / ] && [ "${home%/}" != "$home" ]; do home=${home%/}; done
  # Compare the real places, because a link or a dot can hide them.
  real=$home
  if [ -d "$home" ]; then real=$(cd "$home" && pwd -P); fi
  if [ "$real" = / ] || [ "$real" = "$HOME" ] || [ "$real" = "$(cd "$HOME" && pwd -P)" ]; then
    fail "AURIS_HOME cannot be $home. It has to be a folder only for Auris"
  fi
}

# Sets `triple` to the name of this system in a release.
find_system() {
  system=$(uname -s)
  processor=$(uname -m)
  case $system in
    Darwin)
      # A shell under Rosetta says x86_64 on Apple silicon too.
      if [ "$processor" = x86_64 ] && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null)" = 1 ]; then
        processor=arm64
      fi
      case $processor in
        arm64 | aarch64) triple=aarch64-apple-darwin ;;
        *) fail "this is an Intel Mac. Espressif has no ESP32 compiler for it, so Auris cannot build programs here" ;;
      esac
      ;;
    Linux)
      case $processor in
        x86_64 | amd64) triple=x86_64-unknown-linux-musl ;;
        aarch64 | arm64) triple=aarch64-unknown-linux-musl ;;
        *) fail "there is no auris for Linux on $processor, only for x86_64 and aarch64" ;;
      esac
      ;;
    MINGW* | MSYS* | CYGWIN* | Windows*)
      fail "on Windows, use PowerShell: irm $releases/latest/download/install.ps1 | iex"
      ;;
    *) fail "there is no auris for $system, only for macOS, Linux and Windows" ;;
  esac
}

# Usage: load <address> <file> <what to say if the address does not exist>
load() {
  status=
  if has curl; then
    # A redirect must not lead away from https.
    case $1 in https:*) only='=https' ;; *) only='=http,https' ;; esac
    if status=$(curl -fsSL --proto "$only" --retry 3 --connect-timeout 30 -w '%{http_code}' \
      -o "$2" "$1" 2>"$work/error"); then return; fi
  else
    if LC_ALL=C wget -O "$2" "$1" 2>"$work/error"; then return; fi
    if grep -q ' 404[: ]' "$work/error"; then status=404; fi
  fi
  [ "$status" != 404 ] || fail "$3"
  fail "could not load $1. $(grep . "$work/error" | tail -n 1)"
}

checksum() {
  if has sha256sum; then sha256sum <"$1"; else shasum -a 256 <"$1"; fi | cut -d ' ' -f 1
}

# Prints the version that a program reports, or nothing.
version_of() { "$1" --version </dev/null 2>"$work/error" | sed -n '1s/^auris \([^ ]*\).*/\1/p'; }

# Loads the release and leaves the checked program in $work/auris. Sets `version`.
get_program() {
  if [ -n "${AURIS_BASE_URL:-}" ]; then
    [ -n "$version" ] || fail "AURIS_BASE_URL needs AURIS_VERSION too"
    list=$AURIS_BASE_URL
  elif [ -n "$version" ]; then
    list=$releases/download/v$version
  else
    list=$releases/latest/download
  fi
  missing="Auris has no normal release yet. The previews are on $releases"
  [ -z "$version" ] || missing="there is no release $version of Auris"
  load "$list/SHA256SUMS" "$work/SHA256SUMS" "$missing"

  # Only a plain name of the expected form, so nothing can land outside the temporary folder.
  number='[0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\(-preview\.[1-9][0-9]*\)\{0,1\}'
  entry=$(LC_ALL=C sed -n "s/^\([0-9a-f]\{64\}\)  auris-\($number\)-$triple\.tar\.gz\$/\1 \2/p" "$work/SHA256SUMS")
  case $entry in
    '') fail "this release has no file for $triple" ;;
    *'
'*) fail "SHA256SUMS names more than one file for $triple" ;;
  esac
  if [ -n "$version" ] && [ "${entry#* }" != "$version" ]; then
    fail "release $version has a file for version ${entry#* }"
  fi
  # GitHub calls no preview the latest release, unless somebody forgot to mark it as one.
  case $version,$entry in
    ,*-preview.*) fail "the latest release is a preview. To get it, ask for it: --version ${entry#* }" ;;
  esac
  version=${entry#* }
  archive=auris-$version-$triple.tar.gz

  # From exactly this version, because a new release may have come since the list was loaded.
  files=${AURIS_BASE_URL:-$releases/download/v$version}
  say "Loading auris $version for $triple"
  load "$files/$archive" "$work/$archive" "release $version has no file $archive, although its list names it"
  if [ "$(checksum "$work/$archive")" != "${entry%% *}" ]; then
    fail "$archive is damaged: its checksum is wrong. Nothing was changed. Try again"
  fi

  # One plain file called `auris`. Anything else in the archive is not unpacked.
  if [ "$(tar -tzf "$work/$archive" auris 2>/dev/null)" != auris ] ||
    [ "$(LC_ALL=C tar -tvzf "$work/$archive" auris 2>/dev/null | cut -c 1)" != - ]; then
    fail "$archive does not hold a plain file called auris. Nothing was changed"
  fi
  tar -xzf "$work/$archive" -C "$work" auris || fail "could not unpack $archive"
}

install_program() {
  [ ! -d "$home/bin/auris" ] || fail "$home/bin/auris is a folder"
  old=
  if [ -f "$home/bin/auris" ]; then old=$(version_of "$home/bin/auris") || old=; fi
  [ -d "$home" ] || created=$home
  mkdir -p "$home/bin" || fail "could not create $home/bin"
  # The old command stays until the new one has run, in the folder where it will be.
  new=$home/bin/.auris-new-$$
  { cp "$work/auris" "$new" && chmod 755 "$new"; } || fail "could not write to $home/bin"
  if [ "$(version_of "$new")" != "$version" ]; then
    cat "$work/error" >&2
    fail "the new auris does not run here, or is not version $version. Nothing was changed"
  fi
  mv -f "$new" "$home/bin/auris" || fail "could not replace $home/bin/auris"
  new=
  created=
  if [ -n "$old" ] && [ "$old" != "$version" ]; then
    say "Updated auris $old to $version in $home/bin"
  else
    say "Installed auris $version in $home/bin"
  fi
}

# Prints the completion script for a shell. Without one, PATH still works.
completion() {
  if "$home/bin/auris" completion "$1" </dev/null >"$work/completion" 2>/dev/null; then
    cat "$work/completion"
  fi
}

# Writes $home/shell.zsh or shell.bash. The file of the shell only gets one line that loads it.
write_shell_file() {
  bin=$(quote "$home/bin")
  {
    say '# Written by the Auris installer. The next update writes it again.'
    say 'case ":$PATH:" in'
    say "  *:$bin:*) ;;"
    say "  *) export PATH=$bin:\"\$PATH\" ;;"
    say 'esac'
    # Other shells read ~/.profile too.
    if [ "$1" = bash ]; then say '[ -n "${BASH_VERSION:-}" ] || return 0'; fi
    completion "$1"
  } >"$work/shell"
  cp "$work/shell" "$home/shell.$1" || fail "could not write $home/shell.$1"
}

write_fish_file() {
  bin=$(fish_quote "$home/bin")
  {
    say "$mark. The next update writes it again."
    say "contains -- $bin \$PATH; or set -gx PATH $bin \$PATH"
    completion fish
  } >"$work/shell"
  mkdir -p "${fish_file%/*}" && cp "$work/shell" "$fish_file"
}
# Whether this installer wrote it, for this folder and not for another AURIS_HOME.
is_our_fish_file() {
  head -n 1 "$fish_file" 2>/dev/null | grep -qF "$mark" &&
    grep -qF -- "contains -- $(fish_quote "$home/bin") " "$fish_file"
}

shell_line() {
  loaded=$(quote "$home/shell.$1")
  say "if [ -f $loaded ]; then . $loaded; fi $mark"
}
has_line() { LC_ALL=C grep -qxF -- "$2" "$1" 2>/dev/null; }

# Adds to the end of the same file, so that a linked file stays a link.
add_line() {
  if [ -s "$1" ] && [ -n "$(tail -c 1 "$1")" ]; then printf '\n' >>"$1" || return; fi
  printf '%s\n' "$2" >>"$1"
}

# Whether somebody is there to answer. The file and the line they agree to are on the normal output,
# so that has to be a terminal too. The variables mean the same as for `auris`.
can_ask() {
  for value in "${CI:-}" "${AURIS_NO_INPUT:-}"; do
    case $value in '' | 0 | false) ;; *) return 1 ;; esac
  done
  [ -t 1 ] && (: </dev/tty >/dev/tty) 2>/dev/null
}

# Asks on the terminal, because the normal input is this script. Enter means yes.
ask() {
  printf '%s [Y/n] ' "$1" >/dev/tty
  read -r answer </dev/tty || answer=no
  case $answer in '' | [yY] | [yY][eE][sS]) return 0 ;; *) return 1 ;; esac
}

# Makes a new terminal find the command. Sets `ready` if it will.
set_path() {
  ready=
  in_path=
  case ":$PATH:" in *":$home/bin:"*) in_path=1 ;; esac
  shell=${SHELL:-}
  shell=${shell##*/}
  # An update also brings the completion of the other shells up to date.
  for name in zsh bash; do
    if [ "$shell" = "$name" ] || [ -f "$home/shell.$name" ]; then write_shell_file "$name"; fi
  done
  if is_our_fish_file; then write_fish_file || say "Could not write $fish_file"; fi

  case $shell in
    zsh) file=${ZDOTDIR:-$HOME}/.zshrc ;;
    bash)
      file=$HOME/.bashrc
      if [ "$system" = Darwin ]; then
        # A login shell reads only the first of these. A new .bash_profile would hide the others.
        file=$HOME/.bash_profile
        for name in .profile .bash_login .bash_profile; do
          if [ -e "$HOME/$name" ]; then file=$HOME/$name; fi
        done
      fi
      ;;
    fish)
      file=$fish_file
      if is_our_fish_file; then ready=1; fi
      ;;
    *)
      [ -z "$in_path" ] || return 0
      say ""
      say "To start it as \`auris\`, add this folder to PATH: $home/bin"
      say "In most shells: export PATH=$(quote "$home/bin"):\"\$PATH\""
      return
      ;;
  esac
  if [ "$shell" = fish ]; then
    line="set -gx PATH $(fish_quote "$home/bin") \$PATH"
  else
    line=$(shell_line "$shell")
    if has_line "$file" "$line"; then ready=1; fi
  fi
  if [ -n "$ready" ]; then
    say "PATH and completion are set up in $file"
    return
  fi

  say ""
  say "This line sets up PATH and completion for new terminals:"
  say "  file: $file"
  say "  line: $line"
  if [ "$shell" = fish ] && [ -e "$file" ]; then
    say "That file is not from this installation, so it stays as it is. Add the line yourself."
    return
  fi
  if [ -z "$modify" ] && [ -z "$in_path" ] && can_ask; then
    if ask "Add it now?"; then modify=yes; fi
  fi
  if [ "$modify" != yes ]; then
    say "Your files were not changed. You can add the line yourself."
    return
  fi
  if [ "$shell" = fish ]; then write_fish_file; else add_line "$file" "$line"; fi 2>"$work/error" || {
    cat "$work/error" >&2
    say "Could not write $file. Add the line yourself."
    return
  }
  ready=1
  say "Added."
}

next_steps() {
  other=$(command -v auris || true)
  if [ -n "$other" ] && [ "$other" != "$home/bin/auris" ]; then
    say ""
    say "Note: another auris comes first in PATH: $other"
    if [ -n "$in_path" ]; then
      say "It is the one that starts. Remove it, or put $home/bin before it in PATH."
      # So the next steps need the whole path.
      in_path=
      ready=
    elif [ -n "$ready" ]; then
      say "In a new terminal, the one in $home/bin comes first."
    fi
  fi
  if [ -n "${AURIS_HOME:-}" ]; then
    say ""
    say "Keep AURIS_HOME set to $home. \`auris setup\`, updates and --uninstall need it."
  fi
  command=auris
  say ""
  if [ -n "$in_path" ]; then
    say "Next:"
  elif [ -n "$ready" ]; then
    say "Next, in a new terminal:"
  else
    command=$(quote "$home/bin/auris")
    say "Next:"
  fi
  say "  $command setup   get the compiler and tools for the ESP32"
  say "  $command new     create a project"
}

# Takes our line out of a file, and leaves the rest and a link as they are.
remove_line() {
  has_line "$1" "$2" || return 0
  LINE=$2 LC_ALL=C awk '$0 != ENVIRON["LINE"]' "$1" >"$work/rest" || fail "could not read $1"
  if ! cat "$work/rest" >"$1"; then
    kept=$work
    work=
    fail "could not write $1. What it should hold is in $kept/rest"
  fi
  say "Removed the line from $1"
}

# The compilers that `auris setup` installed, and their names in rustup. A folder counts only with the
# mark of Auris in it. A name counts if it is a link into this folder, or if this folder lists it and it
# leads where Auris makes links. Another AURIS_HOME and everybody else keep theirs.
remove_compilers() {
  local toolchains name to path rest short rustup removed=
  toolchains=${RUSTUP_HOME:-$HOME/.rustup}/toolchains
  # `auris setup` installs rustup without changing PATH.
  rustup=$(command -v rustup 2>/dev/null) || rustup=
  if [ -z "$rustup" ] && [ -x "${CARGO_HOME:-$HOME/.cargo}/bin/rustup" ]; then
    rustup=${CARGO_HOME:-$HOME/.cargo}/bin/rustup
  fi
  for name in "$toolchains"/auris-esp32-* "$toolchains"/auris-path-*; do
    [ -L "$name" ] || continue
    to=$(readlink "$name")
    short=${name##*/}
    case $to in
      "$home"/toolchains/* | "$real"/toolchains/*) ;;
      *)
        grep -qxF -- "$short" "$home/rustup-names" 2>/dev/null || continue
        case $short:$to in
          auris-path-*:* | *:"$toolchains"/esp) ;;
          *) continue ;;
        esac
        ;;
    esac
    name=$short
    # rustup may have such a name for a project folder. Without its toolchain, plain Cargo stops there.
    # It fills the path and the name with spaces up to a width, and says so if the folder is gone.
    if [ -n "$rustup" ]; then
      "$rustup" override list 2>/dev/null | while IFS="$(printf '\t')" read -r path rest; do
        [ "${rest%% *}" = "$name" ] || continue
        path=${path%"${path##*[! ]}"}
        path=${path% (not exist)}
        path=${path% (not a directory)}
        path=${path%"${path##*[! ]}"}
        "$rustup" override unset --path "$path" >/dev/null 2>&1 || true
      done
    fi
    rm -f "$toolchains/$name" || fail "could not remove $toolchains/$name"
    say "Removed the name $name from rustup"
    removed=1
  done
  if [ -n "$removed" ] && [ -z "$rustup" ]; then
    say "rustup was not found, so it may still name them for some folders. \`rustup override list\` shows those."
  fi
  for name in "$home"/toolchains/*; do
    [ -f "$name/auris-tool.toml" ] || continue
    say "Removing the compiler in $name"
    rm -rf "$name" || fail "could not remove $name"
  done
  rm -rf "${home:?}"/toolchains/.download-*
  rmdir "${home:?}/toolchains" 2>/dev/null || true
}

# espup and espflash. A folder counts with the mark of Auris in it, or with only the program, as an
# older Auris left it.
remove_tools() {
  local folder program
  for folder in "$home"/tools/espup-* "$home"/tools/espflash-*; do
    [ -d "$folder" ] || continue
    program=${folder##*/}
    program=${program%%-*}
    if [ ! -f "$folder/auris-tool.toml" ] && [ -n "$(ls -A "$folder" | grep -vx "$program")" ]; then
      say "$folder stays, because Auris did not make it."
      continue
    fi
    rm -rf "$folder" || fail "could not remove $folder"
  done
  rm -rf "${home:?}"/tools/.download-* || fail "could not remove everything in $home/tools"
}

uninstall() {
  for name in zsh bash; do
    line=$(shell_line "$name")
    for file in "$HOME/.zshrc" "${ZDOTDIR:-$HOME}/.zshrc" "$HOME/.bashrc" "$HOME/.bash_profile" \
      "$HOME/.bash_login" "$HOME/.profile"; do
      remove_line "$file" "$line"
    done
  done
  if is_our_fish_file; then
    rm -f "$fish_file"
    say "Removed $fish_file"
  fi
  if [ ! -d "$home" ]; then
    say "There is no $home, so nothing else to remove."
    return
  fi
  remove_compilers
  # What `auris setup` loaded into `tools`, and what this computer has chosen. All other files stay.
  remove_tools
  rm -f "${home:?}/bin/auris" "${home:?}"/bin/.auris-new-* "${home:?}/shell.zsh" "${home:?}/shell.bash" \
    "${home:?}/export-esp.sh" "${home:?}/export-esp.ps1" "${home:?}/tools.toml" "${home:?}/tools.lock" "${home:?}/rustup-names" || fail "could not remove everything in $home"
  rmdir "${home:?}/bin" 2>/dev/null || true
  rmdir "${home:?}/tools" 2>/dev/null || true
  if rmdir "${home:?}" 2>/dev/null; then
    say "Removed Auris and $home"
  else
    say "Removed Auris. $home stays, because it holds other files or is a link."
  fi
  say ""
  say "Rust stays, and so does every toolchain that Auris did not install, because other projects may use them."
  say "An older Auris installed its ESP32 compiler under the name esp. If nothing else uses that, remove it with:"
  say "  rustup toolchain uninstall esp"
}

cleanup() {
  [ -z "$work" ] || rm -rf "${work:?}"
  [ -z "$new" ] || rm -f "${new:?}"
  # A first install that failed leaves no folders.
  [ -z "$created" ] || rmdir "${created:?}/bin" "${created:?}" 2>/dev/null || true
}

main() {
  version=${AURIS_VERSION:-$preview}
  modify=
  remove=
  work=
  new=
  created=
  while [ $# -gt 0 ]; do
    case $1 in
      --version)
        [ $# -ge 2 ] || fail "--version needs a value, such as 0.1.0"
        version=$2
        shift
        ;;
      --version=*) version=${1#*=} ;;
      --modify-path) modify=yes ;;
      --no-modify-path) modify=no ;;
      --uninstall) remove=1 ;;
      --help | -h)
        usage
        return
        ;;
      *) fail "there is no option $1. See --help" ;;
    esac
    shift
  done
  version=${version#v}
  if [ -n "$version" ] && ! printf '%s\n' "$version" | LC_ALL=C grep -qxE '(0|[1-9][0-9]*)(\.(0|[1-9][0-9]*)){2}(-preview\.[1-9][0-9]*)?'; then
    fail "'$version' is not a version, such as 0.1.0 or 0.1.0-preview.1"
  fi
  # It would leave files in your home folder that belong to the administrator.
  if [ -n "${SUDO_USER:-}" ] && [ "$(id -u)" = 0 ]; then fail "run this without sudo"; fi
  find_home
  fish_file=${XDG_CONFIG_HOME:-$HOME/.config}/fish/conf.d/auris.fish

  trap cleanup EXIT
  trap 'exit 130' INT
  trap 'exit 143' TERM HUP
  work=$(mktemp -d "${TMPDIR:-/tmp}/auris-install.XXXXXX") || fail "could not create a temporary folder"
  if [ -n "$remove" ]; then
    uninstall
    return
  fi
  find_system
  has curl || has wget || fail "curl or wget is needed"
  has sha256sum || has shasum || fail "sha256sum or shasum is needed"
  has tar || fail "tar is needed"
  get_program
  install_program
  set_path
  next_steps
}

# In braces, so that not even half of this line can run.
{ main "$@"; }
