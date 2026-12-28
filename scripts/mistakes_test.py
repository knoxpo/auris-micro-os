"""Compiles each file in crates/auris/tests/mistakes, and compares what the compiler says about it with
the comments in the file:

    //~ error at `prio`: there is no setting `prio`. There are `priority` and `stack`
    //~ also: a text that has to be somewhere in the same message

The place is what the compiler underlines in the line of code above the comment, or the first line of
it. The first line of the message has to be equal, and there may be no other message. It goes as far as
`cargo check`. Argument: the folder for builds."""
import json, os, re, subprocess, sys

FOLDER = "crates/auris/tests/mistakes"


def libraries(target):
    """The file of the auris package, and the folders of everything that it uses."""
    command = ["cargo", "build", "--locked", "-p", "auris", "--message-format=json", "--target-dir", target]
    out = subprocess.run(command, stdout=subprocess.PIPE, text=True, check=True).stdout
    built = [m for m in map(json.loads, out.splitlines()) if m["reason"] == "compiler-artifact"]
    auris, = [f for m in built if m["target"]["name"] == "auris" for f in m["filenames"] if f.endswith(".rlib")]
    return auris, sorted({os.path.dirname(f) for m in built for f in m["filenames"]})


def expected(path):
    """What the comments say, as (level, line, place, message) and a list of other texts."""
    found, code = [], 0
    with open(path) as file:
        lines = file.read().splitlines()
    for number, line in enumerate(map(str.strip, lines), 1):
        if not line.startswith("//~"):
            code = number
        elif also := re.fullmatch(r"//~ also: (.+)", line):
            found[-1][1].append(also[1])
        elif message := re.fullmatch(r"//~ (error|warning) at `(.+?)`: (.+)", line):
            found.append(((message[1], code, message[2], message[3]), []))
        else:
            sys.exit(f"{path}:{number}: cannot read this comment")
    return found


def place(message, path):
    """The line, and what is underlined there. If that is inside a macro, where the file uses the macro."""
    span = next(s for s in message["spans"] if s["is_primary"])
    while span["file_name"] != path and span["expansion"]:
        span = span["expansion"]["span"]
    first = span["text"][0]
    return span["line_start"], first["text"][first["highlight_start"] - 1:first["highlight_end"] - 1]


def said(path, auris, folders):
    """The errors and warnings of the compiler, as (level, line, place, message) and the whole text."""
    command = ["rustc", "--edition=2024", "--emit=metadata", "--error-format=json", "-o", os.devnull,
               f"--extern=auris={auris}", *(f"-Ldependency={folder}" for folder in folders), path]
    out = subprocess.run(command, stderr=subprocess.PIPE, text=True).stderr
    # A few without a place only count the others.
    messages = [m for m in map(json.loads, out.splitlines()) if m.get("level") in ("error", "warning") and m["spans"]]
    return [((m["level"], *place(m, path), m["message"]), m["rendered"]) for m in messages]


auris, folders = libraries(sys.argv[1])
files = sorted(os.listdir(FOLDER))
failed = 0
for name in files:
    path = f"{FOLDER}/{name}"
    want, got = expected(path), said(path, auris, folders)
    same = [w for w, _ in want] == [g for g, _ in got]
    if not same or any(text not in all_of_it for (_, also), (_, all_of_it) in zip(want, got) for text in also):
        failed += 1
        print(f"FAIL {path}\n  expected {want}\n  but the compiler says:")
        for message, all_of_it in got:
            print(f"  {message}\n{all_of_it}")
print(f"{len(files) - failed} of {len(files)} files with mistakes: the messages are as expected")
sys.exit(1 if failed or not files else 0)
