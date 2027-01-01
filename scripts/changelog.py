"""Reads and changes CHANGELOG.md, the one record of what each version contains.

It has an `## Unreleased` section for changes on main, then one `## <version>` section per version,
newest first. The first line of a version says whether it is released. The release page on GitHub
and the page on the documentation site come from this file. See docs/releasing.md.
"""
import re

# A release, or a preview of one. scripts/install.sh and install.ps1 take the same.
NUMBER = "(?:0|[1-9][0-9]*)"
VERSION = rf"{NUMBER}\.{NUMBER}\.{NUMBER}(?:-preview\.[1-9][0-9]*)?"
REPOSITORY = "https://github.com/knoxpo/auris-micro-os"
MONTHS = "January February March April May June July August September October November December".split()

# How a version starts. The first one stays true also in the files of the tag, which never change.
PENDING = (f"Not released yet, unless it is on the [releases page]({REPOSITORY}/releases). "
           "The commands below work once it is there.")
NEVER = "Never released."
STATUS = re.compile(rf"{re.escape(PENDING)}|{re.escape(NEVER)}|Released [0-9]{{1,2}} ({'|'.join(MONTHS)}) [0-9]{{4}}\.")
# `prepare` writes the commands for installing below this heading.
INSTALL = "Install"
# A link to a file of the repository, perhaps with a title. Code stands first, so that it is passed over.
LINK = re.compile(r"""^```.*?^```|(?<!`)(`+)(?!`)[^\n]+?(?<!`)\1(?!`)|\]\((?!https?://|\#)([^)\s]+)([ ]+"[^"\n]*")?\)""",
                  re.M | re.S)


class Problem(Exception):
    """Why the change log cannot be used, in words for the owner."""


def is_preview(version):
    return "-" in version


def has_mark(text, version):
    """Whether GitHub gets the mark *Set as a pre-release* for a version. It never shows one with the
    mark as the latest release, so previews go without it until there is a normal release."""
    return is_preview(version) and not all(is_preview(heading) for heading, _ in parse(text)[1][1:])


def order(version):
    """For sorting. A preview comes before its release."""
    numbers = [int(part) for part in re.findall("[0-9]+", version)]
    return (*numbers[:3], numbers[3] if is_preview(version) else float("inf"))


def parse(text):
    """The intro, and the sections as pairs of heading and body."""
    intro, *parts = re.split(r"^## ", text, flags=re.M)
    pairs = [part.partition("\n") for part in parts]
    return intro.rstrip(), [(heading.strip(), body.strip()) for heading, _, body in pairs]


def write(intro, sections):
    return "\n\n".join([intro, *(f"## {heading}\n\n{body}".rstrip() for heading, body in sections)]) + "\n"


def join(above, below):
    """One text of two. Two lists become one."""
    listed = above.split("\n")[-1].startswith(("- ", "  ")) and below.startswith("- ")
    return ("\n" if listed else "\n\n").join(filter(None, [above, below]))


def groups(body):
    """The parts of a section below their `### ` headings, and what stands before the first. A
    heading that is there twice, as after two merges, gets everything below both."""
    first, *parts = re.split(r"^### ", body, flags=re.M)
    found = {}
    for heading, _, content in (part.partition("\n") for part in parts):
        found[heading.strip()] = join(found.get(heading.strip(), ""), content.strip())
    return first.strip(), found


def together(first, parts):
    """The opposite of `groups`, without the headings that have nothing below them."""
    return join(first, "\n\n".join(f"### {heading}\n\n{content}" for heading, content in parts.items() if content))


def problems(text):
    """What is wrong with the form of the file."""
    _, sections = parse(text)
    names = [heading for heading, _ in sections]
    if not names or names[0] != "Unreleased":
        return ["the first section has to be `## Unreleased`"]
    wrong = [f"`## {name}` is not a version" for name in names[1:] if not re.fullmatch(VERSION, name)]
    if wrong:
        return wrong
    keys = [order(name) for name in names[1:]]
    if any(newer <= older for newer, older in zip(keys, keys[1:])):
        wrong.append("the versions are not in order, newest first")
    for name, body in sections:
        first, parts = groups(body)
        if name == "Unreleased" and first:
            wrong.append("each change under `## Unreleased` has to be below a heading such as `### Kernel`")
        if name == "Unreleased" and INSTALL in parts:
            wrong.append(f"`### {INSTALL}` under `## Unreleased` is not possible, because `prepare` writes that part. "
                         "Take another heading, such as `### Command line`")
        if name != "Unreleased" and not STATUS.fullmatch(first.split("\n\n")[0]):
            wrong.append(f"`## {name}` does not start with a line such as `Released 5 January 2027.`")
        if name != "Unreleased" and not any(parts.values()):
            wrong.append(f"`## {name}` has no changes")
        elif name != "Unreleased":
            wrong += [f"`### {heading}` in `## {name}` has nothing below it"
                      for heading, content in parts.items() if not content]
    return wrong


def linked_files(text):
    """The files of the repository that the text links to."""
    return [found[2].partition("#")[0] for found in LINK.finditer(text) if found[2]]


def section(text, heading):
    return dict(parse(text)[1]).get(heading, "")


def unreleased(text):
    """The changes that no version has yet, or an empty text."""
    first, parts = groups(section(text, "Unreleased"))
    return section(text, "Unreleased") if first or any(parts.values()) else ""


def status(text, version):
    """The first line of a version."""
    return section(text, version).split("\n\n")[0]


def pending(text):
    """The versions that wait for their date."""
    return [heading for heading, body in parse(text)[1] if body.startswith(PENDING)]


def with_status(text, version, line):
    """Changes the first line of a version. One that was never released cannot be installed, so it
    loses the commands for that."""
    body = line + section(text, version)[len(status(text, version)):]
    if line == NEVER:
        first, parts = groups(body)
        body = together(first, {heading: content for heading, content in parts.items() if heading != INSTALL})
    intro, sections = parse(text)
    return write(intro, [(heading, body if heading == version else old) for heading, old in sections])


def released(day):
    """The first line for a day such as 2027-01-05, or a time that starts like that."""
    year, month, number = map(int, day[:10].split("-"))
    return f"Released {number} {MONTHS[month - 1]} {year}."


def install(version):
    """How to install a version. A preview only comes by its own address."""
    path = f"download/v{version}" if is_preview(version) else "latest/download"
    npm = ("`npm install -g @auris-os/auris@preview`. The part `@preview` is needed."
           if is_preview(version) else "`npm install -g @auris-os/auris`.")
    return f"""macOS on Apple silicon, and Linux on x64 and arm64:

```bash
curl -fsSL {REPOSITORY}/releases/{path}/install.sh | sh
```

Windows on x64, in PowerShell:

```powershell
irm {REPOSITORY}/releases/{path}/install.ps1 | iex
```

With npm: {npm}

Then `auris setup` gets the compiler for the ESP32, and `auris new` creates a project. [More about installing](docs/install.md)"""


def cut(text, version):
    """Moves what is under Unreleased into the section of `version`. A section that is not released
    yet takes in what came after it was made."""
    if problems(text):
        raise Problem(problems(text)[0])
    new = unreleased(text)
    if not new:
        raise Problem("there is nothing under `## Unreleased`. Describe the changes there first")
    intro, sections = parse(text)
    sections = sections[1:]
    if section(text, version):
        if version not in pending(text):
            raise Problem(f"`## {version}` is there already, and is not waiting for its release")
        body = together(*groups(f"{section(text, version)}\n\n{new}"))
        sections = [(heading, body if heading == version else old) for heading, old in sections]
    else:
        if sections and order(version) <= order(sections[0][0]):
            raise Problem(f"{version} has to be newer than {sections[0][0]}")
        body = together(PENDING, {INSTALL: install(version), **groups(new)[1]})
        sections = [(version, body), *sections]
    return write(intro, [("Unreleased", ""), *sections])


def notes(text, version):
    """The text of the release page: the section without its first line, because GitHub shows the
    date, and with full links to the files of that version."""
    body = section(text, version)[len(status(text, version)):].strip()
    if not body:
        raise Problem(f"it has no text under `## {version}`")
    return LINK.sub(lambda found: f"]({REPOSITORY}/blob/v{version}/{found[2]}{found[3] or ''})" if found[2]
                    else found[0], body) + "\n"
