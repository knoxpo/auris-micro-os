"""The two other places where a release goes: crates.io and GitHub Packages. scripts/release.py uses this,
and docs/releasing.md says how.

Which crates go to crates.io is decided in the Cargo.toml of each: `publish = ["crates-io"]`. They are packed
from a copy of the repository in target/crates, where two things differ. A file from outside a crate that the
crate builds in is copied into it, because a packed crate holds only its own folder. And the `auris` command
is a release there, as the one from the release page.

A version on crates.io can never be replaced or deleted. So everything is checked before the first upload,
and what is there already is compared and left alone."""
import base64, datetime, email.utils, graphlib, hashlib, io, json, os, re, shutil, subprocess, sys, tarfile
import tempfile, time, urllib.error, urllib.request
from pathlib import Path

CRATES_IO = "crates-io"
GITHUB_PACKAGES = "https://npm.pkg.github.com"
# Nothing from testing/ or examples/ may be published, whatever its Cargo.toml says.
PRODUCT = ("crates", "drivers", "ports", "tools")
OUTSIDE = re.compile(r'(include_(?:str|bytes)!\(\s*")((?:\.\./)+[^"]+)("\s*\))')
DEVELOPMENT, RELEASED = 'option_env!("AURIS_RELEASE")', 'Some(env!("CARGO_PKG_VERSION"))'
# They can differ although the crate is the same: they name the newest versions of other crates, and the commit.
WRITTEN_BY_CARGO = {"Cargo.lock", ".cargo_vcs_info.json"}


def fail(text):
    sys.exit(f"release: {text}")


def cargo(root, *args, toolchain=None, **options):
    program = shutil.which("cargo") or fail("cargo is not in PATH. Run `. scripts/env.sh` first")
    return subprocess.run([program, *([f"+{toolchain}"] if toolchain else []), *args], cwd=root, **options)


# Which crates, and in which order.

def product(root):
    """The packages for crates.io from `cargo metadata`, each after those that it needs."""
    said = cargo(root, "metadata", "--format-version", "1", "--no-deps", "--locked", capture_output=True, text=True)
    if said.returncode:
        fail(f"cargo does not say which crates there are: {said.stderr.strip()}")
    found = {p["name"]: p for p in json.loads(said.stdout)["packages"] if CRATES_IO in (p["publish"] or [])}
    needs = {name: sorted({d["name"] for d in package["dependencies"]} & set(found)) for name, package in found.items()}
    return [found[name] for name in graphlib.TopologicalSorter(dict(sorted(needs.items()))).static_order()]


def folder_of(root, package):
    return Path(package["manifest_path"]).resolve().parent.relative_to(Path(root).resolve())


def problems(root, packages):
    """What crates.io would refuse, or what must not go there."""
    found = []
    ours = {package["name"] for package in packages}
    for package in packages:
        name = package["name"]
        if folder_of(root, package).parts[0] not in PRODUCT:
            found.append(f"{name} is in {folder_of(root, package)}, and only crates in {', '.join(PRODUCT)} are published")
        found += [f"{name} has no {field} in its Cargo.toml" for field in ("description", "license", "repository")
                  if not package[field]]
        for needed in package["dependencies"]:
            # Cargo leaves out one for tests that has no version. Any other has to be on crates.io too.
            if needed.get("path") and needed["name"] not in ours and not (needed["kind"] == "dev" and needed["req"] == "*"):
                found.append(f"{name} needs {needed['name']}, which is not published")
    return found


# Packing.

def bring_in(folder):
    """Copies each file from outside that the code of a crate builds in, and changes the code to match."""
    for path in sorted((folder / "src").rglob("*.rs")):
        def inside(found):
            file = Path(os.path.normpath(path.parent / found[2]))
            if file.is_relative_to(folder):
                return found[0]
            # A name such as Cargo.toml would have a meaning for Cargo.
            name = "_".join(part for part in file.relative_to(folder.parent.parent).parts if part != "..") + ".txt"
            (folder / "outside").mkdir(exist_ok=True)
            shutil.copyfile(file, folder / "outside" / name)
            return found[1] + Path(os.path.relpath(folder / "outside" / name, path.parent)).as_posix() + found[3]
        text = path.read_text(encoding="utf-8")
        changed = OUTSIDE.sub(inside, text)
        if changed != text:
            path.write_bytes(changed.encode())


def pack(root):
    """Packs all crates, and returns the copy, the packages in order and the file of each."""
    copy = Path(root) / "target/crates/source"
    shutil.rmtree(copy, ignore_errors=True)
    names = subprocess.run(["git", "ls-files", "-z"], cwd=root, check=True, capture_output=True).stdout.decode()
    for name in filter(None, names.split("\0")):
        if (Path(root) / name).is_file():
            (copy / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(Path(root) / name, copy / name)
    packages = product(copy)
    wrong = problems(copy, packages)
    if wrong:
        fail("these crates cannot be published:\n" + "\n".join(f"  - {reason}" for reason in wrong))
    for package in packages:
        folder = copy / folder_of(copy, package)
        bring_in(folder)
        if not (folder / "LICENSE-MIT").exists():
            shutil.copyfile(copy / "LICENSE", folder / "LICENSE")
    main = copy / "tools/cli/src/main.rs"
    text = main.read_text(encoding="utf-8")
    if text.count(DEVELOPMENT) != 1:
        fail("tools/cli/src/main.rs does not say in one place whether the command is a release")
    main.write_bytes(text.replace(DEVELOPMENT, RELEASED).encode())
    out = Path(root) / "target/crates/build"
    shutil.rmtree(out / "package", ignore_errors=True)
    chosen = [word for package in packages for word in ("-p", package["name"])]
    # `test_crates` compiles them. Cargo's own check cannot, because some are only for the ESP32.
    said = cargo(copy, "package", "--locked", "--no-verify", "--quiet", "--registry", CRATES_IO,
                 "--target-dir", str(out), *chosen)
    if said.returncode:
        fail("cargo could not pack the crates")
    files = {p["name"]: out / "package" / f"{p['name']}-{p['version']}.crate" for p in packages}
    return copy, packages, files


# Testing.

def test_crates(root, version, toolchain=None):
    """Builds the command and a program from the packed crates alone. With the toolchain for the ESP32, the
    program is one for the board, and otherwise one for this computer."""
    _, packages, files = pack(root)
    with tempfile.TemporaryDirectory() as work:
        work = Path(work).resolve()
        patch = "\n[patch.crates-io]\n"
        for package in packages:
            with tarfile.open(files[package["name"]]) as crate:
                crate.extractall(work)
            patch += f'{package["name"]} = {{ path = {json.dumps(str(work / files[package["name"]].stem))} }}\n'
        out = str(Path(root) / "target/crates/test")
        program = work / "program"
        head = '[package]\nname = "program"\nversion = "0.1.0"\nedition = "2024"\n[workspace]\n[dependencies]\n'
        system = f'auris = {{ package = "auris-os", version = "={version}", features = '
        (program / "src").mkdir(parents=True)
        if toolchain:
            shutil.copytree(Path(root) / "examples/esp32/hello", program, dirs_exist_ok=True)
            others = [p for p in packages if p["name"].endswith("-esp32")]
            text = head + system + '["esp32"] }\n'
            args = ["--release", "--target", "xtensa-esp32-none-elf", "-Zbuild-std=core,alloc",
                    "--config", str(Path(root) / "scripts/esp32.toml")]
            patch = '\n[profile.release]\nopt-level = "s"\nlto = "fat"\ncodegen-units = 1\n' + patch
        else:
            (program / "src/lib.rs").write_text("pub use auris::Duration;\n")
            # These four start the chip, so they build only for it.
            others = [p for p in packages if not re.search(r"-(kernel|radio|runtime|start)-esp32$|-cli$|-os$", p["name"])]
            text = head + system + '["async", "clock", "light-sleep", "log", "schedule", "shell"] }\n'
            args = []
        text += "".join(f'{p["name"]} = "={p["version"]}"\n' for p in others)
        (program / "Cargo.toml").write_text(text + patch)
        shutil.copyfile(Path(root) / "Cargo.lock", program / "Cargo.lock")
        if cargo(root, "build", "--quiet", "--manifest-path", str(program / "Cargo.toml"), "--target-dir", out,
                 *args, toolchain=toolchain).returncode:
            fail("a program does not build with the packed crates")
        print(f"crates: a program {'for the ESP32' if toolchain else 'for this computer'} builds from the packed files")
        if toolchain:
            return
        command = work / files["auris-cli"].stem
        with open(command / "Cargo.toml", "a") as manifest:
            manifest.write("\n[workspace]\n" + patch)
        # `--root` keeps it out of the home folder.
        if cargo(root, "install", "--quiet", "--debug", "--path", str(command), "--root", str(work / "installed"),
                 "--target-dir", out).returncode:
            fail("the command does not install from its packed crate")
        name = "auris.exe" if os.name == "nt" else "auris"
        said = subprocess.run([str(work / "installed/bin" / name), "--version"], capture_output=True, text=True)
        if said.stdout.strip() != f"auris {version}":
            fail(f"the command from crates.io has to print `auris {version}`, and gave: {said.stdout + said.stderr}")
        print(f"crates: cargo install gives auris {version}")


# Asking crates.io.

def fetch(address):
    """What is at an address, or None if there is nothing."""
    request = urllib.request.Request(address, headers={"User-Agent": "release-script"})
    try:
        with urllib.request.urlopen(request, timeout=30) as answer:
            return answer.read()
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return None
        fail(f"{address} answered {error.code}")
    except OSError as error:
        fail(f"could not reach {address}: {error}")


def versions(name):
    """The versions of a crate on crates.io, each with the SHA-256 of its file. None if nobody has the name."""
    index = fetch(f"https://index.crates.io/{name[:2]}/{name[2:4]}/{name}")
    if index is None:
        return None
    return {one["vers"]: one["cksum"] for one in map(json.loads, index.decode().splitlines())}


def owners(name):
    """The accounts that may publish a crate. The text in a crate proves nothing, because its author chooses it."""
    time.sleep(1)  # crates.io asks for one request a second at most.
    answer = fetch(f"https://crates.io/api/v1/crates/{name}/owners")
    return {one["id"] for one in json.loads(answer)["users"]} if answer else set()


def contents(data):
    """The files of a packed crate that people write. The first folder has the version in its name."""
    with tarfile.open(fileobj=io.BytesIO(data)) as crate:
        files = {member.name.split("/", 1)[1]: crate.extractfile(member).read() for member in crate if member.isfile()}
    return {name: data for name, data in files.items() if name not in WRITTEN_BY_CARGO}


def is_ours(name, version, checksum, path):
    """Whether crates.io has the same contents in this version as our file."""
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() == checksum:
        return True
    published = fetch(f"https://static.crates.io/crates/{name}/{name}-{version}.crate")
    return bool(published) and hashlib.sha256(published).hexdigest() == checksum and contents(published) == contents(data)


def look_up(packages, files):
    """Which crates are there already in this version, who owns all that are there, and what is wrong."""
    there, wrong, owned = set(), [], {}
    for package in packages:
        name, version = package["name"], package["version"]
        known = versions(name)
        if known is None:
            continue
        owned[name] = owners(name)
        if version in known:
            there.add(name)
            if not is_ours(name, version, known[version], files[name]):
                wrong.append(f"{name} {version} is on crates.io with other contents. A version cannot be replaced, "
                             "so this one needs a new number")
    first = next(iter(owned.values()), None)
    if any(not one or one != first for one in owned.values()):
        wrong.append(f"not all of these crates on crates.io have the same owners, so one may belong to somebody else: "
                     f"{', '.join(owned)}")
    return there, wrong, first


# Publishing on crates.io.

def wait_for(said):
    """How many seconds crates.io wants us to wait, or None if it refused for another reason."""
    if "429" not in said and "too many" not in said:
        return None
    until = re.search(r"try again after (.+? GMT)", said)
    if not until:
        return 600
    left = email.utils.parsedate_to_datetime(until[1]) - datetime.datetime.now(datetime.timezone.utc)
    return min(max(left.total_seconds(), 0) + 5, 900)


def upload(copy, name, version, path):
    """Uploads one crate. Waits as long as crates.io says if there were too many. Somebody else could take a free
    name in the meantime, so what is there afterwards has to be ours."""
    while True:
        said = cargo(copy, "publish", "--locked", "--no-verify", "--registry", CRATES_IO, "-p", name,
                     capture_output=True, text=True)
        print(said.stderr, end="", flush=True)
        # The next crate may need this one, so it has to be in the index. The answer to an upload that worked can
        # also get lost, and then the index still knows it.
        for _ in range(60 if said.returncode == 0 else 1):
            known = versions(name) or {}
            if version in known:
                if not is_ours(name, version, known[version], path):
                    fail(f"{name} {version} is on crates.io now, with contents that are not ours. Do not go on "
                         "before you know who published it")
                return
            time.sleep(10)
        if said.returncode == 0:
            fail(f"crates.io took {name}, and does not list it after 10 minutes. Start this job again later")
        seconds = wait_for(said.stderr)
        if seconds is None:
            fail(f"crates.io did not take {name}. What went before it is published. Start this job again, and it goes "
                 "on from here")
        print(f"crates.io takes a few new crates at a time. Going on in {seconds / 60:.0f} minutes", flush=True)
        time.sleep(seconds)


def publish_crates(root, live, found):
    """Publishes what is not there yet. `found` is what else is in the way of the release."""
    for reason in found:
        print(f"in the way: {reason}")
    if live and found:
        fail("no crate was published")
    if live and not os.environ.get("CARGO_REGISTRY_TOKEN"):
        fail("there is no token for crates.io. No crate was published")
    copy, packages, files = pack(root)
    there, wrong, owned = look_up(packages, files)
    for reason in wrong:
        print(f"in the way: {reason}")
    if live and wrong:
        fail("no crate was published")
    for package in packages:
        name, version = package["name"], package["version"]
        if name in there:
            print(f"{name} {version} is on crates.io already")
        elif live:
            upload(copy, name, version, files[name])
            now = owners(name)
            owned = owned or now
            if not now or now != owned:
                fail(f"{name} on crates.io has other owners than the crates before it. Do not go on before you know why")
            print(f"published {name} {version}", flush=True)
        else:
            print(f"would publish {name} {version}, {files[name].stat().st_size / 1000:.0f} kB")
    print(f"all {len(packages)} crates are on crates.io" if live else
          f"This was a dry run of {len(packages)} crates. Nothing was published.")


# GitHub Packages.

def package_for_github(data, scope, owner, write):
    """The same npm package below the name of the owner on GitHub, because GitHub takes no other."""
    files = []
    with tarfile.open(fileobj=io.BytesIO(data)) as tar:
        for member in tar.getmembers():
            files.append((member.name, tar.extractfile(member).read(), member.mode))
    out = []
    for name, content, mode in files:
        if name == "package/package.json":
            manifest = json.loads(content.decode().replace(f"{scope}/", f"{owner}/"))
            manifest["publishConfig"] = {"registry": GITHUB_PACKAGES}
            content = (json.dumps(manifest, indent=2) + "\n").encode()
        out.append((name, content, mode))
    write(out)


def on_github(npm, name, version):
    """What GitHub says about a published version, or None if it does not know it or does not say."""
    said = subprocess.run([npm, "view", f"{name}@{version}", "dist", "--json", "--registry", GITHUB_PACKAGES],
                          capture_output=True, text=True)
    try:
        return json.loads(said.stdout) if said.returncode == 0 else None
    except ValueError:
        return None


def publish_github(files, version, tag, live, found):
    """Publishes npm packages on GitHub. `files` has the file of each name, the launcher last."""
    found = found + [f"{path.name} is missing" for path in files.values() if not path.exists()]
    for reason in found:
        print(f"in the way: {reason}")
    npm = shutil.which("npm")
    if live and (found or not npm):
        fail("nothing was published on GitHub" + ("" if found else ", because npm is not in PATH"))
    refused = []
    for name, path in files.items():
        command = ["publish", str(path), "--registry", GITHUB_PACKAGES, "--tag", tag]
        if not live:
            print(f"would run: npm {' '.join(command)}", flush=True)
            continue
        there = on_github(npm, name, version)
        if there is None:
            if subprocess.run([npm, *command]).returncode:
                refused.append(name)
            continue
        ours = "sha512-" + base64.b64encode(hashlib.sha512(path.read_bytes()).digest()).decode()
        if there.get("integrity", ours) != ours:
            refused.append(f"{name}, which is there with other contents")
        else:
            print(f"{name} {version} is on GitHub already")
    if refused:
        fail(f"GitHub did not take {', '.join(refused)}")
    print(f"all {len(files)} packages of {version} are on GitHub" if live else
          "This was a dry run. Nothing was published on GitHub.")
