"""Tests release.py and the npm launcher with a stand-in for the `auris` program, in a small
repository of its own. Builds nothing, publishes nothing and uses no network."""
import base64, contextlib, datetime, email.utils, hashlib, importlib.util, io, json, os, pty, select, shutil, signal, struct
import subprocess, sys, tarfile, tempfile, time, zipfile
from pathlib import Path

# A compiled copy of release.py in scripts/ would be a change that is not committed.
sys.dont_write_bytecode = True
here = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("release", here / "release.py")
release = importlib.util.module_from_spec(spec)
spec.loader.exec_module(release)
changelog, registries = release.changelog, release.registries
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
(root / "CHANGELOG.md").write_text("# Changelog\n\n## Unreleased\n")
CARGO = '[workspace]\nmembers = []\n\n[workspace.package]\nversion = "0.0.0"\nedition = "2024"\n\n' \
        '[workspace.dependencies]\nversion = "=9.9.9"\nauris = { package = "auris-os", path = "a", version = "=0.0.0" }\n' \
        'auris-device = { path = "d", version = "7.0.0" }\n'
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
case $1 in
  --version) echo "${{NPM_VERSION:-11.15.0}}" ;;
  view)
    echo "$@" >>"{calls}"
    case $* in *npm.pkg.github.com) [ "$2" = "$ON_PACKAGES" ] && echo "$DIST" || exit 1; exit 0 ;; esac
    [ "$2" = "$ON_NPM" ] && echo "${{2##*@}}" || exit 1 ;;
  publish) echo "$@" >>"{calls}"; case $2 in *"${{REFUSED:-nothing}}"*) exit 1 ;; esac ;;
  stage)
    [ "$2" = list ] || {{ echo "$@" >>"{calls}"; case $3 in *"${{REFUSED:-nothing}}"*) exit 1 ;; esac; exit 0; }}
    [ "$3" != "$BROKEN" ] || {{ echo "npm error"; exit 1; }}
    [ "$3" != "$STAGED" ] || {{ echo "[{{\\"packageName\\": \\"$3\\", \\"version\\": \\"$STAGED_VERSION\\"}}]"; exit 0; }}
    echo "[]" ;;
esac
''')
# `gh` knows no release, a draft, or a public one, or cannot reach GitHub.
(tools / "gh").write_text(f'''#!/bin/sh
echo "$@" >>"{calls}"
[ "$2" = view ] || exit 0
case $ON_GITHUB in
  "") echo "release not found" >&2; exit 1 ;;
  down) echo "HTTP 502" >&2; exit 1 ;;
  *) echo "$ON_GITHUB" ;;
esac
''')
for name in ("npm", "gh"):
    (tools / name).chmod(0o755)
os.environ["PATH"] = f"{tools}:{os.environ['PATH']}"
for name in ("GITHUB_ACTIONS", "GITHUB_REF_NAME", "NPM_VERSION"):
    os.environ.pop(name, None)
for name in ("ON_NPM", "STAGED", "STAGED_VERSION", "BROKEN", "REFUSED", "ON_GITHUB", "ON_PACKAGES", "DIST"):
    os.environ[name] = ""
PROGRAM = b"#!/bin/sh\necho auris 0.1.0\n"
licensed = CARGO.replace("0.0.0", "0.1.0").replace('edition', 'license = "TEST"\nedition')


def prepare(cargo=licensed, licence=True, tag="v0.1.0", dirty=False, missing=False, old=None, notes=True,
            late=False):
    """A checkout that could be published, except for one thing."""
    (root / "Cargo.toml").write_text(cargo)
    for name, text in texts.items():
        (root / name).write_text(text if name == old else release.UNPUBLISHED.sub("", text))
    (root / "LICENSE").write_text("test") if licence else (root / "LICENSE").unlink(missing_ok=True)
    shutil.rmtree(root / "target", ignore_errors=True)
    section = f"\n## {release.current_version()}\n\nReleased 5 January 2027.\n\n### Kernel\n\n- What is new.\n"
    more = "\n### Kernel\n\n- Later.\n" if late else ""
    (root / "CHANGELOG.md").write_text(f"# Changelog\n\n## Unreleased\n{more}{section if notes else ''}")
    git("add", ".")
    git("commit", "--allow-empty", "-qm", "next")
    subprocess.run(["git", "tag", "-d", "v0.1.0", "v0.0.0", "v9", "v0.1.0-preview.1"], cwd=root, capture_output=True)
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
    (dict(cargo=licensed.replace("=0.1.0", "=0.0.9")), "asks for crates of another version"),
    (dict(notes=False), "CHANGELOG.md has no text under `## 0.1.0`"),
    (dict(late=True), "CHANGELOG.md has changes under Unreleased"),
    (dict(tag="v9"), "the tag v0.1.0 is not on this commit"),
    (dict(missing=True), "is missing"),
    *((dict(old=name), f"there is no release: {name}") for name in release.TEXTS if release.UNPUBLISHED.search(texts[name])),
]:
    prepare(**changes)
    for function, end in ((release.publish, "nothing was handed to npm"), (release.draft, "no draft was made"),
                          (release.publish_on_github, "nothing was published on GitHub")):
        out, code = run(function, True)
        reasons = [line for line in out.splitlines() if line.startswith("in the way: ")]
        assert reasons and all(reason in line for line in reasons), out
        assert code == f"release: {end}" and calls.read_text() == "", (code, calls.read_text())
    (root / "new").unlink(missing_ok=True)

# A dry run never publishes. A real one starts with the systems, and skips what is there already.
prepare()
assert run(release.check) == ("version 0.1.0\n  ready to publish\n", 0)
out, code = run(release.publish, False)
assert code == 0 and "Nothing was handed to npm" in out, out


def staged():
    """How npm was asked to stage a package, without asking what is there."""
    return [line for line in calls.read_text().splitlines() if line.startswith("stage publish ")]


assert len(staged()) == 5 and not [line for line in calls.read_text().splitlines() if line.startswith("publish")]
assert all(line.endswith(" --access public --tag latest --dry-run") for line in staged()), staged()
calls.write_text("")
os.environ["ON_NPM"] = f"{manifest['name']}-linux-x64@0.1.0"
out, code = run(release.publish, True)
assert code == 0, out
assert all(line.endswith(" --access public --tag latest") for line in staged()), staged()
published = [Path(line.split()[2]).name for line in staged()]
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

# A second start goes on where the first one stopped, and stages nothing twice.
calls.write_text("")
os.environ.update(ON_NPM="", STAGED=manifest["name"], STAGED_VERSION="0.1.0")
out, code = run(release.publish, True)
assert code == 0 and len(staged()) == 4 and f"{manifest['name']} 0.1.0 waits for approval already" in out, out
assert "Approve all 5 packages" in out, out
# Another version that waits does not count, and neither does an answer that is an error.
for changes in (dict(STAGED_VERSION="0.0.9"), dict(BROKEN=manifest["name"])):
    calls.write_text("")
    os.environ.update(changes)
    assert run(release.publish, True)[1] == 0 and len(staged()) == 5
# A package that npm refuses does not stop the others, and is named at the end.
first_package = next(iter(release.platform_packages().values()))
for broken, hint in (("", False), (first_package, True)):
    calls.write_text("")
    os.environ.update(STAGED="", BROKEN=broken, REFUSED=release.tgz_name(first_package, "0.1.0"))
    out, code = run(release.publish, True)
    assert len(staged()) == 5 and code.startswith(f"release: npm did not take {first_package}"), (out, code)
    assert "Approve all" not in out and ("Staged Packages" in code) == ("npm error" in out) == hint, (out, code)
os.environ.update(STAGED="", BROKEN="", REFUSED="", NPM_VERSION="11.14.9")
calls.write_text("")
assert "npm has to be 11.15.0 or newer" in run(release.publish, True)[1] and not staged()
del os.environ["NPM_VERSION"]
os.environ["GITHUB_ACTIONS"] = "true"
assert run(release.publish, True)[1] == 0 and all(line.endswith(" --provenance") for line in staged())
del os.environ["GITHUB_ACTIONS"]


# On GitHub, the same packages have the name of the owner, and nothing else is different.
ours, theirs = [content(folder / release.tgz_name(name, "0.1.0")) for folder, name in
                ((npm, manifest["name"]), (release.npm_github(), "@knoxpo/auris"))]
ours, theirs = [(files, json.loads(files.pop("package/package.json")[0])) for files in (ours, theirs)]
assert ours[0] == theirs[0] and theirs[1].pop("publishConfig") == {"registry": "https://npm.pkg.github.com"}
ours[1].pop("publishConfig", None)
assert json.dumps(ours[1]).replace("@auris-os/", "@knoxpo/") == json.dumps(theirs[1]), theirs
assert len(list(release.npm_github().iterdir())) == 5


def on_github(live=True, **changes):
    calls.write_text("")
    os.environ.update({**dict(ON_PACKAGES="", DIST="", REFUSED=""), **changes})
    out, code = run(release.publish_on_github, live)
    return out, code, [line for line in calls.read_text().splitlines() if line.startswith("publish")]


out, code, asked = on_github(live=False)
assert code == 0 and not asked and out.count("would run: npm publish") == 5, out
out, code, asked = on_github()
assert code == 0 and len(asked) == 5 and "knoxpo-auris-0.1.0.tgz" in asked[-1], (code, asked)
assert all(line.endswith(" --registry https://npm.pkg.github.com --tag latest") for line in asked), asked
# One that is there is left alone. With other contents, it is named, and so is one that GitHub refuses.
file = release.npm_github() / release.tgz_name("@knoxpo/auris", "0.1.0")
same = "sha512-" + base64.b64encode(hashlib.sha512(file.read_bytes()).digest()).decode()
out, code, asked = on_github(ON_PACKAGES="@knoxpo/auris@0.1.0", DIST=json.dumps({"integrity": same}))
assert code == 0 and len(asked) == 4 and "@knoxpo/auris 0.1.0 is on GitHub already" in out, out
out, code, asked = on_github(ON_PACKAGES="@knoxpo/auris@0.1.0", DIST=json.dumps({"integrity": "sha512-x"}))
assert "with other contents" in code and len(asked) == 4, code
out, code, asked = on_github(REFUSED="linux-x64")
assert "GitHub did not take @knoxpo/auris-linux-x64" in code and len(asked) == 5, code
on_github(live=False)

# The crates: only the product, each after those that it needs. What is only for tests stays here.
packages = registries.product(here.parent)
order = [package["name"] for package in packages]
assert registries.problems(here.parent, packages) == [] and order[-1] in ("auris-os", "auris-cli"), order
assert not {"auris-mock-indicator", "auris-bootloader-esp32", "auris"} & set(order) and "auris-device" in order
for package in packages:
    assert all(order.index(d["name"]) < order.index(package["name"]) for d in package["dependencies"] if d["name"] in order)
wrong = [{**packages[0], "description": None, "manifest_path": str(here.parent / "testing/x/Cargo.toml"),
          "dependencies": [dict(name=name, path="x", kind=kind, req=req) for name, kind, req in
                           (("left-out", None, "*"), ("for-tests", "dev", "*"), ("both", "dev", "^1"))]}]
found = "\n".join(registries.problems(here.parent, wrong))
assert "is in testing/x" in found and "has no description" in found and "for-tests" not in found, found
assert "needs left-out, which is not published" in found and "needs both, which" in found, found


# crates.io is a dictionary here, and Cargo a function that takes a crate or gives an answer.
def crate(name, version="1.0.0", **files):
    data = io.BytesIO()
    with tarfile.open(fileobj=data, mode="w:gz") as tar:
        for file, text in files.items():
            info = tarfile.TarInfo(f"{name}-{version}/{file}")
            info.size = len(text)
            tar.addfile(info, io.BytesIO(text.encode()))
    (work / f"{name}.crate").write_bytes(data.getvalue())
    return data.getvalue()


home, there, answers, uploaded, waited = "https://example.com/ours", {}, [], [], []
three = [dict(name=name, version="1.0.0", repository=home) for name in ("one", "two", "three")]
packed = {name: crate(name, code=name, **{"Cargo.lock": "1"}) for name in ("one", "two", "three")}


def fake_cargo(root, *args, **options):
    name, answer = args[args.index("-p") + 1], answers.pop(0) if answers else ""
    assert args[0] == "publish" and args[args.index("--registry") + 1] == "crates-io"
    if not answer or answer == "lost":
        uploaded.append(name)
        there[name] = packed[name]
    if answer == "taken":
        there[name] = crate("other", code="new")
    return subprocess.CompletedProcess(args, 1 if answer else 0, "", answer)


real = {name: getattr(registries, name) for name in ("pack", "cargo", "versions", "owners", "fetch", "time")}
registries.pack = lambda root: (root, three, {name: work / f"{name}.crate" for name in packed})
registries.cargo = fake_cargo
registries.versions = lambda name: {"1.0.0": hashlib.sha256(there[name]).hexdigest()} if name in there else None
registries.owners = lambda name: owner.get(name, {1})
registries.fetch = lambda address: there[address.split("/")[-2]]
registries.time = type("Time", (), {"sleep": staticmethod(waited.append)})


def crates_io(live=True, found=(), **now):
    there.clear()
    there.update(now)
    uploaded.clear()
    waited.clear()
    return run(registries.publish_crates, root, live, list(found))


owner = {}
os.environ.pop("CARGO_REGISTRY_TOKEN", None)
out, code = crates_io(live=False)
assert code == 0 and not uploaded and out.count("would publish") == 3 and "Nothing was published" in out, out
assert "no token for crates.io" in crates_io()[1] and not uploaded
os.environ["CARGO_REGISTRY_TOKEN"] = "not a token"
assert crates_io(found=["x"]) == ("in the way: x\n", "release: no crate was published") and not uploaded
assert crates_io()[1] == 0 and uploaded == ["one", "two", "three"]
# What is there is left alone, also if only Cargo's own files differ. Other contents stop everything before it starts.
out, code = crates_io(one=packed["one"], two=crate("other", code="two", **{"Cargo.lock": "2"}))
assert code == 0 and uploaded == ["three"] and "two 1.0.0 is on crates.io already" in out, out
for live in (True, False):
    out, code = crates_io(live=live, two=crate("other", code="new"))
    assert "in the way: two 1.0.0 is on crates.io with other contents" in out and not uploaded and bool(code) == live, out
out, code = crates_io(two=crate("other", code="two", **{"Cargo.toml": "evil"}))
assert "two 1.0.0 is on crates.io with other contents" in out and code and not uploaded, out
# Somebody else owns one that is there, or takes a free name while this goes on.
for owner in ({"two": {2}}, {"two": set()}):
    out, code = crates_io(one=packed["one"], two=packed["two"])
    assert "one may belong to somebody else: one, two" in out and code and not uploaded, out
    out, code = crates_io(one=packed["one"])
    assert "two on crates.io has other owners" in code and uploaded == ["two"], code
owner = {}
answers[:] = ["", "taken"]
out, code = crates_io()
assert "two 1.0.0 is on crates.io now, with contents that are not ours" in code and uploaded == ["one"], code
# Too many at once: it waits and goes on. An answer that got lost is no failure. Any other refusal stops it.
soon = email.utils.format_datetime(datetime.datetime.now(datetime.timezone.utc) + datetime.timedelta(minutes=5), usegmt=True)
answers[:] = ["", f"status 429 Too Many Requests: Please try again after {soon} and see x", "", "lost"]
out, code = crates_io()
assert code == 0 and uploaded == ["one", "two", "three"] and 280 < max(waited) < 310, (out, waited)
assert registries.wait_for("status 429") == 600 and registries.wait_for("status 403") is None
answers[:] = ["", "status 403 Forbidden"]
out, code = crates_io()
assert uploaded == ["one"] and "crates.io did not take two" in code and "goes on from here" in code, code
for name, value in real.items():
    setattr(registries, name, value)

# The draft: a new one, one from an earlier start, one that is public, and no answer from GitHub.
def drafted(on_github, live=True):
    calls.write_text("")
    os.environ["ON_GITHUB"] = on_github
    out, code = run(release.draft, live)
    return out, code, [line for line in calls.read_text().splitlines() if not line.startswith("release view")]


out, code, asked = drafted("")
assert code == 0 and len(asked) == 1 and asked[0].startswith("release create v0.1.0 "), (out, asked)
assert "--draft --verify-tag" in asked[0] and "--prerelease" not in asked[0], asked
assert all(str(path) in asked[0] for path in github.iterdir()) and str(release.notes_file("0.1.0")) in asked[0], asked
assert (root / "target/release-files/notes.md").read_text() == "### Kernel\n\n- What is new.\n"
out, code, asked = drafted("true")
assert code == 0 and len(asked) == 2 and asked[0] == "release edit v0.1.0 --prerelease=false", asked
assert asked[1].startswith("release upload v0.1.0 ") and asked[1].endswith(" --clobber"), asked
assert all(str(path) in asked[1] for path in github.iterdir()), asked
out, code, asked = drafted("false")
assert code == 0 and not asked and "is public already" in out, (out, asked)
out, code, asked = drafted("down")
assert "HTTP 502" in code and not asked, (code, asked)
assert drafted("", live=False)[1:] == (0, [])
os.environ["GITHUB_REF_NAME"] = "v9"
out, code, asked = drafted("")
assert code == "release: no draft was made" and "started on v9" in out and not asked, out
del os.environ["GITHUB_REF_NAME"]

# A preview: another tag on npm, marked on GitHub, and install scripts that know their version.
preview = "0.1.0-preview.1"
prepare(cargo=licensed.replace("0.1.0", preview), tag=f"v{preview}")
assert run(release.check) == (f"version {preview}\n  ready to publish\n", 0)
assert run(release.publish, True)[1] == 0 and len(staged()) == 5
assert all(line.endswith(" --access public --tag preview") for line in staged()), staged()
out, code, asked = drafted("")
assert code == 0 and asked[0].startswith(f"release create v{preview} ") and "--prerelease" not in asked[0], asked
# Without a normal release, the newest preview is the latest one. After that, a preview never is.
assert drafted("true")[2][0] == f"release edit v{preview} --prerelease=false"
both = "# Changelog\n\n## Unreleased\n\n## 0.2.0-preview.1\n\n## 0.1.0\n\n## 0.1.0-preview.1\n"
assert [changelog.has_mark(both, v) for v in ("0.2.0-preview.1", "0.1.0")] == [True, False]
assert not changelog.has_mark(both.replace("## 0.1.0\n\n", ""), "0.2.0-preview.1")
for name, line in (("install.sh", f"\npreview={preview}\n"), ("install.ps1", f"\n    $preview = '{preview}'\n")):
    ours, packed = (root / "scripts" / name).read_text(), (github / name).read_text()
    assert packed.count(line) == 1, name
    assert packed.replace(line, line.replace(preview, "")) == ours, name
package = json.loads(content(npm / release.tgz_name(manifest["name"], preview))["package/package.json"][0])
assert package["version"] == preview and set(package["optionalDependencies"].values()) == {preview}
# A normal release has the scripts as they are, so they bring the latest one.
prepare()
for name in ("install.sh", "install.ps1"):
    assert (github / name).read_bytes() == (root / "scripts" / name).read_bytes()

# The change log: what is under Unreleased becomes the section of a version.
LOG = """# Changelog

Intro.

## Unreleased

### Kernel

- New thing. [More](docs/new.md)

## 0.1.0

Released 14 December 2026.

### Kernel

- First.
"""
assert changelog.problems(LOG) == [] and changelog.write(*changelog.parse(LOG)) == LOG
cut = changelog.cut(LOG, "0.2.0-preview.1")
assert cut == LOG.replace("""## Unreleased
""", f"""## Unreleased

## 0.2.0-preview.1

{changelog.PENDING}

### Install

{changelog.install("0.2.0-preview.1")}
""") and changelog.problems(cut) == [], cut
assert changelog.pending(cut) == ["0.2.0-preview.1"] and changelog.unreleased(cut) == ""
text = changelog.notes(cut, "0.2.0-preview.1")
assert text.startswith("### Install\n") and "Not released" not in text and "download/v0.2.0-preview.1/install.sh" in text
assert f"[More]({changelog.REPOSITORY}/blob/v0.2.0-preview.1/docs/new.md)" in text, text
assert "latest/download/install.sh" in changelog.install("0.2.0") and "preview" not in changelog.install("0.2.0")
# Changes that came after that go into the same section, below the headings that it has.
later = cut.replace("## Unreleased\n", "## Unreleased\n\n### Kernel\n\n- Later.\n\n### Bluetooth\n\n- Other.\n", 1)
folded = changelog.cut(later, "0.2.0-preview.1")
assert "[More](docs/new.md)\n- Later.\n\n### Bluetooth\n\n- Other.\n\n## 0.1.0" in folded, folded
assert folded.count("### Install") == 1 and changelog.unreleased(folded) == ""
# Two branches may each bring the same heading. Everything below both stays, in one part.
twice = "## Unreleased\n\n### Kernel\n\n- A.\n\n### Bluetooth\n\n- B.\n\n### Kernel\n\n- C.\n\n### Kernel\n"
for text, version in ((LOG, "0.2.0"), (cut, "0.2.0-preview.1"), (cut + "\n### Kernel\n\n- D.\n", "0.2.0-preview.1")):
    both = changelog.cut(text.replace("## Unreleased\n", twice, 1), version)
    kernel = changelog.groups(changelog.section(both, version))[1]["Kernel"]
    assert "- A.\n- C." in kernel and changelog.section(both, version).count("### Kernel") == 1, both
    assert "- B." in both and both.count("- First.") == 1 and changelog.problems(both) == [], both
waiting = cut.replace("- New thing. [More](docs/new.md)", "- New thing.\n\n### Bluetooth\n\n- E.\n\n### Kernel\n\n- F.")
both = changelog.cut(waiting.replace("## Unreleased\n", twice, 1), "0.2.0-preview.1")
assert "### Kernel\n\n- New thing.\n- F.\n- A.\n- C.\n\n### Bluetooth\n\n- E.\n- B.\n\n## 0.1.0" in both, both
assert changelog.join("Text.", "- One.") == "Text.\n\n- One."
# The date comes later, and only the first line of that version changes.
dated = changelog.with_status(cut, "0.2.0-preview.1", changelog.released("2027-01-05T12:00:00Z"))
assert dated == cut.replace(changelog.PENDING, "Released 5 January 2027.") and changelog.pending(dated) == []
# A version that was given up cannot be installed.
never = changelog.with_status(cut, "0.2.0-preview.1", changelog.NEVER)
assert "## 0.2.0-preview.1\n\nNever released.\n\n### Kernel\n\n- New thing." in never and "curl" not in never, never
assert changelog.problems(never) == []
# Only links change in the notes, and not code that looks like one.
code = "`a](b)` and ``a`](b)`` and [t](docs/a.md \"Title\") and [`x`](docs/b.md#c)\n\n```\n[a](b)\n```"
text = changelog.notes(cut.replace("- New thing. [More](docs/new.md)", f"- {code}"), "0.2.0-preview.1")
blob = f"{changelog.REPOSITORY}/blob/v0.2.0-preview.1"
assert code.replace("](docs/", f"]({blob}/docs/") in text, text
assert changelog.linked_files(code) == ["docs/a.md", "docs/b.md"]


def refused(function, *args):
    try:
        function(*args)
    except changelog.Problem as problem:
        return str(problem)
    raise AssertionError("it was not refused")


assert "nothing under" in refused(changelog.cut, cut, "0.3.0")
assert "nothing under" in refused(changelog.cut, LOG.replace("- New thing. [More](docs/new.md)", ""), "0.2.0")
assert "is there already" in refused(changelog.cut, LOG, "0.1.0")
assert "has to be newer than 0.1.0" in refused(changelog.cut, LOG, "0.1.0-preview.1")
assert "no text under `## 0.3.0`" in refused(changelog.notes, LOG, "0.3.0")
for wrong, reason in [
    (LOG.replace("## Unreleased", "## New"), "has to be `## Unreleased`"),
    (LOG.replace("## 0.1.0", "## v0.1.0"), "is not a version"),
    (LOG.replace("## 0.1.0", "## 0.1.0-preview.1") + "\n## 0.1.0\n\nNever released.\n\n### Kernel\n\n- x\n", "not in order"),
    (LOG.replace("### Kernel", "Kernel", 1), "below a heading"),
    (LOG.replace("Released 14 December 2026.", "Soon."), "does not start with a line"),
    (LOG.replace("- First.", ""), "has no changes"),
    (LOG + "\n### Bluetooth\n", "`### Bluetooth` in `## 0.1.0` has nothing below it"),
    (LOG.replace("### Kernel", "### Install", 1), "`prepare` writes that part"),
]:
    assert reason in changelog.problems(wrong)[0] and reason in refused(changelog.cut, wrong, "0.2.0"), reason
assert sorted(["0.1.0", "0.1.0-preview.10", "0.1.0-preview.9", "0.0.9"], key=changelog.order) == \
    ["0.0.9", "0.1.0-preview.9", "0.1.0-preview.10", "0.1.0"]
# The real one.
ours = (here.parent / "CHANGELOG.md").read_text(encoding="utf-8")
assert changelog.problems(ours) == [], changelog.problems(ours)
for heading in changelog.pending(ours):
    assert changelog.install(heading) in changelog.section(ours, heading), "the commands for installing differ"

# Only the version of the workspace changes, with the change log and the commands for a preview.
os.environ["PATH"] = f"{tools}:/usr/bin:/bin"
(tools / "cargo").write_text("#!/bin/sh\n")
(tools / "cargo").chmod(0o755)
for wrong in ("1.2", "1.2.3-preview", "1.2.3-preview.0", "1.2.3-preview.01", "1.2.3-preview.1.2", "1.2.3-Preview.1",
              "1.2.3-rc.1", "1.2.3+preview.1", "1.02.3", "01.2.3", "1.2.00", "v1.2.3", "1.2.3 ", "1.2.3\n", "\u0661.2.3"):
    assert "is not a version such as" in run(release.set_version, wrong)[1], wrong
(root / "CHANGELOG.md").write_text("# Changelog\n\n## Unreleased\n")
assert "nothing under `## Unreleased`" in run(release.set_version, "1.2.3")[1]
assert (root / "Cargo.toml").read_text() == licensed
for new in ("1.2.2", "1.2.3-preview.1", "1.2.3-preview.12", "1.2.3"):
    (root / "CHANGELOG.md").write_text(release.log().replace("## Unreleased\n", "## Unreleased\n\n### Kernel\n\n- x\n"))
    assert run(release.set_version, new)[1] == 0
    assert run(release.notes, new)[1] == 0 and changelog.pending(release.log())[0] == new
    assert (root / "Cargo.toml").read_text() == licensed.replace("0.1.0", new)
page = (root / "docs/install.md").read_text()
assert page.count("/download/v1.2.3-preview.12/") == 2 and "/download/v0.1.0-preview.1/" not in page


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
# Not with print: the key may come while the line below is still printing, and Python refuses a print inside a print.
if how == "monitor": signal.signal(signal.SIGINT, lambda *_: (os.write(1, b"bye"), os._exit(0)))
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
