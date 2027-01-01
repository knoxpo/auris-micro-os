"""Makes a release in two steps. Start it with scripts/release.sh, and see docs/releasing.md.

  scripts/release.sh prepare [X.Y.Z]   set the version, move what is under Unreleased in CHANGELOG.md
                                       into its section, and open a pull request with that.
                                       A preview is X.Y.Z-preview.N. Without a version, it suggests one
  scripts/release.sh publish           after the merge: push the tag, and start the release workflow.
                                       Once the release is out: put its date into CHANGELOG.md

Both first check everything, show what they will do, and ask. Both can be started again at any
point, and go on from there. They never merge, approve, handle a token, or delete a branch or a tag.
The workflow makes the release public once you approve its last job.
"""
import datetime, itertools, json, re, shutil, subprocess, sys, tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import changelog, release
from release import fail, git

REPOSITORY = changelog.REPOSITORY
SLUG = "/".join(REPOSITORY.split("/")[-2:])
WORKFLOW = f"{REPOSITORY}/actions/workflows/release.yml"
AGAIN = "Start the same command again, and it goes on from here."


# Asking GitHub and Git.

def run(*command, cwd=None):
    """Runs a command that changes something, and shows its output."""
    if subprocess.run(command, cwd=cwd or ROOT).returncode:
        name = " ".join(Path(word).name for word in command[:4] if word != "-I")
        fail(f"`{name}` did not work. {AGAIN}")


def gh(*args):
    """The answer of GitHub, as JSON. None if there is no such release."""
    said = subprocess.run(["gh", *args, "--repo", SLUG], cwd=ROOT, capture_output=True, text=True)
    if said.returncode and "release not found" in said.stderr:
        return None
    if said.returncode:
        fail(f"GitHub did not answer `gh {' '.join(args[:2])}`: {said.stderr.strip()}")
    return json.loads(said.stdout)


def on_github(version):
    """The release or its draft, or None."""
    return gh("release", "view", f"v{version}", "--json", "isDraft,isPrerelease,publishedAt,url")


def on_origin(ref):
    """The commit of a branch or a tag on GitHub, or None."""
    found = dict(reversed(line.split("\t")) for line in git("ls-remote", "origin", ref, f"{ref}^{{}}").splitlines())
    return found.get(f"{ref}^{{}}") or found.get(ref)


def commit_of(ref):
    said = subprocess.run(["git", "rev-parse", "--verify", "--quiet", f"{ref}^{{commit}}"], cwd=ROOT,
                          capture_output=True, text=True)
    return said.stdout.strip() or None


def contains(newer, commit):
    """Whether a commit is part of a newer one, or the same."""
    for one in (newer, commit):
        if not commit_of(one):
            git("fetch", "--quiet", "origin", one)
    return not subprocess.run(["git", "merge-base", "--is-ancestor", commit, newer], cwd=ROOT).returncode


def days_since(time):
    return (datetime.date.today() - datetime.date(*map(int, time[:10].split("-")))).days


def check_origin():
    """Fetches and pushes have to go to the repository that this names everywhere."""
    ours = rf"(https://([^/@]+@)?|ssh://git@|git@)(ssh\.)?github\.com(:[0-9]+)?[:/]{re.escape(SLUG)}(\.git)?/?"
    for push in ([], ["--push"]):
        for address in git("remote", "get-url", "--all", *push, "origin").splitlines():
            if not re.fullmatch(ours, address, re.I):
                # An address can have a password in it.
                shown = re.sub("//.*@", "//", address)
                fail(f"origin {'pushes to' if push else 'is'} {shown}, and not {SLUG} on GitHub")


def look_around():
    """Both steps start from a clean copy of the newest main."""
    if not shutil.which("gh"):
        fail("gh is not in PATH. Install GitHub's command, and run `gh auth login`")
    check_origin()
    if git("status", "--porcelain"):
        fail("there are changes that are not committed. Commit them, or put them aside with `git stash -u`")
    if subprocess.run(["git", "fetch", "--quiet", "origin", "+refs/heads/main:refs/remotes/origin/main"],
                      cwd=ROOT).returncode:
        fail("could not get main from GitHub")
    if commit_of("HEAD") != commit_of("origin/main"):
        fail("this is not the newest main. Run `git switch main && git pull --ff-only`, or "
             "`git switch --detach origin/main` if another folder has main")


def ask(title, steps, stop=True):
    """Shows what will happen, and goes on only after a yes. Without `stop`, it returns the answer."""
    print(f"\n{title}\n")
    for number, step in enumerate(steps, 1):
        print(f"  {number}. {step}")
    try:
        answer = input("\nGo on? Type yes or no: ")
    except EOFError:
        answer = ""
    yes = answer.strip().lower() in ("yes", "y")
    if stop and not yes:
        sys.exit("Nothing was changed.")
    print()
    return yes


# A pull request with one commit, made in a folder of its own, so that this one stays as it is.

def text_at(commit):
    return git("show", f"{commit}:CHANGELOG.md")


def came_later(commit):
    """What main has got under Unreleased since a branch was made from it."""
    if not commit_of(commit):
        git("fetch", "--quiet", "origin", commit)
    base = git("merge-base", "origin/main", commit).strip()
    then, now = (changelog.unreleased(text_at(one)).splitlines() for one in (base, "origin/main"))
    return [line for line in now if line and line not in then and not line.startswith("### ")]


def find_branch(name, late=lambda commit: []):
    """The branch to go on with, its commit here and on GitHub, and its open pull request."""
    for number in itertools.count(1):
        branch = name if number == 1 else f"{name}-{number}"
        requests = gh("pr", "list", "--head", branch, "--state", "all", "--json", "state,url,isCrossRepository")
        requests = [request for request in requests if not request["isCrossRepository"]]
        ours, theirs = commit_of(f"refs/heads/{branch}"), on_origin(f"refs/heads/{branch}")
        opened = [request["url"] for request in requests if request["state"] == "OPEN"]
        # Old branches stay, so a second round needs another name.
        used = not opened and (requests or any(commit and (contains("origin/main", commit) or late(commit))
                                               for commit in (ours, theirs)))
        if not used:
            return branch, ours, theirs, opened[0] if opened else None


def request(what, why):
    """The text of a pull request, with the parts that pull_request_text.py asks for."""
    return (f"## What\n\n{what}\n\n## Why\n\n{why}\n\n## How it was tested\n\n"
            "`scripts/release.sh` made this change. The checks of this pull request test it.")


def propose(name, title, body, change, steps, files, late=lambda commit: [], show=lambda commit: None):
    """Commits what `change` does to a copy of main, pushes it, and opens a pull request. Whatever an
    earlier start has done already is left out. `late` says what main has got since then that the
    branch has to have too. `show` prints what is in the branch, or will be."""
    branch, ours, theirs, url = find_branch(name, late)
    new = not ours and not theirs
    # The branch on GitHub may be further, because somebody has corrected the text there.
    push = new or not theirs or bool(ours and not contains(theirs, ours))
    commit = None if new else ours if push else theirs
    missing = late(commit) if url else []
    if missing:
        fail(f"{url} is open already, but main has got more since then, which is not in it:\n\n" + "\n".join(missing) +
             f"\n\nClose it, and start this again: that makes a new branch from the newest main. Or, to keep what you "
             f"changed there, merge main into {branch}, with these lines in the section of the version")
    if url and not push:
        return url
    show(commit)
    todo = []
    if new:
        if branch != name:
            print(f"The branch {name} is of an earlier start. It stays as it is, and is not used.")
        todo += [*steps, f'Commit that as "{title}" on the new branch {branch}. This folder stays as it is']
    if push:
        todo.append(f"Push {branch} to GitHub")
    if not url:
        todo.append("Open a pull request to main. Nothing is merged")
    ask(f"{title}. This will:", todo)
    if new:
        with tempfile.TemporaryDirectory() as folder:
            copy = Path(folder).resolve() / "auris"
            git("worktree", "add", "--quiet", "--detach", str(copy), "origin/main")
            try:
                change(copy)
                changed = {line[3:] for line in subprocess.run(
                    ["git", "status", "--porcelain"], cwd=copy, check=True, capture_output=True,
                    text=True).stdout.splitlines()}
                if not changed or not changed <= set(files):
                    fail(f"expected changes only in {', '.join(files)}, and got {', '.join(sorted(changed)) or 'none'}")
                run("git", "commit", "--quiet", "--all", "--message", title, cwd=copy)
                # Only now, so that a branch is always complete.
                run("git", "branch", "--no-track", branch, "HEAD", cwd=copy)
            finally:
                subprocess.run(["git", "worktree", "remove", "--force", str(copy)], cwd=ROOT)
    if push:
        run("git", "push", "origin", f"refs/heads/{branch}:refs/heads/{branch}")
    if not url:
        run("gh", "pr", "create", "--repo", SLUG, "--base", "main", "--head", branch, "--title", title, "--body", body)
        url = find_branch(name, late)[3]
    return url


# Step 1.

def suggestions(version):
    """What may follow a version, the most likely first."""
    major, minor, patch, _ = changelog.order(version)
    if changelog.is_preview(version):
        base, number = version.split("-preview.")
        return [f"{base}-preview.{int(number) + 1}", base]
    return [f"{major}.{minor}.{patch + 1}", f"{major}.{minor + 1}.0", f"{major}.{minor + 1}.0-preview.1"]


def choose(version, text):
    """Asks for the version if none was given."""
    offers = suggestions(version)
    if version in changelog.pending(text) and not on_origin(f"refs/tags/v{version}"):
        offers.insert(0, version)
    print(f"main has {version}. The next one could be {', '.join(offers[:-1])} or {offers[-1]}.")
    try:
        return input(f"Which version? Enter takes {offers[0]}: ").strip() or offers[0]
    except EOFError:
        fail(f"name the version, such as `scripts/release.sh prepare {offers[0]}`")


def prepare(version):
    look_around()
    text, now = release.log(), release.current_version()
    if release.log_problems():
        fail(f"in CHANGELOG.md, {'. Also, '.join(release.log_problems())}")
    version = version or choose(now, text)
    if not re.fullmatch(changelog.VERSION, version):
        fail(f"{version} is not a version such as 0.1.0 or 0.1.0-preview.1")
    offers = " or ".join(suggestions(now))
    if changelog.order(version) < changelog.order(now):
        fail(f"{version} is older than {now}, which main has. Take {offers}")
    if on_origin(f"refs/tags/v{version}"):
        fail(f"v{version} has a tag already, so it cannot change any more. `scripts/release.sh publish` goes on "
             f"with it. For a new version, take {offers}")
    again = version == now and version in changelog.pending(text)
    if again and not changelog.unreleased(text):
        return print(f"{version} is prepared, and main has it. Next: scripts/release.sh publish")

    # What the versions before this one still wait for.
    lines, steps = {}, []
    for old in changelog.pending(text):
        if old != version:
            there = on_github(old)
            out = there and not there["isDraft"]
            if there and not out:
                fail(f"{old} waits as a draft: {there['url']}\nPublish it first, or delete the draft if you give it up")
            if not out and any(one["status"] != "completed" for one in runs_of(f"v{old}")):
                fail(f"the release of {old} is still running. `scripts/release.sh publish` shows it")
            lines[old] = changelog.released(there["publishedAt"]) if out else changelog.NEVER
            steps.append(f"Write \"{lines[old]}\" at {old} in CHANGELOG.md" +
                         ("" if out else ", because GitHub has no public release of it. Its changes stay there, and "
                          "its commands for installing go"))
    with_dates = text
    for old, line in lines.items():
        with_dates = changelog.with_status(with_dates, old, line)
    try:
        new = changelog.cut(with_dates, version)
    except changelog.Problem as problem:
        fail(f"CHANGELOG.md is not ready: {problem}")
    if not again:
        steps.append(f"Change the version from {now} to {version}, in Cargo.toml and Cargo.lock")
        if changelog.is_preview(version):
            steps.append("Put it into the commands in docs/install.md")
    steps.append(f"Move what is under Unreleased in CHANGELOG.md to {version}")

    def change(copy):
        (copy / "CHANGELOG.md").write_bytes(with_dates.encode())
        run(sys.executable, "-I", str(copy / "scripts/release.py"), "version", version, cwd=copy)

    def show(commit):
        print(f"\nThe text of the release will be:\n\n{changelog.notes(text_at(commit) if commit else new, version)}")

    url = propose(f"release/{version}", f"Prepare {version}",
                  request("The version, and its text in the change log.",
                          "After the merge, `scripts/release.sh publish` makes the release."),
                  change, steps, ["CHANGELOG.md", "Cargo.toml", "Cargo.lock", "docs/install.md"],
                  came_later, show)
    print(f"""
The pull request: {url}

What you do next:
  1. Read it, and correct the text on its branch if you like
  2. Merge it
  3. Run `git switch main && git pull --ff-only`, then `scripts/release.sh publish`""")


# Step 2.

def runs_of(tag):
    """The runs of the release workflow on a tag, newest first."""
    found = gh("run", "list", "--workflow", "release.yml", "--limit", "50", "--json",
               "databaseId,headBranch,headSha,status,conclusion,url,createdAt")
    return sorted((one for one in found if one["headBranch"] == tag), key=lambda one: one["createdAt"], reverse=True)


def token():
    """Whether the tokens are stored: a reason against going on, and a remark. Never their values."""
    names = gh("secret", "list", "--env", "release", "--json", "name,updatedAt")
    dates = {one["name"]: one["updatedAt"][:10] for one in names}
    if "NPM_TOKEN" not in dates:
        return "GitHub has no NPM_TOKEN in the environment `release`. docs/releasing.md says how to make one", ""
    remarks = [f"The {place} token was stored on {dates[name]}" +
               (", a week or more ago, so it may have expired" if days_since(dates[name]) >= 7 else "")
               for name, place in (("NPM_TOKEN", "npm"), ("CARGO_REGISTRY_TOKEN", "crates.io")) if name in dates]
    if "CARGO_REGISTRY_TOKEN" not in dates:
        remarks.append("There is no token for crates.io, so each crate has to be there already and trust the workflow")
    return None, ". ".join(remarks)


def what_next(version, url, waiting=True):
    """What only a person can do."""
    steps = []
    if waiting:
        steps.append(f"Wait for the builds, then approve the job `publish`: {url}\n     "
                     "*Review deployments*, `release`, *Approve and deploy*. That makes the release public")
    else:
        steps.append(f"Publish the draft, which the workflow should have done: {REPOSITORY}/releases")
    steps += [
        "On npmjs.com, under *Staged Packages*, approve the packages of the systems, and `@auris-os/auris` last",
        "In the same run, approve `github-packages`, and then `crates`. Each publishes at once, and a version on "
        "crates.io can never be replaced",
        "Delete the tokens, on npmjs.com, on crates.io and on GitHub",
        "Run `scripts/release.sh publish` again. It puts the date into the change log",
    ]
    print("\nWhat you do next, with the details in docs/releasing.md:")
    for number, step in enumerate(steps, 1):
        print(f"  {number}. {step}")


def start_workflow(version):
    """Starts the workflow on the tag, and finds its page."""
    tag = f"v{version}"
    before = {one["databaseId"] for one in runs_of(tag)}
    run("gh", "workflow", "run", "release.yml", "--repo", SLUG, "--ref", tag, "-f", "publish=true")
    url = None
    print("Waiting for GitHub to show the run", flush=True)
    for _ in range(15):
        new = [one for one in runs_of(tag) if one["databaseId"] not in before]
        if new:
            url = new[0]["url"]
            break
        subprocess.run(["sleep", "2"])
    print(f"\nThe run: {url}" if url else
          f"\nGitHub does not show the run yet. Look for it at {WORKFLOW}\nbefore you run `scripts/release.sh publish` "
          "again, or you could start a second one.")
    what_next(version, url or WORKFLOW)


def wrong_mark(version, there):
    """What to correct if the mark is not as `changelog.has_mark` wants it. Or None."""
    preview = changelog.has_mark(release.log(), version)
    if there["isPrerelease"] != preview:
        return (f"{version} {'does not have' if preview else 'has'} the mark *Set as a pre-release*, so GitHub "
                f"{'can offer it as the latest release' if preview else 'does not offer it as the latest release'}. "
                f"Open {there['url']}, *Edit*, {'tick' if preview else 'untick'} that box, and save")


def start_again(version, last, title, stop=True):
    """Offers another try of the release after a run that did not succeed, or without a run."""
    missing, remark = token()
    # GitHub keeps a run for 30 days. After that, only a new one helps.
    again = last and last["conclusion"] == "failure" and days_since(last["createdAt"]) < 30
    if missing:
        reason = f"{title}\n{missing}. Then start this again"
        return print(reason) if not stop else fail(reason)
    nothing = "It publishes nothing before you approve it"
    if not ask(f"{title}\n{remark}. This will:", [
            f"Start the jobs that failed again, with the same files. {nothing}" if again else
            f"Start the release workflow on v{version}. {nothing}"], stop):
        return False
    if again:
        run("gh", "run", "rerun", str(last["databaseId"]), "--repo", SLUG, "--failed")
        print(f"\nThe run: {last['url']}")
        what_next(version, last["url"])
    else:
        start_workflow(version)
    return True


def publish():
    look_around()
    version = release.current_version()
    tag, there = f"v{version}", on_github(version)
    if there and wrong_mark(version, there):
        print(f"Correct this now: {wrong_mark(version, there)}.\n")
    if there and not there["isDraft"]:
        return finish(version, there)
    commit = on_origin(f"refs/tags/{tag}")
    if not commit:
        return first_start(version)
    runs = runs_of(tag)
    last = runs[0] if runs else None
    if last and last["status"] != "completed":
        print(f"{tag} is on GitHub, and its release is running: {last['url']}")
        return what_next(version, last["url"])
    if last and last["conclusion"] == "success" and there:
        print(f"The release workflow is done, and {tag} waits as a draft: {there['url']}")
        return what_next(version, last["url"], waiting=False)
    if last:
        title = f"{tag} is on GitHub, but its last run did not finish the release: {last['url']}\nRead there why."
    else:
        title = (f"{tag} is on GitHub, at commit {commit[:7]}, but there is no run for it yet. If you started one a "
                 f"moment ago, look first whether it is at {WORKFLOW}")
    start_again(version, last, title)


def first_start(version):
    """The tag does not exist yet, so this is the last moment to find a mistake."""
    tag = f"v{version}"
    missing, remark = token()
    found = release.obstacles(version, tagged=False) + ([missing] if missing else [])
    if version not in changelog.pending(release.log()):
        found.append(f"{version} is not waiting for its release. Run `scripts/release.sh prepare` first")
    if found:
        fail(f"{version} cannot be released yet:\n" + "\n".join(f"  - {reason}" for reason in dict.fromkeys(found)))
    head = commit_of("HEAD")
    print(f"The text of the release is:\n\n{release.notes(version)}")
    print(f"Everything is in order. {remark}")
    tested = gh("run", "list", "--workflow", "release.yml", "--commit", head, "--status", "success", "--json", "url")
    print(f"The release workflow has passed on this commit: {tested[0]['url']}" if tested else
          "The release workflow has not run on this commit yet. docs/releasing.md says how to rehearse it first")
    kind = "as a preview" if changelog.is_preview(version) else "as the latest release"
    ask(f"Release {version}, {kind}. This will:", [
        f"Make the tag {tag} on commit {head[:7]} ({git('log', '-1', '--format=%s').strip()}), and push it to GitHub. "
        "Treat it as final",
        f"Start the release workflow on {tag}. It builds and tests, and publishes nothing before you approve it"])
    # Straight to GitHub, so that no tag is left behind here if this does not work.
    run("git", "push", "origin", f"{head}:refs/tags/{tag}")
    subprocess.run(["git", "fetch", "--quiet", "origin", f"refs/tags/{tag}:refs/tags/{tag}"], cwd=ROOT)
    start_workflow(version)


def finish(version, there):
    """The release is out. What is left is its date in the change log."""
    text, line = release.log(), changelog.released(there["publishedAt"])
    print(f"{version} is out: {there['url']}")
    # The draft is made before the packages go to the registries, so it can be out although one refused them.
    runs = runs_of(f"v{version}")
    if runs and runs[0]["status"] != "completed":
        print(f"But its release workflow is still running, and may still have packages to publish: {runs[0]['url']}")
        return what_next(version, runs[0]["url"])
    if runs and runs[0]["conclusion"] != "success":
        if start_again(version, runs[0], f"But its last run did not succeed, so packages may be missing: "
                       f"{runs[0]['url']}\nRead there why.", stop=False):
            return
        print("The packages stay as they are.")
    if version not in changelog.pending(text):
        print(f"The change log says so. Next time: scripts/release.sh prepare {suggestions(version)[0]}")
        return

    def change(copy):
        (copy / "CHANGELOG.md").write_bytes(changelog.with_status(text, version, line).encode())

    url = propose(f"release/{version}-date", f"Say when {version} was released",
                  request(f"{line} {there['url']}", "The change log still says that it is not released."), change,
                  [f"Write \"{line}\" at {version} in CHANGELOG.md"], ["CHANGELOG.md"])
    print(f"""
The pull request: {url}

What you do next:
  1. Merge it
  2. Run `git switch main && git pull --ff-only`, then `cd apps/docs && bun run publish-site`""")


def main(args):
    if args == ["publish"]:
        publish()
    elif args[:1] == ["prepare"] and len(args) <= 2:
        prepare(args[1] if len(args) == 2 else None)
    else:
        sys.exit(__doc__.strip())


if __name__ == "__main__":
    sys.stdout.reconfigure(line_buffering=True)
    try:
        main(sys.argv[1:])
    except KeyboardInterrupt:
        sys.exit(f"\nStopped. {AGAIN}")
    except changelog.Problem as problem:
        fail(f"CHANGELOG.md cannot be used: {problem}")
    except subprocess.CalledProcessError as error:
        fail(f"`{' '.join(error.cmd[:3])}` did not work: {(error.stderr or '').strip()}")
