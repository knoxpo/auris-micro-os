"""Compiles each file in crates/auris/tests/mistakes, and in mistakes_async, mistakes_bluetooth, mistakes_log,
mistakes_shell and mistakes_sleep with the feature of that name, and compares what the compiler says about it with
the comments in the file:

    //~ error at `prio`: there is no setting `prio`. There are `priority` and `stack`
    //~ also: a text that has to be somewhere in the same message

The place is what the compiler underlines in the line of code above the comment, or the first line of
it. The first line of the message has to be equal, and there may be no other message. A file without
the comment `error` has to compile. It goes as far as `cargo check`. Argument: the folder for builds."""
import json, os, re, subprocess, sys

TESTS = "crates/auris/tests/mistakes"
FOLDERS = {TESTS: []} | {f"{TESTS}_{feature}": [f"--features={feature}"]
                         for feature in ("async", "bluetooth", "log", "shell", "sleep")}


def libraries(target, features):
    """The file of the auris package, and the folders of everything that it uses."""
    command = ["cargo", "build", "--locked", "-p", "auris-os", *features, "--message-format=json", "--target-dir", target]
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


def said(path, auris, folders, result):
    """The errors and warnings of the compiler, as (level, line, place, message) and the whole text."""
    command = ["rustc", "--edition=2024", "--emit=metadata", "--error-format=json", "-o", result,
               f"--extern=auris={auris}", *(f"-Ldependency={folder}" for folder in folders), path]
    run = subprocess.run(command, stderr=subprocess.PIPE, text=True)
    messages = [m for m in map(json.loads, run.stderr.splitlines()) if m.get("level") in ("error", "warning")]
    # These have no place, and only count the others.
    counts = re.compile(r"aborting due to .+|\d+ warnings? emitted")
    found = [((m["level"], *(place(m, path) if m["spans"] else (0, "")), m["message"]), m["rendered"])
             for m in messages if m["spans"] or not counts.fullmatch(m["message"])]
    if (run.returncode != 0) != any(level == "error" for (level, *_), _ in found):
        found.append((("error", 0, "", f"the compiler ended with status {run.returncode}"), run.stderr))
    return found


count = failed = 0
for folder, features in FOLDERS.items():
    auris, folders = libraries(sys.argv[1], features)
    names = sorted(os.listdir(folder))
    assert names, f"{folder} is empty"
    count += len(names)
    for name in names:
        path = f"{folder}/{name}"
        want, got = expected(path), said(path, auris, folders, f"{sys.argv[1]}/mistake.rmeta")
        same = [w for w, _ in want] == [g for g, _ in got]
        if not same or any(text not in all_of_it for (_, also), (_, all_of_it) in zip(want, got) for text in also):
            failed += 1
            print(f"FAIL {path}\n  expected {want}\n  but the compiler says:")
            for message, all_of_it in got:
                print(f"  {message}\n{all_of_it}")
print(f"{count - failed} of {count} files with mistakes: the messages are as expected")
sys.exit(1 if failed else 0)
