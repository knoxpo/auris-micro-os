"""Builds, packs, tests and publishes a release of the `auris` command. See docs/releasing.md.
Start it with `python3 -I`, after `. scripts/env.sh`.

  scripts/release.py check               the version, and what is in the way of a release
  scripts/release.py version X.Y.Z       set the version, and move what is under Unreleased in
                                         CHANGELOG.md into its section. Commits and tags nothing
                                         A preview is X.Y.Z-preview.N
  scripts/release.py notes               the text of the release page, from CHANGELOG.md
  scripts/release.py build [--target T]  build the command, its archive and its npm package
  scripts/release.py pack                the npm launcher, the install scripts and SHA256SUMS
  scripts/release.py test                install the files for this computer and start the command
  scripts/release.py draft [--yes]       make the draft on GitHub. Without --yes, only show it
  scripts/release.py publish [--yes]     hand the packages to npm. Without --yes, a dry run
  scripts/release.py github [--yes]      publish the npm packages on GitHub. Without --yes, a dry run
  scripts/release.py crates [--yes]      publish the crates on crates.io. Without --yes, a dry run
  scripts/release.py test-crates [TOOLCHAIN]
                                         build from the packed crates, for this computer or, with
                                         the toolchain for it, for the ESP32

On npm, nobody can install them until a person approves them there with a second factor. GitHub and
crates.io have no such step: `github --yes` and `crates --yes` publish at once.

The files go to target/release-files: `github` for the release page, and `npm`.
"""
import functools, gzip, hashlib, http.server, io, json, os, platform, re, shutil, struct
import subprocess, sys, tarfile, tempfile, threading, zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# `python3 -I` does not look beside this file. A compiled copy there would be a change that is not
# committed.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import changelog, registries
from changelog import VERSION, is_preview

# Rust's name of each system, and npm's.
TARGETS = {
    "aarch64-apple-darwin": "darwin-arm64",
    "x86_64-unknown-linux-musl": "linux-x64",
    "aarch64-unknown-linux-musl": "linux-arm64",
    "x86_64-pc-windows-msvc": "win32-x64",
}
WINDOWS = "x86_64-pc-windows-msvc"
# The first npm that can stage a package.
NPM = (11, 15, 0)
# One time for every packed file, so that the same input gives the same bytes. npm uses it too.
TIME = 499162500
TIME_PARTS = (1985, 10, 26, 8, 15, 0)


def fail(text):
    sys.exit(f"release: {text}")


def github():
    return ROOT / "target/release-files/github"


def npm():
    return ROOT / "target/release-files/npm"


def npm_github():
    return ROOT / "target/release-files/npm-github"


# The version, and what is in the way.

def workspace_setting(text, name):
    """A setting in [workspace.package] of Cargo.toml, or None. Python 3.9 cannot read TOML."""
    table = re.search(r"^\[workspace\.package\]\n(.*?)(?=^\[|\Z)", text, re.M | re.S)
    setting = table and re.search(rf'^{name} *= *"([^"]*)"', table[1], re.M)
    return setting[1] if setting else None


def cargo_toml():
    return (ROOT / "Cargo.toml").read_text(encoding="utf-8")


# The version that a crate of the workspace asks another one for. auris-device has its own.
NEEDED = re.compile(r'^(auris[a-z0-9-]* = \{.*\bpath = "[^"]*", version = "=)([^"]*)"', re.M)


def current_version():
    version = workspace_setting(cargo_toml(), "version")
    if not re.fullmatch(VERSION, version or ""):
        fail(f"the version in Cargo.toml is {version}, and not one such as 0.1.0 or 0.1.0-preview.1")
    return version


def log():
    return (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")


def log_problems():
    """What is wrong with the change log, also with its links to files."""
    text = log()
    gone = [name for name in dict.fromkeys(changelog.linked_files(text)) 
            if name and not ((ROOT / name).exists() and (ROOT / name).resolve().is_relative_to(ROOT))]
    return changelog.problems(text) + [f"a link names {name}, which is not in the repository" for name in gone]


def notes(version):
    """The text of the release page."""
    try:
        return changelog.notes(log(), version)
    except changelog.Problem as problem:
        fail(f"CHANGELOG.md cannot be used: {problem}")


def notes_file(version):
    path = ROOT / "target/release-files/notes.md"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(notes(version).encode())
    return path


def licence_files():
    return sorted(p for p in ROOT.glob("LICENSE*") if p.is_file())


# These say that nothing is published. The first three get into the release itself, where that would
# be wrong for ever.
UNPUBLISHED = re.compile(r"(Nothing is|Not)\s+published\s+yet|There\s+is\s+no\s+release\s+yet")
TEXTS = ["npm/auris/README.md", "scripts/install.sh", "scripts/install.ps1", "docs/install.md", "README.md"]


def git(*args):
    return subprocess.run(["git", *args], cwd=ROOT, check=True, capture_output=True, text=True).stdout


def obstacles(version, tagged=True):
    """Every reason why this checkout cannot be published now. Without `tagged`, before its tag."""
    found = []
    if version == "0.0.0":
        found.append("the version is 0.0.0. Set one with `scripts/release.py version X.Y.Z`")
    if not licence_files():
        found.append("there is no LICENSE file")
    if not workspace_setting(cargo_toml(), "license"):
        found.append("Cargo.toml has no license in [workspace.package]")
    if {needed for _, needed in NEEDED.findall(cargo_toml())} - {version}:
        found.append(f"[workspace.dependencies] in Cargo.toml asks for crates of another version than {version}")
    old = [name for name in TEXTS if UNPUBLISHED.search((ROOT / name).read_text(encoding="utf-8"))]
    if old:
        found.append(f"these still say that there is no release: {', '.join(old)}")
    text = log()
    found += [f"in CHANGELOG.md, {problem}" for problem in log_problems()]
    if not changelog.section(text, version):
        found.append(f"CHANGELOG.md has no text under `## {version}`")
    if changelog.unreleased(text):
        found.append("CHANGELOG.md has changes under Unreleased, which would be in this version and not in its "
                     f"notes. `scripts/release.sh prepare {version}` moves them")
    if git("status", "--porcelain"):
        found.append("the checkout has changes that are not committed")
    if tagged and f"v{version}" not in git("tag", "--points-at", "HEAD").split():
        found.append(f"the tag v{version} is not on this commit")
    return found


def check():
    version = current_version()
    print(f"version {version}")
    found = obstacles(version)
    for reason in found:
        print(f"  in the way: {reason}")
    if found:
        sys.exit(1)
    print("  ready to publish")


def set_version(version):
    if not re.fullmatch(VERSION, version):
        fail(f"{version} is not a version such as 0.1.0 or 0.1.0-preview.1")
    old = current_version()
    try:
        new_log = changelog.cut(log(), version)
    except changelog.Problem as problem:
        fail(f"CHANGELOG.md is not ready: {problem}")
    text = re.sub(rf'(^\[workspace\.package\]\n(?:(?!\[).*\n)*?version *= *"){re.escape(old)}"',
                  rf'\g<1>{version}"', cargo_toml(), count=1, flags=re.M)
    text = NEEDED.sub(rf'\g<1>{version}"', text)
    if workspace_setting(text, "version") != version:
        fail("could not change the version in Cargo.toml")
    (ROOT / "Cargo.toml").write_bytes(text.encode())
    if subprocess.run([cargo(), "update", "--quiet", "--workspace", "--offline"], cwd=ROOT).returncode:
        fail("cargo could not write the version into Cargo.lock")
    (ROOT / "CHANGELOG.md").write_bytes(new_log.encode())
    if is_preview(version):
        # The page about installing names the newest preview in its commands.
        page = ROOT / "docs/install.md"
        text = re.sub(rf"/download/v{VERSION}/", f"/download/v{version}/", page.read_text(encoding="utf-8"))
        page.write_bytes(text.encode())
    print(f"The version is {version} now, and was {old}.")


# Archives. The same input always gives the same bytes.

def tar_gz(path, files):
    """Writes `files`, a list of name, bytes and mode."""
    with open(path, "wb") as raw, gzip.GzipFile("", "wb", 9, raw, mtime=0) as packed:
        with tarfile.open(fileobj=packed, mode="w", format=tarfile.USTAR_FORMAT) as tar:
            for name, data, mode in files:
                info = tarfile.TarInfo(name)
                info.size, info.mode, info.mtime = len(data), mode, TIME
                tar.addfile(info, io.BytesIO(data))


def zip_file(path, files):
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for name, data, mode in files:
            info = zipfile.ZipInfo(name, TIME_PARTS)
            # The same on every computer that packs it.
            info.create_system, info.external_attr = 3, (0o100000 | mode) << 16
            info.compress_type = zipfile.ZIP_DEFLATED
            archive.writestr(info, data)


def as_json(value):
    return (json.dumps(value, indent=2) + "\n").encode()


def licences():
    return [(p.name, p.read_bytes(), 0o644) for p in licence_files()]


def with_licence(package):
    """npm wants the licence in each package too, once there is one."""
    licence = workspace_setting(cargo_toml(), "license")
    return {**package, "license": licence} if licence else package


# The names of the files of a release.

def program_name(target):
    return "auris.exe" if target == WINDOWS else "auris"


def archive_name(version, target):
    return f"auris-{version}-{target}.{'zip' if target == WINDOWS else 'tar.gz'}"


def launcher():
    """package.json of the launcher. Its name is the only place that decides all npm names."""
    return json.loads((ROOT / "npm/auris/package.json").read_text(encoding="utf-8"))


def platform_packages():
    return {target: f"{launcher()['name']}-{suffix}" for target, suffix in TARGETS.items()}


def tgz_name(package, version):
    return f"{package.lstrip('@').replace('/', '-')}-{version}.tgz"


# Building.

def this_target():
    machine = {"arm64": "aarch64", "amd64": "x86_64"}.get(platform.machine().lower(), platform.machine())
    ending = {"Darwin": "apple-darwin", "Linux": "unknown-linux-musl", "Windows": "pc-windows-msvc"}
    target = f"{machine}-{ending.get(platform.system())}"
    if target not in TARGETS:
        fail(f"there is no release for this computer ({target})")
    return target


def cargo():
    return shutil.which("cargo") or fail("cargo is not in PATH. Run `. scripts/env.sh` first")


def interpreter(program):
    """The loader that a Linux program needs, or None for a static one. Reads the ELF headers."""
    if program[:6] != b"\x7fELF\x02\x01":
        fail("the program is not a 64-bit Linux program")
    start, = struct.unpack_from("<Q", program, 32)
    size, count = struct.unpack_from("<HH", program, 54)
    for at in range(start, start + size * count, size):
        kind, _, offset, _, _, length = struct.unpack_from("<IIQQQQ", program, at)
        if kind == 3:
            return program[offset:offset + length].rstrip(b"\0").decode()
    return None


def private_paths(program, folders):
    """Which of these folders the program names, with either kind of slash."""
    return [f for f in folders
            if any(text.encode() in program for text in {f, f.replace("\\", "/"), f.replace("\\", "\\\\")})]


def needs_runtime(program):
    """Whether a Windows program needs Microsoft's C runtime, which a new Windows does not have."""
    return b"vcruntime140" in program.lower()


def build(target):
    if target not in TARGETS:
        fail(f"there is no target {target}, only {', '.join(TARGETS)}")
    version = current_version()
    cargo_home = os.environ.get("CARGO_HOME") or str(Path.home() / ".cargo")
    # With the source of Rust's library installed, the compiler names its files there.
    sysroot = subprocess.run(["rustc", "--print", "sysroot"], cwd=ROOT, check=True, capture_output=True,
                             text=True).stdout.strip()
    folders = [str(ROOT), cargo_home, str(Path.home())]
    flags = [f"--remap-path-prefix={folder}={name}" for folder, name in [
        (ROOT, "auris"), (cargo_home, "cargo"), (sysroot, "rust")]]
    if target == WINDOWS:
        flags.append("-Ctarget-feature=+crt-static")
    env = {**os.environ, "AURIS_RELEASE": version,
           "CARGO_PROFILE_RELEASE_DEBUG": "0", "CARGO_PROFILE_RELEASE_STRIP": "symbols",
           # The same as RUSTFLAGS, but a folder may have a space in its name.
           "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(flags)}
    out = ROOT / "target/release-cli"
    subprocess.run([cargo(), "build", "--release", "--locked", "-p", "auris-cli", "--target", target,
                    "--target-dir", str(out)], cwd=ROOT, env=env, check=True)
    name = program_name(target)
    path = out / target / "release" / name
    program = path.read_bytes()

    said = subprocess.run([str(path), "--version"], capture_output=True, text=True, stdin=subprocess.DEVNULL)
    if said.returncode or said.stdout.strip() != f"auris {version}":
        fail(f"`auris --version` has to print `auris {version}`, and gave exit code {said.returncode} "
             f"and: {(said.stdout + said.stderr).strip()}")
    if "linux" in target and interpreter(program):
        fail(f"the program is not static: it needs {interpreter(program)}")
    if target == WINDOWS and needs_runtime(program):
        fail("the program needs VCRUNTIME140.dll, which a new Windows does not have")
    if private_paths(program, folders):
        fail(f"the program names folders of this computer: {', '.join(private_paths(program, folders))}")

    pack_program(version, target, program)
    print(f"built {archive_name(version, target)}, {len(program) / 1e6:.1f} MB unpacked")


def pack_program(version, target, program):
    """The archive for the release page and the npm package for one system."""
    name, suffix = program_name(target), TARGETS[target]
    github().mkdir(parents=True, exist_ok=True)
    npm().mkdir(parents=True, exist_ok=True)
    write = zip_file if target == WINDOWS else tar_gz
    write(github() / archive_name(version, target), [(name, program, 0o755), *licences()])

    package = platform_packages()[target]
    system, processor = suffix.split("-")
    manifest = with_licence({
        "name": package,
        "version": version,
        "description": f"The auris command for {suffix}. Install {launcher()['name']} instead.",
        "repository": {key: launcher()["repository"][key] for key in ("type", "url")},
        "os": [system],
        "cpu": [processor],
        "files": [name],
        # Yarn would otherwise keep the program inside a zip file, where it cannot start.
        "preferUnplugged": True,
        "publishConfig": {"access": "public"},
    })
    tar_gz(npm() / tgz_name(package, version), [
        ("package/package.json", as_json(manifest), 0o644),
        (f"package/{name}", program, 0o755),
        *((f"package/{file}", data, mode) for file, data, mode in licences()),
    ])


def install_script(name, version):
    """The script for the release page. In a preview it installs that preview, because the address of
    the latest release never leads to one. In a normal release it installs the latest."""
    text = (ROOT / "scripts" / name).read_bytes()
    if not is_preview(version):
        return text
    line = {"install.sh": b"\npreview=%s\n", "install.ps1": b"\n    $preview = '%s'\n"}[name]
    if text.count(line % b"") != 1:
        fail(f"scripts/{name} has no single line for the version of a preview")
    return text.replace(line % b"", line % version.encode())


def pack():
    version = current_version()
    github().mkdir(parents=True, exist_ok=True)
    npm().mkdir(parents=True, exist_ok=True)
    folder = ROOT / "npm/auris"
    manifest = with_licence({**launcher(), "version": version,
                             "optionalDependencies": {name: version for name in platform_packages().values()}})
    main = tgz_name(manifest["name"], version)
    tar_gz(npm() / main, [
        ("package/package.json", as_json(manifest), 0o644),
        ("package/README.md", (folder / "README.md").read_bytes(), 0o644),
        ("package/bin/auris.js", (folder / "bin/auris.js").read_bytes(), 0o755),
        *((f"package/{file}", data, mode) for file, data, mode in licences()),
    ])
    scripts = ["install.sh", "install.ps1"]
    for name in scripts:
        (github() / name).write_bytes(install_script(name, version))

    # Files of an older version must not get into this release.
    archives = [archive_name(version, target) for target in TARGETS]
    keep = {*archives, *scripts}
    packages = {main, *(tgz_name(name, version) for name in platform_packages().values())}
    for path in [*github().iterdir(), *npm().iterdir()]:
        if path.name not in keep | packages:
            path.unlink()
    files = sorted(path for path in github().iterdir())
    sums = "".join(f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}\n" for path in files)
    (github() / "SHA256SUMS").write_bytes(sums.encode())
    pack_for_github(version)
    print(f"packed {main}, and SHA256SUMS for {len(files)} files")
    missing = [name for name in archives if not (github() / name).exists()]
    if missing:
        print(f"still missing: {', '.join(missing)}")


def github_names():
    """The name of each npm package on GitHub, by its name on npm. The launcher comes last."""
    scope, owner = launcher()["name"].split("/")[0], "@" + changelog.REPOSITORY.split("/")[-2]
    return {name: name.replace(f"{scope}/", f"{owner}/") for name in [*platform_packages().values(), launcher()["name"]]}


def pack_for_github(version):
    shutil.rmtree(npm_github(), ignore_errors=True)
    npm_github().mkdir(parents=True)
    for name, other in github_names().items():
        path = npm() / tgz_name(name, version)
        if path.exists():
            registries.package_for_github(path.read_bytes(), name.split("/")[0], other.split("/")[0],
                                          functools.partial(tar_gz, npm_github() / tgz_name(other, version)))


# Testing.

class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


def test():
    """Installs the files for this computer into an empty home folder, and starts the command."""
    version, target = current_version(), this_target()
    with tempfile.TemporaryDirectory() as work:
        if target != WINDOWS:
            test_script(version, Path(work))
        test_launcher(version, target, Path(work))


def test_script(version, work):
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Quiet, directory=str(github())))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    env = {"HOME": str(work), "PATH": os.environ["PATH"], "SHELL": "/bin/zsh",
           "AURIS_BASE_URL": f"http://127.0.0.1:{server.server_port}"}
    # The script of a preview knows its version.
    if not is_preview(version):
        env["AURIS_VERSION"] = version

    def script(*args):
        subprocess.run(["sh", str(github() / "install.sh"), *args], env=env, check=True, start_new_session=True)

    script("--modify-path")
    script("--modify-path")
    said = subprocess.run([str(work / ".auris/bin/auris"), "--version"], capture_output=True, text=True, check=True)
    assert said.stdout == f"auris {version}\n", said.stdout
    assert (work / ".zshrc").read_text().count("\n") == 1
    script("--uninstall")
    assert not (work / ".auris").exists() and (work / ".zshrc").read_text() == ""
    server.shutdown()
    print("install.sh: installed, installed again, and removed")


def unpack_package(modules, package, version):
    folder = modules / package
    folder.mkdir(parents=True)
    with tarfile.open(npm() / tgz_name(package, version)) as tar:
        for member in tar.getmembers():
            path = folder / member.name[len("package/"):]
            path.parent.mkdir(exist_ok=True)
            path.write_bytes(tar.extractfile(member).read())
            path.chmod(member.mode)


def test_launcher(version, target, work):
    runtime = shutil.which("node") or shutil.which("bun")
    if not runtime:
        return print("npm launcher: NOT tested, because there is no node or bun")
    modules = work / "node_modules"
    unpack_package(modules, launcher()["name"], version)
    unpack_package(modules, platform_packages()[target], version)
    said = subprocess.run([runtime, str(modules / launcher()["name"] / "bin/auris.js"), "--version"],
                          capture_output=True, text=True)
    assert said.stdout.split() == ["auris", version] and said.returncode == 0, said
    print(f"npm launcher: started auris {version} with {Path(runtime).stem}")


# Publishing.

def draft(live):
    """Makes the draft on GitHub, or fills the one that an earlier start left behind."""
    version = current_version()
    tag = f"v{version}"
    files = [github() / name for name in ("SHA256SUMS", "install.ps1", "install.sh")]
    files += [github() / archive_name(version, target) for target in TARGETS]
    found = obstacles(version) + [f"{path.name} is missing" for path in files if not path.exists()]
    # The workflow can be started on any tag, also on another one of the same commit.
    started = os.environ.get("GITHUB_REF_NAME")
    if live and started and started != tag:
        found.append(f"the workflow was started on {started}, and not on the tag {tag}")
    for reason in found:
        print(f"in the way: {reason}")
    if not changelog.section(log(), version):
        fail("no draft was made")
    create = ["release", "create", tag, *map(str, files), "--draft", "--verify-tag", "--title", f"Auris {version}",
              "--notes-file", str(notes_file(version)), *(["--prerelease"] if changelog.has_mark(log(), version) else [])]
    if not live:
        return print(f"would run: gh {' '.join(create)}\nThis was a dry run. There is no draft.")
    if found:
        fail("no draft was made")
    program = shutil.which("gh") or fail("gh is not in PATH. No draft was made")
    there = subprocess.run([program, "release", "view", tag, "--json", "isDraft", "--jq", ".isDraft"],
                           cwd=ROOT, capture_output=True, text=True)
    if there.returncode and "release not found" not in there.stderr:
        fail(f"could not ask GitHub for the release: {there.stderr.strip()}")
    if there.returncode:
        subprocess.run([program, *create], cwd=ROOT, check=True)
        print(f"made the draft of {tag}")
    elif there.stdout.strip() == "true":
        # Somebody may have changed the mark, which decides whether it can be the latest release.
        mark = f"--prerelease={str(changelog.has_mark(log(), version)).lower()}"
        subprocess.run([program, "release", "edit", tag, mark], cwd=ROOT, check=True)
        subprocess.run([program, "release", "upload", tag, *map(str, files), "--clobber"], cwd=ROOT, check=True)
        print(f"{tag} was a draft already. It has these files now, and its text stays")
    else:
        print(f"{tag} is public already, so it stays as it is")


def npm_version(program):
    said = subprocess.run([program, "--version"], capture_output=True, text=True).stdout.strip()
    numbers = re.match(r"([0-9]+)\.([0-9]+)\.([0-9]+)", said)
    return tuple(map(int, numbers.groups())) if numbers else (0, 0, 0)


def is_published(program, name, version):
    said = subprocess.run([program, "view", f"{name}@{version}", "version"], capture_output=True, text=True)
    return said.returncode == 0 and said.stdout.strip() == version


def is_staged(program, name, version):
    """Whether it waits for approval on npm, or None if npm does not say."""
    said = subprocess.run([program, "stage", "list", name, "--json"], capture_output=True, text=True)
    try:
        if said.returncode:
            raise ValueError
        return any(item["packageName"] == name and item["version"] == version for item in json.loads(said.stdout))
    except (ValueError, KeyError, TypeError):
        print(f"npm does not say whether {name} waits: {(said.stderr.strip() or said.stdout.strip())}", flush=True)
        return None


def publish(live):
    version = current_version()
    found = obstacles(version)
    # The launcher comes last, because it needs the others.
    packages = [*platform_packages().values(), launcher()["name"]]
    files = {name: npm() / tgz_name(name, version) for name in packages}
    found += [f"{path.name} is missing" for path in files.values() if not path.exists()]
    for reason in found:
        print(f"in the way: {reason}")
    if live and found:
        fail("nothing was handed to npm")
    program = shutil.which("npm")
    if live and not program:
        fail("npm is not in PATH. Nothing was handed to it")
    if program and npm_version(program) < NPM:
        fail(f"npm has to be {'.'.join(map(str, NPM))} or newer, because older ones cannot stage a package")
    tag = npm_tag(version)
    waiting, unknown, refused = False, [], []
    for name, path in files.items():
        command = ["stage", "publish", str(path), "--access", "public", "--tag", tag]
        # Also in a dry run, because npm refuses even that for a version that is there.
        if program and is_published(program, name, version):
            print(f"{name} {version} is on npm already")
            continue
        if not live:
            print(f"would run: npm {' '.join(command)}", flush=True)
            if program and path.exists():
                subprocess.run([program, *command, "--dry-run"], check=True)
            continue
        waiting = True
        waits = is_staged(program, name, version)
        if waits:
            print(f"{name} {version} waits for approval already")
            continue
        # Shows on npm which workflow built it. Only works there.
        proof = ["--provenance"] if os.environ.get("GITHUB_ACTIONS") == "true" else []
        # The others still get their turn, so that another start has less to do.
        if subprocess.run([program, *command, *proof]).returncode:
            (unknown if waits is None else refused).append(name)
    if refused or unknown:
        parts = [f"npm did not take {', '.join(refused)}"] if refused else []
        if unknown:
            parts.append(f"npm did not take {', '.join(unknown)}, perhaps because it waits already. "
                         "Look under Staged Packages")
        fail(". ".join(parts))
    if not live:
        print("This was a dry run. Nothing was handed to npm.")
    elif waiting:
        print(f"{version} waits on npm. Approve all {len(files)} packages there, under Staged Packages")
    else:
        print(f"all packages of {version} are on npm already")


def npm_tag(version):
    """Without a tag of its own, a preview would become what `npm install` gets."""
    return "preview" if is_preview(version) else "latest"


def publish_on_github(live):
    version = current_version()
    files = {name: npm_github() / tgz_name(name, version) for name in github_names().values()}
    registries.publish_github(files, version, npm_tag(version), live, obstacles(version))


def main(args):
    if args == ["check"]:
        check()
    elif len(args) == 2 and args[0] == "version":
        set_version(args[1])
    elif args == ["notes"]:
        print(notes(current_version()), end="")
    elif args == ["build"]:
        build(this_target())
    elif len(args) == 3 and args[:2] == ["build", "--target"]:
        build(args[2])
    elif args == ["pack"]:
        pack()
    elif args == ["test"]:
        test()
    elif args in (["draft"], ["draft", "--yes"]):
        draft("--yes" in args)
    elif args in (["publish"], ["publish", "--yes"]):
        publish("--yes" in args)
    elif args in (["github"], ["github", "--yes"]):
        publish_on_github("--yes" in args)
    elif args in (["crates"], ["crates", "--yes"]):
        registries.publish_crates(ROOT, "--yes" in args, obstacles(current_version()))
    elif args[:1] == ["test-crates"] and len(args) <= 2:
        registries.test_crates(ROOT, current_version(), *args[1:])
    else:
        sys.exit(__doc__.strip())


if __name__ == "__main__":
    main(sys.argv[1:])
