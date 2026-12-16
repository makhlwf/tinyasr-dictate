#!/usr/bin/env python3
"""Check the desktop accessibility tree the way a screen reader would read it.

What this catches, each a way a window can look finished and still be unusable:

  * a control a screen reader needs that is missing from the tree, or present with no name;
  * a label that is a bare number, because "35" tells a listener nothing;
  * a focus stop with nothing to announce, which is a place a screen reader user lands in silence;
  * a window in Arabic whose labels never reached the widgets.

Usage: check_desktop_ui.py <tree.xml> [--language ar]
"""
import re
import sys
import xml.etree.ElementTree as ET

# The desktop window is hotkey-driven, so there is no listening button: the controls that matter
# are the status heading, the live text, the model list and the way to install from it. This list
# is what the window actually publishes, read off the dump rather than assumed.
REQUIRED = [
    "Status",
    "What it hears, as you speak",
    "Models",
    "Install the checked models",
]

# Roles a screen reader stops on. One of these, focusable and showing, with no words is a silent
# stop. Layout cells that nobody can focus are not in this set, because they are not stops.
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
    """What a screen reader announces for this node: its name, or its text when it has none."""
    name = (node.get("name") or "").strip()
    if name:
        return name
    return (node.get("text") or "").strip()


def main(argv: list[str]) -> int:
    path = argv[0]
    language = ""
    if "--language" in argv:
        language = argv[argv.index("--language") + 1]

    tree = ET.parse(path)
    ordered = [node for node in tree.iter("node") if node.get("role") != "application"]
    shown = [node for node in ordered if node.get("showing") == "true"]
    print(f"{len(ordered)} nodes, {len(shown)} showing")

    for node in shown:
        words = words_of(node)
        if words:
            print(f"  {node.get('role')}: {words}")

    failures = []

    missing = [
        wanted
        for wanted in REQUIRED
        if not any(wanted.lower() in words_of(node).lower() for node in ordered)
    ]
    if missing:
        print("\nMISSING from the window's tree:")
        for wanted in missing:
            print(f"  {wanted}")
        failures.append(f"{len(missing)} required control(s) missing")

    # The status line is the sentence a person hears first. It is the label after the "Status"
    # heading, so the check is on that node rather than on anything numeric anywhere in the window.
    status = ""
    for index, node in enumerate(shown):
        if words_of(node) == "Status" and index + 1 < len(shown):
            status = words_of(shown[index + 1])
            break
    if not status:
        print("\nno status line after the Status heading")
        failures.append("no status line")
    elif len(LETTERS.findall(status)) < 4 or " " not in status:
        print(f"\nthe status line is not a sentence: {status!r}")
        failures.append("status line is not a sentence")
    else:
        print(f"\nthe status line is a sentence: {status!r}")

    bare = [
        words_of(node)
        for node in shown
        if re.search(r"\d", words_of(node)) and len(LETTERS.findall(words_of(node))) < 4
    ]
    if bare:
        print("\nlabels that are numbers without a sentence around them:")
        for words in bare:
            print(f"  {words!r}")
        failures.append(f"{len(bare)} bare number label(s)")

    silent = [
        node
        for node in shown
        if node.get("role") in SPEAKING_ROLES
        and node.get("focusable") == "true"
        and not words_of(node)
    ]
    if silent:
        print("\nfocus stops with nothing to announce:")
        for node in silent:
            print(f"  {node.get('role')}")
        failures.append(f"{len(silent)} silent stop(s)")

    if language:
        translated = [node for node in shown if ARABIC.search(words_of(node))] if language == "ar" else []
        print(f"\nnodes with {language} text: {len(translated)}")
        for node in translated[:12]:
            print(f"  {node.get('role')}: {words_of(node)}")
        if not translated:
            failures.append(f"no {language} text in the window")

    if failures:
        print("\nFAILED: " + "; ".join(failures))
        return 1
    print("\nThe window's controls are named, its status is a sentence, and no focus stop is silent.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
