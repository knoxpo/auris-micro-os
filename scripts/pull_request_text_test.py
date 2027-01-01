"""Tests pull_request_text.py with texts that are complete and that are not, and the texts of a release."""
import re, sys
from pathlib import Path

here = Path(__file__).resolve().parent
sys.path.insert(0, str(here))
sys.dont_write_bytecode = True
import release_steps
from pull_request_text import SECTIONS, missing

ALL = list(SECTIONS)
GOOD = "## What\n\nA fix.\n\n## Why\n\nIt broke.\n\n## How it was tested\n\n- `scripts/check.sh`\n"


def check(name, found, wanted):
    if found != wanted:
        sys.exit(f"FAIL {name}: {found!r} instead of {wanted!r}")
    print(f"pass {name}")


check("complete", missing(GOOD), [])
check("lines as the website sends them", missing(GOOD.replace("\n", "\r\n")), [])
check("another heading between them", missing(GOOD.replace("## Why", "## For the reviewer\n\nRead it.\n\n## Why")), [])
check("smaller headings inside", missing(GOOD.replace("A fix.", "### Drivers\n\nA fix.")), [])
check("empty", missing(""), ALL)
check("no headings", missing("A fix, because it broke."), ALL)
check("one heading is missing", missing(GOOD.replace("## Why\n", "")), ["Why"])
check("one has no text", missing(GOOD.replace("It broke.", "")), ["Why"])
check("only a smaller heading", missing(GOOD.replace("It broke.", "### Reason")), ["Why"])
check("only a comment", missing(GOOD.replace("It broke.", "<!-- It\nbroke. -->")), ["Why"])
check("the template", missing((here.parent / ".github/pull_request_template.md").read_text()), ALL)
check("a release", missing(release_steps.request("The version.", "It is next.")), [])
