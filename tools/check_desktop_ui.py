#!/usr/bin/env python3
"""Check the desktop accessibility tree the way a screen reader would read it.

Three things matter, and each is a way a window can look finished and still be unusable:

  * the controls are there, with words, because a control a screen reader cannot name is a stop
    where nothing is announced;
  * the status line is a sentence and not a bare number, because "35" tells a listener nothing;
  * a window in Arabic carries Arabic labels, because a translated catalogue that never reaches
    the widgets is a translation nobody sees.

Usage: check_desktop_ui.py <tree.xml> [--language ar]
"""
import re
import sys
import xml.etree.ElementTree as ET

# What a person needs to reach in the window. Each is a fragment that must appear in the name or
# the text of some node.
REQUIRED = [
    "Start listening",
    "What it hears, as you speak",
    "Models",
]

# Roles that a screen reader stops on and reads out. One of these with no name is a silent stop.
SPEAKING_ROLES = {
    "push button",
    "toggle button",
    "check box",
    "radio button",
    "menu item",
    "check menu item",
    "radio menu item",
    "combo box",
    "text",
    "entry",
    "list item",
    "table cell",
    "slider",
}

ARABIC = re.compile(r"[\u0600-\u06ff]")
LETTERS = re.compile(r"[^\W\d_]", re.UNICODE)


def words_of(node: ET.Element) -> str:
    return " ".join(part for part in (node.get("name", ""), node.get("text", "")) if part).strip()


def main(argv: list[str]) -> int:
    path = argv[0]
    language = ""
    if "--language" in argv:
        language = argv[argv.index("--language") + 1]

    tree = ET.parse(path)
    nodes = [node for node in tree.iter("node") if node.get("role") != "application"]
    shown = [node for node in nodes if node.get("showing") == "true"]
    print(f"{len(nodes)} nodes, {len(shown)} showing")

    for node in shown:
        words = words_of(node)
        if words:
            print(f"  {node.get('role')}: {words}")

    failures = []

    missing = [
        wanted
        for wanted in REQUIRED
        if not any(wanted.lower() in words_of(node).lower() for node in nodes)
    ]
    if missing:
        print("\nMISSING from the window's tree:")
        for wanted in missing:
            print(f"  {wanted}")
        failures.append(f"{len(missing)} required control(s) missing")

    # A label that is only a number, or a number and a unit with no sentence around it, is what a
    # raw progress string looks like once it reaches the screen. Anything with a few letters in it
    # is a sentence a listener can follow.
    bare = [
        words_of(node)
        for node in shown
        if re.search(r"\d", words_of(node)) and len(LETTERS.findall(words_of(node))) < 4
    ]
    if bare:
        print("\nthese labels are numbers without a sentence around them:")
        for words in bare:
            print(f"  {words!r}")
        failures.append(f"{len(bare)} bare number label(s)")

    silent = [
        node
        for node in shown
        if node.get("role") in SPEAKING_ROLES and not words_of(node)
    ]
    if silent:
        print("\nclickable or readable nodes with nothing to announce:")
        for node in silent:
            print(f"  {node.get('role')}")
        failures.append(f"{len(silent)} silent stop(s)")

    if language:
        translated = [node for node in shown if ARABIC.search(words_of(node))] if language == "ar" else []
        print(f"\nnodes with {language} text: {len(translated)}")
        for node in translated[:10]:
            print(f"  {node.get('role')}: {words_of(node)}")
        if not translated:
            failures.append(f"no {language} text in the window")

    if failures:
        print("\nFAILED: " + "; ".join(failures))
        return 1
    print("\nThe window's controls are named, its labels are sentences, and nothing is silent.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
