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

It fails loudly rather than reporting a green tick for an app nobody can use.
"""
import sys
import xml.etree.ElementTree as ET

# What must be reachable, in two parts because the screen no longer fits on one: the top of
# the screen carries the state and the setup, the model list is scrolled to separately. Each
# entry is a fragment that must appear in the words of some node, whether as text, as a
# content description, or as a merged child's words.
REQUIRED_TOP = [
    "Status:",
    "Start listening",
    "Getting started",
    "Typing into other apps",
    "accessibility service",
    "Open the accessibility settings",
]
REQUIRED_MODELS = [
    "Models",
    "Download",
]
REQUIRED = REQUIRED_TOP + REQUIRED_MODELS


def words_of(node, children):
    """Everything this node would announce: its own words plus the words it merges in."""
    out = [(node.get("text") or "").strip(), (node.get("content-desc") or "").strip()]
    for child in children.get(id(node), []):
        out.extend(words_of(child, children))
    return [word for word in out if word]


def main(path: str, part: str = "all", settled: bool = False) -> int:
    required = {
        "top": REQUIRED_TOP,
        "models": REQUIRED_MODELS,
    }.get(part, REQUIRED)
    tree = ET.parse(path)
    nodes = list(tree.iter("node"))
    children = {}
    for parent in tree.iter("node"):
        for child in parent.findall("node"):
            children.setdefault(id(parent), []).append(child)

    announced = []
    for node in nodes:
        words = words_of(node, children)
        if words:
            announced.append(" ".join(words))

    # For the printout, only the nodes that carry their own words, so the list reads like what
    # is on the screen instead of repeating every ancestor's whole subtree.
    leaves = [" ".join(words_of(n, children)) for n in nodes
              if words_of(n, children) and not any(
                  words_of(c, children) for c in children.get(id(n), []))]

    clickable = [n for n in nodes if n.get("clickable") == "true"]
    focusable = [n for n in nodes if n.get("focusable") == "true"]

    print(f"{len(nodes)} nodes, {len(announced)} with words, "
          f"{len(clickable)} clickable, {len(focusable)} focusable")
    for line in leaves:
        print(f"  {line}")

    failures = []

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

    silent = [n for n in nodes
              if (n.get("clickable") == "true" or n.get("focusable") == "true")
              and not words_of(n, children)]
    if silent:
        print(f"\n{len(silent)} clickable or focusable node(s) with nothing to announce:")
        for node in silent:
            print(f"  {node.get('class')} {node.get('bounds')}")
        failures.append(f"{len(silent)} silent focus stop(s)")

    # After a model has been installed the status line must stop saying it is downloading: a
    # screen reader user hears that line first and would think the download never finished.
    if settled:
        status_lines = [n.get("content-desc") or "" for n in nodes
                        if (n.get("content-desc") or "").startswith("Status:")]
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
            print(f"\nsomething still says it is downloading after the install: {still_downloading[0]!r}")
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
    sys.exit(main(arguments[0], part=part, settled="--settled" in sys.argv[1:]))
