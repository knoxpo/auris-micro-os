"""Checks that the text of a pull request, in $BODY, says what it changes, why, and how it was tested.
The workflow pull-request-text.yml runs it. Other headings are allowed."""
import os, re, sys

SECTIONS = ("What", "Why", "How it was tested")


def missing(text):
    """The sections that are not there, or have no text. Comments, as in the template, are no text."""
    filled, section = set(), None
    for line in re.sub(r"<!--.*?-->", "", text, flags=re.S).splitlines():
        if heading := re.match(r"(#{1,6})\s+(.*?)[\s#]*$", line):
            if len(heading[1]) <= 2:
                section = heading[2].lower()
        elif line.strip():
            filled.add(section)
    return [name for name in SECTIONS if name.lower() not in filled]


if __name__ == "__main__":
    if left := missing(os.environ["BODY"]):
        sys.exit("The text of the pull request needs these headings, each with text below it: "
                 + ", ".join(f"## {name}" for name in left) + "\nEdit it on GitHub, and this check runs again.")
    print("The text says what, why and how it was tested.")
