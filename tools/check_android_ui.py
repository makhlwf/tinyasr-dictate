#!/usr/bin/env python3
"""Check the accessibility tree the app actually publishes on the emulator.

TalkBack reads what is in this tree, so this is the closest a headless run can get to
"would a screen reader find the controls". It fails loudly when a control is missing or
has no description, rather than reporting a green tick for an app nobody can use.
"""
import sys
import xml.etree.ElementTree as ET

# What must be reachable: the status line, the listening button, the section headings and
# the model list. Each entry is a fragment that must appear in a content-desc or a text.
REQUIRED = [
    "Status:",
    "Start listening",
    "What it hears, as you speak",
    "Models",
]


def main(path: str) -> int:
    tree = ET.parse(path)
    nodes = list(tree.iter("node"))
    described = []
    for node in nodes:
        text = (node.get("text") or "").strip()
        description = (node.get("content-desc") or "").strip()
        if text or description:
            described.append(text or description)
    print(f"{len(nodes)} nodes, {len(described)} with text or a description")
    for line in described:
        print(f"  {line}")

    missing = [
        wanted
        for wanted in REQUIRED
        if not any(wanted.lower() in line.lower() for line in described)
    ]
    if missing:
        print("\nMISSING from the accessibility tree:")
        for wanted in missing:
            print(f"  {wanted}")
        return 1
    print("\nEvery required control is in the accessibility tree with text TalkBack can read.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
