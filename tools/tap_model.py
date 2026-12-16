#!/usr/bin/env python3
"""Print the screen coordinates of the first model row's Download button.

The accessibility tree the app publishes is the same one TalkBack reads, so the button the
tap lands on is the button a screen reader announces. Coordinates come from the node's
bounds, in the middle of it.
"""
import sys
import xml.etree.ElementTree as ET


def centre(bounds: str) -> tuple[int, int]:
    parts = bounds.replace("][", ",").strip("[]").split(",")
    left, top, right, bottom = (int(p) for p in parts)
    return (left + right) // 2, (top + bottom) // 2


def main(path: str) -> int:
    tree = ET.parse(path)
    for node in tree.iter("node"):
        text = (node.get("text") or "").strip()
        description = (node.get("content-desc") or "").strip()
        if text.startswith("Download ") or description.startswith("Download "):
            x, y = centre(node.get("bounds") or "")
            print(f"{x} {y}")
            return 0
    print("no Download button in the tree", file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
