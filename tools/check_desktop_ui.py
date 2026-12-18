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

# A Windows console is cp1252 unless told otherwise, and the window wraps language names in isolate
# characters: the first run on Windows died on the print, not on the window. The dump is UTF-8 and
# so is what this prints, whatever the console would prefer.
try:
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
except (AttributeError, ValueError):
    pass

# The desktop window is hotkey-driven, so there is no listening button: the controls that matter
# are the status heading, the live text, the model list and the way to install from it. This list
# is what the window actually publishes, read off the dump rather than assumed.
REQUIRED = [
    "Status",
    "What it hears, as you speak",
    "Models",
    "Install the checked models",
]

# Roles a person activates, and therefore the ones that must have a name.
FATAL_ROLES = {
    "push button",
    "toggle button",
    "check box",
    "radio button",
    "menu item",
    "check menu item",
    "radio menu item",
    "combo box",
    "entry",
    "slider",
}

# Roles that are announced but not activated. The model list is a wxWidgets grid, so every row
# carries an empty cell for each column it does not fill, and an empty live-text area is expected
# before anything has been heard. Those are counted and printed, not failed.
REPORTED_ROLES = {"table cell", "text", "list item"}

# What the Arabic run must find in the window, taken from po/ar.po rather than guessed: the status
# heading, the model section and the button that installs from it.
ARABIC_REQUIRED = ["الحالة", "النماذج", "نزّل النماذج المحددة"]

# The heading the status line follows, per interface language: the check is on the sentence after
# the heading, and in the Arabic window that heading is the Arabic word for Status.
STATUS_HEADING = {"": "Status", "ar": "الحالة"}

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

    # A dump in which every node has the same role cannot tell a button from a label, so the rules
    # below about silent controls and named controls have nothing to bite on. That is a fault in
    # the instrument, not in the window, and it is said out loud rather than passed over.
    roles = {node.get("role") for node in shown}
    if len(roles) < 3:
        print(f"\nWARNING: only {len(roles)} distinct role(s) in this dump ({', '.join(sorted(roles))}),")
        print("so the role-based checks below prove nothing about this window.")

    for node in shown:
        words = words_of(node)
        if words:
            print(f"  {node.get('role')}: {words}")

    failures = []

    # The English run checks the controls by name. The Arabic run cannot: those names are
    # translated, and what it checks instead is that the translation reached the widgets at all.
    if not language:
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
    heading = STATUS_HEADING.get(language, "Status")
    for index, node in enumerate(shown):
        if words_of(node) == heading and index + 1 < len(shown):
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
        if node.get("role") in FATAL_ROLES
        and node.get("focusable") == "true"
        and not words_of(node)
    ]
    if silent:
        print("\ncontrols with nothing to announce:")
        for node in silent:
            print(f"  {node.get('role')}")
        failures.append(f"{len(silent)} silent control(s)")

    empty = [node for node in shown if node.get("role") in REPORTED_ROLES and not words_of(node)]
    if empty:
        roles = sorted({node.get("role") for node in empty})
        print(f"\n{len(empty)} empty cell(s) or area(s), announced but not activated: {', '.join(roles)}")

    if language:
        translated = [node for node in shown if ARABIC.search(words_of(node))] if language == "ar" else []
        print(f"\nnodes with {language} text: {len(translated)}")
        for node in translated[:12]:
            print(f"  {node.get('role')}: {words_of(node)}")
        if len(translated) < 5:
            failures.append(f"only {len(translated)} nodes carry {language} text")
        # Endonyms alone would satisfy the count above, since every model row carries one, so the
        # check is on the words of the interface itself.
        absent = [
            wanted
            for wanted in ARABIC_REQUIRED
            if not any(wanted in words_of(node) for node in ordered)
        ]
        if absent:
            print("\nthe window does not carry these Arabic labels: " + ", ".join(absent))
            failures.append(f"{len(absent)} Arabic label(s) missing")
        sentences = [
            words_of(node)
            for node in shown
            if node.get("role") == "label" and ARABIC.search(words_of(node)) and " " in words_of(node)
        ]
        if not sentences:
            failures.append(f"no {language} sentence in the window")
        else:
            print(f"\nthe {language} status line is a sentence: {sentences[0]!r}")

    if failures:
        print("\nFAILED: " + "; ".join(failures))
        return 1
    print("\nThe window's controls are named, its status is a sentence, and no focus stop is silent.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
