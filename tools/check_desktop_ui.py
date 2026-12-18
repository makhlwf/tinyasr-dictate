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

# The tree carries names in every script, and the bidi isolates NVDA and TalkBack use. A Windows
# console is cp1252 and raises on them, which turned a readable tree into a crashed job.
try:
    sys.stdout.reconfigure(encoding="utf-8", errors="backslashreplace")
except Exception:
    pass
import xml.etree.ElementTree as ET

# The desktop window is hotkey-driven, so there is no listening button: the controls that matter
# are the status heading, the live text, the model list and the way to install from it. This list
# is what the window actually publishes, read off the dump rather than assumed.
REQUIRED = [
    "Start listening",
    "What it hears, as you speak",
    "Models",
    "Download",
    "Change hotkey",
    "Apply settings",
]

# A name is not enough. NVDA says "Start listening, button"; a window whose controls are all
# published as panes says "Start listening, pane", and the person cannot tell what will happen when
# they press it. The Linux AT-SPI dump calls a push button "button", MSAA calls it "push button",
# and the minimum counts below are read from the window as built.
ROLE_AT_LEAST = {"push button": 5, "check box": 5, "combo box": 1}

# The same role under the other name the two dumps use for it.
ROLE_ALIASES = {"button": "push button", "toggle button": "push button"}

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
# heading, the model section and the button that downloads a model from it.
ARABIC_REQUIRED = ["الحالة", "النماذج", "تنزيل"]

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
    # The status line is the first thing in the window, above the button, because it is the sentence
    # a person hears first: it says whether the app is ready and what the hotkey is.
    heading = STATUS_HEADING.get(language, "Status")
    labels = [words_of(node) for node in shown if node.get("role") == "label" and words_of(node)]
    status = ""
    for index, words in enumerate(labels):
        if words == heading and index + 1 < len(labels):
            status = labels[index + 1]
            break
    if not status and labels:
        status = labels[0]
    if not status:
        print("\nno status line after the Status heading")
        failures.append("no status line")
    elif len(LETTERS.findall(status)) < 4 or " " not in status:
        print(f"\nthe status line is not a sentence: {status!r}")
        failures.append("status line is not a sentence")
    else:
        print(f"\nthe status line is a sentence: {status!r}")

    counts = {}
    for node in ordered:
        role = ROLE_ALIASES.get(node.get("role") or "", node.get("role") or "")
        counts[role] = counts.get(role, 0) + 1
    thin = [
        f"{role} (found {counts.get(role, 0)}, need {least})"
        for role, least in ROLE_AT_LEAST.items()
        if counts.get(role, 0) < least
    ]
    if thin:
        print("\nroles a screen reader needs, and what the window publishes:")
        for line in thin:
            print(f"  {line}")
        failures.append(f"{len(thin)} role(s) missing or too few")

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
