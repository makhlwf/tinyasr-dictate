#!/usr/bin/env python3
"""Print the screen coordinates of the first node whose words contain a fragment.

The tree the app publishes is the one TalkBack reads, so a tap aimed with this lands on the
control a screen reader announces. Used to open and close the language list, which has no
fixed position on the screen.
"""
import sys
import xml.etree.ElementTree as ET

# The app wraps every language name in a first-strong isolate and a pop directional isolate, so a
# right-to-left name cannot drag the rest of the line with it. Those two characters sit between
# the name and the comma after it, so a search for "English," would miss "\u2068English\u2069,".
ISOLATES = str.maketrans("", "", "\u2068\u2069")


def plain(text: str) -> str:
    return text.translate(ISOLATES)


def centre(bounds: str) -> tuple[int, int]:
    parts = bounds.replace("][", ",").strip("[]").split(",")
    left, top, right, bottom = (int(p) for p in parts)
    return (left + right) // 2, (top + bottom) // 2


def main(path: str, wanted: str) -> int:
    tree = ET.parse(path)
    for node in tree.iter("node"):
        words = " ".join(
            part for part in ((node.get("text") or "").strip(),
                              (node.get("content-desc") or "").strip()) if part
        )
        if plain(wanted).lower() in plain(words).lower():
            x, y = centre(node.get("bounds") or "")
            print(f"{x} {y}")
            return 0
    print(f"nothing in the tree says {wanted!r}", file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1], sys.argv[2]))
