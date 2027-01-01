"""Tests release_steps.py from the first preview to the second, in a throwaway repository. Its GitHub
is a folder and a stand-in for `gh`. Uses no network, and never the real repository."""
import json, os, shutil, subprocess, sys, tempfile
from pathlib import Path

sys.dont_write_bytecode = True
here = Path(__file__).resolve().parent
sys.path.insert(0, str(here))
import changelog

temporary = tempfile.TemporaryDirectory()
work = Path(temporary.name).resolve()
bare, root, tools, state_file = work / "github.git", work / "repository", work / "tools", work / "state.json"

tools.mkdir()
# Remembers what it was asked to change, and fails once if the test wants that.
(tools / "gh").write_text(f"""#!{sys.executable} -I
import json, sys
path, args = {str(state_file)!r}, sys.argv[1:]
assert args[args.index("--repo") + 1] == {changelog.REPOSITORY.partition("github.com/")[2]!r}
state = json.load(open(path))
what, value = " ".join(args[:2]), lambda name: args[args.index(name) + 1]
if what in ("pr create", "workflow run", "run rerun"):
    state["asked"].append(what)
    if state["fails"] == what:
        state["fails"] = ""
        json.dump(state, open(path, "w"))
        sys.exit("HTTP 502")
if what == "release view":
    if args[2] not in state["releases"]: sys.exit("release not found")
    print(json.dumps(state["releases"][args[2]]))
elif what == "pr list":
    print(json.dumps([one for one in state["requests"] if one["head"] == value("--head")]))
elif what == "pr create":
    assert value("--base") == "main"
    state["requests"].append(dict(head=value("--head"), title=value("--title"), state="OPEN", isCrossRepository=False,
                                  url=f"https://example.com/pull/{{len(state['requests']) + 1}}"))
elif what == "run list":
    print(json.dumps([one for one in state["runs"] if "--commit" not in args and not state.get("hidden")]))
elif what == "workflow run":
    assert value("-f") == "publish=true"
    number = len(state["runs"]) + 1
    state["runs"].append(dict(databaseId=number, headBranch=value("--ref"), headSha="", status="queued", conclusion="",
                              url=f"https://example.com/runs/{{number}}", createdAt=f"2999-01-0{{number}}T00:00:00Z"))
elif what == "run rerun":
    state["runs"][int(args[2]) - 1]["status"] = "queued"
elif what == "secret list":
    assert value("--env") == "release"
    print(json.dumps(state["secrets"]))
else:
    sys.exit(f"unexpected: {{args}}")
json.dump(state, open(path, "w"))
""")
(tools / "cargo").write_text("#!/bin/sh\n[ ! -e \"$CARGO_FAILS\" ]\n")
(tools / "sleep").write_text("#!/bin/sh\n")
# Git reaches GitHub by SSH, which is a folder here. It says where it was sent.
(tools / "ssh").write_text(f"""#!/bin/sh
case "$1 $2" in
  *@github.com\\ git-*\\ \\'knoxpo/auris-micro-os.git\\') exec "${{2%% *}}" '{bare}' ;;
  *) echo "unexpected: $*" >&2; exit 1 ;;
esac
""")
for tool in ("gh", "cargo", "sleep", "ssh"):
    (tools / tool).chmod(0o755)

(work / "gitconfig").write_text(f"""[user]
  name = test
  email = test@example.com
[init]
  defaultBranch = main
""")
env = {"PATH": f"{tools}:{os.environ['PATH']}", "HOME": str(work), "GIT_CONFIG_GLOBAL": str(work / "gitconfig"),
       "GIT_CONFIG_NOSYSTEM": "1", "GIT_SSH": str(tools / "ssh"), "GIT_SSH_VARIANT": "simple", "CARGO_FAILS": str(work / "cargo-fails")}


def git(*args, cwd=root):
    return subprocess.run(["git", *args], cwd=cwd, env=env, check=True, capture_output=True, text=True).stdout.strip()


def state(**changes):
    now = {**json.loads(state_file.read_text()), **changes}
    state_file.write_text(json.dumps(now))
    return now


def refs():
    return git("for-each-ref", "--format=%(refname) %(objectname)", cwd=bare)


def step(*args, answer="yes\n", ends=0):
    """Runs one of the two commands. Nothing may change here, or on GitHub without a yes."""
    before, head = (refs(), len(state()["asked"])), git("rev-parse", "HEAD")
    said = subprocess.run([sys.executable, "-I", str(root / "scripts/release_steps.py"), *args], cwd=work, env=env,
                          input=answer, capture_output=True, text=True, timeout=120)
    text = said.stdout + said.stderr
    assert (said.returncode != 0) == bool(ends) and "Traceback" not in text, text
    if "yes" not in answer:
        assert (refs(), len(state()["asked"])) == before, text
    assert git("rev-parse", "HEAD") == head, text
    assert git("worktree", "list").count("\n") == 0, text
    return text


def merge(branch):
    """What the owner does on GitHub, and then here."""
    git("fetch", "-q", "origin")
    git("merge", "-q", "--no-ff", "-m", f"Merge {branch}", f"origin/{branch}")
    git("push", "-q", "origin", "main")
    now = state()
    for request in now["requests"]:
        if request["head"] == branch:
            request["state"] = "MERGED"
    state(**now)


def add_change(line, heading="Kernel"):
    path = root / "CHANGELOG.md"
    path.write_text(path.read_text().replace("## Unreleased\n", f"## Unreleased\n\n### {heading}\n\n- {line}\n", 1))
    git("commit", "-qam", line)
    git("push", "-q", "origin", "main")


def file_of(branch, name):
    return git("show", f"refs/heads/{branch}:{name}", cwd=bare)


# A repository that is prepared for its first preview, as main is.
git("init", "-q", "--bare", str(bare), cwd=work)
for name in ("scripts/release.py", "scripts/changelog.py", "scripts/registries.py", "scripts/release_steps.py", "scripts/install.sh",
             "scripts/install.ps1", "npm/auris/package.json", "npm/auris/README.md", "README.md", "docs/install.md"):
    (root / name).parent.mkdir(parents=True, exist_ok=True)
    shutil.copy(here.parent / name, root / name)
FIRST, SECOND = "0.1.0-preview.1", "0.1.0-preview.2"
(root / "LICENSE").write_text("test")
(root / "Cargo.lock").write_text("")
(root / "Cargo.toml").write_text(f'[workspace.package]\nversion = "{FIRST}"\nlicense = "TEST"\n'
                                 f'[workspace.dependencies]\nauris-a = {{ path = "a", version = "={FIRST}" }}\n')
(root / "docs/install.md").write_text(f"get {changelog.REPOSITORY}/releases/download/v{FIRST}/install.sh\n")
(root / "CHANGELOG.md").write_text(changelog.cut("# Changelog\n\n## Unreleased\n\n### Kernel\n\n- One.\n", FIRST))
git("init", "-q")
git("add", ".")
git("commit", "-qm", "Begin")
git("remote", "add", "origin", "git@github.com:knoxpo/auris-micro-os.git")
git("push", "-q", "-u", "origin", "main")
state_file.write_text(json.dumps(dict(asked=[], fails="", releases={}, requests=[], runs=[], secrets=[])))

# Each thing that is in the way stops both, before any question.
(root / "new").write_text("")
for command in ("prepare", "publish"):
    assert "not committed" in step(command, ends=1)
(root / "new").unlink()
git("commit", "-q", "--allow-empty", "-m", "Only here")
assert "not the newest main" in step("publish", ends=1)
git("reset", "-q", "--hard", "origin/main")
for wrong in ("git@github.com:other/auris-micro-os.git", "https://me:s3c/ret@github.com/other/auris-micro-os.git",
              "https://me:s3cret@example.com/knoxpo/auris-micro-os.git", "https://example.com/github.com/knoxpo/auris-micro-os",
              str(bare)):
    git("config", "remote.origin.url", wrong)
    text = step("publish", ends=1)
    assert "origin is " in text and "knoxpo/auris-micro-os on GitHub" in text and "s3c" not in text, text
git("config", "remote.origin.url", "git@github.com:knoxpo/auris-micro-os.git")
git("config", "remote.origin.pushurl", "https://me:s3cret@github.com/other/auris-micro-os.git")
text = step("publish", ends=1)
assert "origin pushes to https://github.com/other/auris-micro-os.git, and not" in text, text
git("config", "--unset", "remote.origin.pushurl")
assert "no NPM_TOKEN" in step("publish", ends=1)
state(secrets=[dict(name="NPM_TOKEN", updatedAt="2020-01-01T00:00:00Z")])
assert "Next: scripts/release.sh publish" in step("prepare", FIRST)
assert f"Enter takes {FIRST}" in step("prepare", answer="\n")

# A change that came after the version was prepared gets into its section, by a pull request.
add_change("Late.")
assert "changes under Unreleased" in step("publish", ends=1)
assert "Nothing was changed" in step("prepare", FIRST, answer="no\n", ends=1)
step("prepare", FIRST)
assert "- One.\n- Late." in file_of(f"release/{FIRST}", "CHANGELOG.md")
# If main gets more while the pull request is open, it says so, until that is in it or it is closed.
add_change("Later.", "Bluetooth")
text = step("prepare", FIRST, answer="", ends=1)
assert "main has got more" in text and "\n- Later.\n" in text and "- Late." not in text and "pull/1" in text, text
now = state()
now["requests"][0]["state"] = "CLOSED"
state(**now)
text = step("prepare", FIRST)
assert f"new branch release/{FIRST}-2" in text and "- Later." in text, text
assert "- One.\n- Late.\n\n### Bluetooth\n\n- Later." in file_of(f"release/{FIRST}-2", "CHANGELOG.md")
merge(f"release/{FIRST}-2")
# A link to nothing is found while it can still be corrected.
add_change("[Gone](docs/gone.md)")
for command in ("prepare", "publish"):
    assert "a link names docs/gone.md, which is not" in step(command, ends=1)
git("revert", "--no-edit", "HEAD")
git("push", "-q", "origin", "main")

# The first release. Without a yes nothing happens, also without a terminal.
for answer in ("no\n", "\n", ""):
    text = step("publish", answer=answer, ends=1)
    assert "Nothing was changed" in text and f"Make the tag v{FIRST}" in text and "may have expired" in text, text
    assert "no token for crates.io" in text, text
state(secrets=[*state()["secrets"], dict(name="CARGO_REGISTRY_TOKEN", updatedAt="2020-01-01T00:00:00Z")])
text = step("publish", answer="no\n", ends=1)
assert "The crates.io token was stored on 2020-01-01, a week" in text and "no token for" not in text, text
assert "- Late." in text and "Not released yet" not in text, text
# It stops after the tag, and goes on from there.
state(fails="workflow run")
assert "Start the same command again" in step("publish", ends=1)
assert git("rev-parse", f"v{FIRST}", cwd=bare) == git("rev-parse", "HEAD")
assert not state()["runs"]
# Meanwhile main goes on. The tag stays where it is.
tagged = git("rev-parse", "HEAD")
add_change("Two.")
text = step("publish", answer="no\n", ends=1)
assert "there is no run for it yet" in text and "actions/workflows/release.yml" in text, text
# GitHub can take a while to list a run.
state(hidden=True)
text = step("publish")
assert "does not show the run yet" in text and "a second one" in text, text
state(hidden=False, runs=[])
text = step("publish")
assert "The run: https://example.com/runs/1" in text, text
assert "approve the job `publish`: https://example.com/runs/1" in text and "Publish the draft" not in text, text
assert git("rev-parse", f"v{FIRST}", cwd=bare) == tagged
# While it runs, and when it is done, there is nothing to ask.
asked = state()["asked"]
assert "is running" in step("publish", answer="")
runs = state()["runs"]
runs[0].update(status="completed", conclusion="failure")
state(runs=runs)
assert "Nothing was changed" in step("publish", answer="no\n", ends=1)
assert "What you do next" in step("publish") and state()["asked"] == [*asked, "run rerun"]
draft = dict(isDraft=True, isPrerelease=True, publishedAt=None, url="https://example.com/draft")
runs[0].update(conclusion="success")
state(runs=runs, releases={f"v{FIRST}": draft})
text = step("publish", answer="")
assert "waits as a draft" in text and "Publish the draft" in text and "Correct this now" not in text, text
state(releases={f"v{FIRST}": {**draft, "isPrerelease": False}})
text = step("publish", answer="")
assert "does not have the mark *Set as a pre-release*" in text and "https://example.com/draft, *Edit*, tick" in text, text
state(releases={f"v{FIRST}": draft})
assert "waits as a draft" in step("prepare", SECOND, ends=1)

# The release is out, so its date gets into the change log, by a pull request.
out = dict(isDraft=False, isPrerelease=True, publishedAt="2027-01-05T12:00:00Z", url="https://example.com/out")
# If npm refused the packages, that comes first. A no leads on to the date.
runs[0].update(conclusion="failure")
state(runs=runs, releases={f"v{FIRST}": {**out, "isPrerelease": False}})
text = step("publish", answer="no\nno\n", ends=1)
assert "Correct this now" in text and "did not succeed" in text and "https://example.com/runs/1" in text, text
assert text.index("Start the jobs that failed again") < text.index("Write \"Released 5 January 2027.\""), text
state(releases={f"v{FIRST}": out})
asked = state()["asked"]
text = step("publish")
assert state()["asked"] == [*asked, "run rerun"] and "Released 5 January" not in text, text
text = step("publish", answer="")
assert "is still running" in text and "https://example.com/runs/1" in text, text
secrets = state()["secrets"]
state(runs=runs, secrets=[])
text = step("publish", answer="no\n", ends=1)
assert "no NPM_TOKEN" in text and "Start the jobs" not in text and "Released 5 January 2027." in text, text
runs[0].update(conclusion="success")
state(runs=runs, secrets=secrets)
state(fails="pr create")
assert "Start the same command again" in step("publish", ends=1)
text = step("publish")
assert "Open a pull request" in text and "Push" not in text and "Commit" not in text, text
dated = file_of(f"release/{FIRST}-date", "CHANGELOG.md")
assert f"## {FIRST}\n\nReleased 5 January 2027.\n" in dated and changelog.PENDING not in dated
assert "https://example.com/pull/3" in step("publish", answer="") and len(state()["requests"]) == 3

# Or the next version brings the date, if that pull request was not merged.
offers = step("prepare", answer="\nno\n", ends=1)
assert f"could be {SECOND} or 0.1.0" in offers and f"Enter takes {SECOND}" in offers, offers
assert "is older than" in step("prepare", "0.0.9", ends=1)
assert "has a tag already" in step("prepare", FIRST, ends=1)
assert "is not a version" in step("prepare", "1.0", ends=1)
(work / "cargo-fails").write_text("")
step("prepare", SECOND, ends=1)
(work / "cargo-fails").unlink()
assert f"release/{SECOND}" not in git("branch", "--all") + refs()
# It stops at the push, then at the pull request, and goes on each time.
hook = bare / "hooks/pre-receive"
hook.write_text("#!/bin/sh\nexit 1\n")
hook.chmod(0o755)
assert "`git push origin" in step("prepare", SECOND, ends=1)
hook.unlink()
state(fails="pr create")
text = step("prepare", SECOND, ends=1)
assert "Push" in text and "Change the version" not in text and "- Two." in text, text
text = step("prepare", SECOND)
assert "Push" not in text and "https://example.com/pull/4" in text and "- Two." in text, text
assert "https://example.com/pull/4" in step("prepare", SECOND, answer="") and len(state()["requests"]) == 4
prepared = file_of(f"release/{SECOND}", "CHANGELOG.md")
assert changelog.problems(prepared) == [] and changelog.pending(prepared) == [SECOND]
assert "Released 5 January 2027." in prepared and "- Two." in changelog.section(prepared, SECOND)
assert f'version = "{SECOND}"' in file_of(f"release/{SECOND}", "Cargo.toml")
assert 'path = "a", version = "=' + SECOND + '" }' in file_of(f"release/{SECOND}", "Cargo.toml")
assert f"/download/v{SECOND}/" in file_of(f"release/{SECOND}", "docs/install.md")
assert git("log", "-1", "--format=%B", f"release/{SECOND}", cwd=bare) == f"Prepare {SECOND}"
merge(f"release/{SECOND}")

# A branch from before the newest changes is not pushed. A new one is made from the newest main.
add_change("Three.")
hook.write_text("#!/bin/sh\nexit 1\n")
hook.chmod(0o755)
step("prepare", SECOND, ends=1)
hook.unlink()
stopped = git("rev-parse", f"release/{SECOND}-2")
add_change("Four.")
text = step("prepare", SECOND)
assert f"new branch release/{SECOND}-3" in text and "- Four." in text and "- Three." in text, text
assert git("rev-parse", f"release/{SECOND}-2") == stopped and f"release/{SECOND}-2" not in refs()
merge(f"release/{SECOND}-3")

# A version that was given up says so. Its name on GitHub is not used again.
step("publish")
assert len(state()["runs"]) == 2
add_change("Five.")
assert "is still running" in step("prepare", "0.1.0", ends=1)
runs = state()["runs"]
runs[1].update(status="completed", conclusion="cancelled")
state(runs=runs)
assert "no public release of it" in step("prepare", "0.1.0")
given_up = file_of("release/0.1.0", "CHANGELOG.md")
assert f"## {SECOND}\n\nNever released.\n\n### Kernel\n" in given_up and "latest/download/install.sh" in given_up
assert f"download/v{SECOND}" not in given_up
assert f"/download/v{SECOND}/" in file_of("release/0.1.0", "docs/install.md")
assert "gh pr merge" not in " ".join(state()["asked"])
print("ok    release_steps.py")
