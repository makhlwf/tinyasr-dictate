#!/usr/bin/env python3
"""Check the accessibility tree the app actually publishes on the emulator.

TalkBack reads what is in this tree, so this is the closest a headless run can get to
"would a screen reader find the controls". Two things are checked, and both matter:

  * every control the app needs is in the tree with words a screen reader can read, and
  * every node that can be clicked or focused has words, because a focusable node with no
    text is a stop where TalkBack announces nothing.

A control's words can sit on the clickable node itself or on a child that Compose merges into
it (that is how a Button carries its label here: the clickable View has no text, the label is
on a child). Both count, and both are checked against the same list.

The screen is longer than the phone, so the check reads several dumps taken as the page is
scrolled and pools them: a control has to be somewhere on the page, not on the first screen.
Each dump is still checked on its own for focus stops that say nothing, because that defect
belongs to the screenful it appears in.

It fails loudly rather than reporting a green tick for an app nobody can use.
"""
import re
import sys
import xml.etree.ElementTree as ET

# What must be reachable, in parts because the page no longer fits on one screen. Each entry
# is a fragment that must appear in the words of some node, whether as text, as a content
# description, or as a merged child's words.
REQUIRED_TOP = [
    "Status:",
    "Start listening",
    "Language and models",
    "Listening language:",
    "Choose the language and model",
    "Where the words go",
    "Type the text into the focused field",
    "Also copy it to the clipboard",
    "Behaviour",
    "Add paragraphs and line breaks",
    "Play a tone when listening starts and stops",
    "Background dictation",
    "Help",
    "Log",
    "Show the log",
]
# The language and the models live on their own screen now, reached from one button, so the
# model list is not a hundred rows between the user and the start button.
REQUIRED_MODELS = [
    "Back to the main screen",
    "Choose the language",
    "Follow the language being spoken",
    "Download",
]
# The switches that change how dictation behaves. Each one is a whole row a person can swipe
# to, and the label is what makes it usable without seeing the switch itself.
REQUIRED_SETTINGS = [
    "Settings",
    "Type the text into the focused field",
    "Also copy it to the clipboard",
    "Add paragraphs and line breaks",
    "Play a tone when listening starts and stops",
    "Log",
    "Show the log",
]
# The language list, once it has been opened: at least one row, and every row says which state
# it is in, because a list of bare language names would leave a screen reader user guessing
# whether tapping one switches to it or downloads it.
REQUIRED_LANGUAGES = [
    "in use",
]
# The log, once it has been opened: the button that reads it again only exists while the log
# is showing, so finding it proves the log really opened.
REQUIRED_LOG = [
    "Read the log again",
]
# After a recording, the two things that matter on the first screenful: what the app says it did,
# and the button that starts the next one.
REQUIRED_AFTER = [
    "Status:",
    "Start listening",
]
REQUIRED = REQUIRED_TOP + REQUIRED_MODELS


def words_of(node, children):
    """Everything this node would announce: its own words plus the words it merges in."""
    out = [(node.get("text") or "").strip(), (node.get("content-desc") or "").strip()]
    for child in children.get(id(node), []):
        out.extend(words_of(child, children))
    return [word for word in out if word]


def too_small(node) -> bool:
    """A node clipped to a sliver at the edge of the screen is not a stop a person can reach.

    uiautomator still reports it as focusable, and it has no words because the row it belongs
    to is almost entirely off screen. Those are measured and skipped rather than counted.
    """
    hit = re.match(r"\[(\d+),(\d+)\]\[(\d+),(\d+)\]", node.get("bounds") or "")
    if not hit:
        return False
    x1, y1, x2, y2 = (int(part) for part in hit.groups())
    return (x2 - x1) < 8 or (y2 - y1) < 8


def main(paths, part: str = "all", settled: bool = False) -> int:
    required = {
        "top": REQUIRED_TOP,
        "models": REQUIRED_MODELS,
        "settings": REQUIRED_SETTINGS,
        "languages": REQUIRED_LANGUAGES,
        "log": REQUIRED_LOG,
        "recording": REQUIRED_AFTER,
    }.get(part, REQUIRED)
    announced = []
    status_lines = []
    failures = []

    for path in paths:
        tree = ET.parse(path)
        nodes = list(tree.iter("node"))
        children = {}
        for parent in tree.iter("node"):
            for child in parent.findall("node"):
                children.setdefault(id(parent), []).append(child)

        for node in nodes:
            words = words_of(node, children)
            if words:
                announced.append(" ".join(words))
        status_lines.extend(n.get("content-desc") or "" for n in nodes
                            if (n.get("content-desc") or "").startswith("Status:"))

        # For the printout, only the nodes that carry their own words, so the list reads like
        # what is on the screen instead of repeating every ancestor's whole subtree.
        leaves = [" ".join(words_of(n, children)) for n in nodes
                  if words_of(n, children) and not any(
                      words_of(c, children) for c in children.get(id(n), []))]

        clickable = [n for n in nodes if n.get("clickable") == "true"]
        focusable = [n for n in nodes if n.get("focusable") == "true"]
        print(f"{path}: {len(nodes)} nodes, {len(clickable)} clickable, "
              f"{len(focusable)} focusable")
        for line in leaves:
            print(f"  {line}")

        # Two controls with the same words are two stops nobody can tell apart: eight buttons all
        # called "Download", or two links both called "Learn more". TalkBack offers no way to know
        # which one is which, so the name has to say what it belongs to.
        # A control can be published twice in one dump (a row clipped by the screen edge arrives
        # twice), so the name is counted per place on the screen rather than per node.
        places = {}
        for n in nodes:
            if n.get("clickable") != "true":
                continue
            words = " ".join(words_of(n, children)).lower()
            if not words:
                continue
            box = re.match(r"\[(-?\d+),(-?\d+)\]", n.get("bounds") or "")
            place = (int(box.group(2)) // 24) if box else 0
            places.setdefault(words, set()).add(place)
        repeated = sorted(words for words, seen in places.items() if len(seen) > 1)
        if repeated:
            print(f"\n{len(repeated)} control name(s) used more than once in {path}:")
            for words in repeated:
                print(f"  {words}")
            failures.append(f"{len(repeated)} duplicated control name(s) in {path}")

        silent = [n for n in nodes
                  if (n.get("clickable") == "true" or n.get("focusable") == "true")
                  and not words_of(n, children)
                  and not too_small(n)]
        if silent:
            print(f"\n{len(silent)} clickable or focusable node(s) with nothing to announce "
                  f"in {path}:")
            for node in silent:
                print(f"  {node.get('class')} {node.get('bounds')}")
            failures.append(f"{len(silent)} silent focus stop(s) in {path}")

    print(f"\n{len(announced)} node(s) with words across {len(paths)} dump(s)")

    missing = [
        wanted
        for wanted in required
        if not any(wanted.lower() in line.lower() for line in announced)
    ]
    if missing:
        print("\nMISSING from the accessibility tree:")
        for wanted in missing:
            print(f"  {wanted}")
        failures.append(f"{len(missing)} required control(s) missing")

    # After a model has been installed the status line must stop saying it is downloading: a
    # screen reader user hears that line first and would think the download never finished.
    # The status line only exists at the top of the screen, so a run that checked the model
    # list has to scroll back up and check it there instead of failing for its absence.
    if settled and part in ("all", "top"):
        if not status_lines:
            print("\nno status line in the tree to check after the install")
            failures.append("no status line")
        else:
            still = [line for line in status_lines if "download" in line.lower()]
            if still:
                print(f"\nthe status line still says it is downloading: {still[0]!r}")
                failures.append("status line still says downloading")
            else:
                print(f"\nthe status line settled after the install: {status_lines[0]!r}")
        if not any("installed" in line.lower() for line in announced):
            print("\nno model row says it is installed")
            failures.append("no installed row")
        still_downloading = [line for line in announced if "downloading" in line.lower()]
        if still_downloading:
            print(f"\nsomething still says it is downloading after the install: "
                  f"{still_downloading[0]!r}")
            failures.append("still says downloading after the install")

    if failures:
        print("\nFAILED: " + "; ".join(failures))
        return 1
    print("\nEvery required control is in the tree with words TalkBack can read, "
          "and every focus stop has something to say.")
    return 0


if __name__ == "__main__":
    arguments = [argument for argument in sys.argv[1:] if not argument.startswith("--")]
    part = "all"
    for argument in sys.argv[1:]:
        if argument.startswith("--part="):
            part = argument.split("=", 1)[1]
    if not arguments:
        print("give at least one uiautomator dump")
        sys.exit(2)
    sys.exit(main(arguments, part=part, settled="--settled" in sys.argv[1:]))
