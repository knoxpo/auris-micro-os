"""Tests release.py and the npm launcher with a stand-in for the `auris` program, in a small
repository of its own. Builds nothing, publishes nothing and uses no network."""
import contextlib, hashlib, importlib.util, io, json, os, pty, select, shutil, signal, struct
import subprocess, sys, tarfile, tempfile, time, zipfile
from pathlib import Path

here = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("release", here / "release.py")
release = importlib.util.module_from_spec(spec)
spec.loader.exec_module(release)
temporary = tempfile.TemporaryDirectory()
work = Path(temporary.name).resolve()
runtimes = [found for found in map(shutil.which, ("node", "bun")) if found]

# A copy of the parts of this repository that release.py reads.
root = work / "repository"
shutil.copytree(here.parent / "npm", root / "npm")
(root / "scripts").mkdir()
(root / "docs").mkdir()
for name in ("install.sh", "install.ps1"):
    shutil.copy(here / name, root / "scripts")
for name in ("README.md", "docs/install.md"):
    shutil.copy(here.parent / name, root / name)
texts = {name: (root / name).read_text() for name in release.TEXTS}
(root / ".gitignore").write_text("/target/\n")
CARGO = '[workspace]\nmembers = []\n\n[workspace.package]\nversion = "0.0.0"\nedition = "2024"\n\n' \
        '[workspace.dependencies]\nversion = "=9.9.9"\n'
(root / "Cargo.toml").write_text(CARGO)
release.ROOT = root


def git(*args):
    subprocess.run(["git", "-c", "user.name=test", "-c", "user.email=test@example.com", "-c", "commit.gpgsign=false",
                    "-c", "tag.gpgsign=false", *args], cwd=root, check=True, capture_output=True)


def run(function, *args):
    """What it printed, and the message or code it ended with."""
    out = io.StringIO()
    try:
        with contextlib.redirect_stdout(out):
            function(*args)
    except SystemExit as end:
        return out.getvalue(), end.code
    return out.getvalue(), 0


git("init", "-q")
git("add", ".")
git("commit", "-qm", "one")

# What this repository says must fit together, also after the owner has changed the npm name.
manifest = release.launcher()
assert set(manifest["optionalDependencies"]) == set(release.platform_packages().values()), "the names differ"
assert set(manifest["optionalDependencies"].values()) == {manifest["version"]} == {"0.0.0"}
assert "scripts" not in manifest and "license" not in manifest

# Each reason alone is in the way, and is named. `npm` here only writes down how it was called.
tools = work / "tools"
tools.mkdir()
calls = work / "calls"
(tools / "npm").write_text(f'''#!/bin/sh
echo "$@" >>"{calls}"
[ "$1" != view ] || {{ [ "$2" = "$ON_NPM" ] && echo 0.1.0 || exit 1; }}
''')
(tools / "npm").chmod(0o755)
os.environ["PATH"] = f"{tools}:{os.environ['PATH']}"
os.environ.pop("GITHUB_ACTIONS", None)
os.environ["ON_NPM"] = ""
PROGRAM = b"#!/bin/sh\necho auris 0.1.0\n"
licensed = CARGO.replace("0.0.0", "0.1.0").replace('edition', 'license = "TEST"\nedition')


def prepare(cargo=licensed, licence=True, tag="v0.1.0", dirty=False, missing=False, old=None):
    """A checkout that could be published, except for one thing."""
    (root / "Cargo.toml").write_text(cargo)
    for name, text in texts.items():
        (root / name).write_text(text if name == old else release.UNPUBLISHED.sub("", text))
    (root / "LICENSE").write_text("test") if licence else (root / "LICENSE").unlink(missing_ok=True)
    shutil.rmtree(root / "target", ignore_errors=True)
    git("add", ".")
    git("commit", "--allow-empty", "-qm", "next")
    subprocess.run(["git", "tag", "-d", "v0.1.0", "v0.0.0", "v9"], cwd=root, capture_output=True)
    git("tag", tag)
    for target in release.TARGETS:
        if not (missing and "linux" in target):
            release.pack_program(release.current_version(), target, PROGRAM)
    run(release.pack)
    if dirty:
        (root / "new").write_text("")
    calls.write_text("")


for changes, reason in [
    (dict(cargo=licensed.replace("0.1.0", "0.0.0"), tag="v0.0.0"), "the version is 0.0.0"),
    (dict(licence=False), "there is no LICENSE file"),
    (dict(cargo=licensed.replace("license", "licence")), "Cargo.toml has no license"),
    (dict(dirty=True), "changes that are not committed"),
    (dict(tag="v9"), "the tag v0.1.0 is not on this commit"),
    (dict(missing=True), "is missing"),
    *((dict(old=name), f"there is no release: {name}") for name in release.TEXTS if release.UNPUBLISHED.search(texts[name])),
]:
    prepare(**changes)
    out, code = run(release.publish, True)
    reasons = [line for line in out.splitlines() if line.startswith("in the way: ")]
    assert reasons and all(reason in line for line in reasons), out
    assert code == "release: nothing was published" and calls.read_text() == "", (code, calls.read_text())
    (root / "new").unlink(missing_ok=True)

# A dry run never publishes. A real one starts with the systems, and skips what is there already.
prepare()
assert run(release.check) == ("version 0.1.0\n  ready to publish\n", 0)
out, code = run(release.publish, False)
assert code == 0 and "Nothing was published" in out, out
assert len(calls.read_text().splitlines()) == 5
assert all(line.startswith("publish ") and line.endswith("--dry-run") for line in calls.read_text().splitlines())
calls.write_text("")
os.environ["ON_NPM"] = "@knoxpo/auris-linux-x64@0.1.0".replace("@knoxpo/auris", manifest["name"])
out, code = run(release.publish, True)
assert code == 0, out
published = [Path(line.split()[1]).name for line in calls.read_text().splitlines() if line.startswith("publish")]
names = {target: release.tgz_name(name, "0.1.0") for target, name in release.platform_packages().items()}
main = release.tgz_name(manifest["name"], "0.1.0")
assert published == [name for target, name in names.items() if target != "x86_64-unknown-linux-musl"] + [main]

# The contents and rights of every file, and the same bytes the next time.
github, npm = release.github(), release.npm()


def content(path):
    if path.suffix == ".zip":
        with zipfile.ZipFile(path) as archive:
            return {i.filename: (archive.read(i), i.external_attr >> 16 & 0o777) for i in archive.infolist()}
    with tarfile.open(path) as tar:
        assert all(m.isfile() and (m.uid, m.gid, m.uname, m.gname) == (0, 0, "", "") for m in tar.getmembers())
        return {m.name: (tar.extractfile(m).read(), m.mode) for m in tar.getmembers()}


licence = (b"test", 0o644)
for target, name in names.items():
    program = release.program_name(target)
    assert content(github / release.archive_name("0.1.0", target)) == {program: (PROGRAM, 0o755), "LICENSE": licence}
    files = content(npm / name)
    package = json.loads(files.pop("package/package.json")[0])
    assert files == {f"package/{program}": (PROGRAM, 0o755), "package/LICENSE": licence}
    assert f"{package['os'][0]}-{package['cpu'][0]}" == release.TARGETS[target]
    assert (package["version"], package["license"]) == ("0.1.0", "TEST") and "scripts" not in package
files = content(npm / main)
package = json.loads(files["package/package.json"][0])
assert set(files) == {f"package/{n}" for n in ("package.json", "README.md", "bin/auris.js", "LICENSE")}
assert files["package/bin/auris.js"][1] == 0o755
assert package["optionalDependencies"] == {name: "0.1.0" for name in release.platform_packages().values()}
assert package["version"] == "0.1.0" and package["license"] == "TEST"


def everything():
    return {path.name: path.read_bytes() for path in [*github.iterdir(), *npm.iterdir()]}


first = everything()
sums = dict(reversed(line.split("  ")) for line in first["SHA256SUMS"].decode().splitlines())
assert sums == {path.name: hashlib.sha256(path.read_bytes()).hexdigest()
                for path in github.iterdir() if path.name != "SHA256SUMS"} and len(sums) == 6
(github / "auris-0.0.9-old.zip").write_text("")
time.sleep(1.1)  # Times in archives count in seconds.
for target in release.TARGETS:
    release.pack_program("0.1.0", target, PROGRAM)
run(release.pack)
assert everything() == first, "the same input gave other files"

# Only the version of the workspace changes.
os.environ["PATH"] = f"{tools}:/usr/bin:/bin"
(tools / "cargo").write_text("#!/bin/sh\n")
(tools / "cargo").chmod(0o755)
assert run(release.set_version, "1.2")[1] == "release: 1.2 is not three numbers, such as 0.1.0"
assert run(release.set_version, "1.2.3")[1] == 0
assert (root / "Cargo.toml").read_text() == licensed.replace("0.1.0", "1.2.3")


# The checks of a built program: a Linux one with and without a loader, and folders in it.
def linux_program(kinds):
    header = bytearray(64)
    header[:6] = b"\x7fELF\x02\x01"
    struct.pack_into("<Q", header, 32, 64)
    struct.pack_into("<HH", header, 54, 56, len(kinds))
    end = 64 + 56 * len(kinds)
    return bytes(header) + b"".join(struct.pack("<IIQQQQQQ", k, 0, end, 0, 0, 7, 0, 0) for k in kinds) + b"/lib/x\0"


assert release.interpreter(linux_program([1, 2])) is None
assert release.interpreter(linux_program([1, 3])) == "/lib/x"
assert release.private_paths(b"..C:/Users/me/x..", ["C:\\Users\\me", "/home/me"]) == ["C:\\Users\\me"]
assert release.needs_runtime(b"..VCRUNTIME140.dll..") and not release.needs_runtime(b"..KERNEL32.dll..")
assert release.private_paths(b"..auris/src..", ["/home/me"]) == []


# The launcher, with a node_modules folder made by hand.
def terminal(command, key):
    """Runs it in a pseudo terminal, presses a key once it says `ready`, and returns its exit code."""
    pid, end = pty.fork()
    if pid == 0:
        signal.signal(signal.SIGINT, signal.SIG_DFL)
        os.execv(command[0], command)
    out, limit = b"", time.time() + 20
    while time.time() < limit:
        if select.select([end], [], [], 0.1)[0]:
            try:
                data = os.read(end, 4096)
            except OSError:
                data = b""
            if not data:
                break
            if b"ready" in data:
                os.write(end, key)
            out += data
    else:
        os.kill(pid, signal.SIGKILL)
    status = os.waitpid(pid, 0)[1]
    return out.decode(), os.WEXITSTATUS(status) if os.WIFEXITED(status) else -os.WTERMSIG(status)


def test_launcher(runtime):
    prepare()
    program = f'''#!{sys.executable} -I
import os, signal, sys, time
how = sys.argv[1]
if how == "echo": print(sys.argv[2:], sys.stdin.read()); sys.exit(4)
if how == "kill": os.kill(os.getpid(), signal.SIGTERM)
if how == "monitor": signal.signal(signal.SIGINT, lambda *_: (print("bye"), sys.exit(0)))
print("ready", os.getpid(), flush=True)
time.sleep(15)
'''.encode()
    target = release.this_target()
    release.pack_program("0.1.0", target, program)
    modules = work / f"with {Path(runtime).stem}" / "node_modules"
    release.unpack_package(modules, manifest["name"], "0.1.0")
    script = str(modules / manifest["name"] / "bin/auris.js")

    said = subprocess.run([runtime, script, "echo"], capture_output=True, text=True)
    assert said.returncode == 1 and said.stdout == "", said
    assert release.TARGETS[target] in said.stderr and "--omit=optional" in said.stderr, said.stderr

    release.unpack_package(modules, release.platform_packages()[target], "0.1.0")
    said = subprocess.run([runtime, script, "echo", "a b", "", "--json"], input="in", capture_output=True, text=True)
    assert (said.returncode, said.stdout) == (4, "['a b', '', '--json'] in\n"), said
    assert subprocess.run([runtime, script, "kill"]).returncode == 128 + signal.SIGTERM
    # Ctrl-C reaches both. The command decides how it ends.
    out, code = terminal([runtime, script, "monitor"], b"\x03")
    assert "bye" in out and code == 0, (out, code)
    out, code = terminal([runtime, script, "wait"], b"\x03")
    assert code in (1, 130), (out, code)
    # Whoever stops the launcher stops the command too.
    for number in (signal.SIGTERM, signal.SIGINT):
        child = subprocess.Popen([runtime, script, "wait"], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                 stderr=subprocess.PIPE, text=True)
        pid = int(child.stdout.readline().split()[1])
        child.send_signal(number)
        assert child.wait(10) in (1, 128 + number)
        try:
            os.kill(pid, 0)
            raise AssertionError("the command still runs")
        except ProcessLookupError:
            pass
    print(f"ok    npm launcher with {Path(runtime).stem}")


for runtime in runtimes:
    test_launcher(runtime)
if not runtimes:
    print("skip  npm launcher, because there is no node or bun")
print("ok    release.py")
