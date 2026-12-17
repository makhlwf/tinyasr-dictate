#!/usr/bin/env python3
"""Print the screen coordinates of the first node whose words contain a fragment.

The tree the app publishes is the one TalkBack reads, so a tap aimed with this lands on the
control a screen reader announces. Used to open and close the language list, which has no
fixed position on the screen.
"""
import sys
import xml.etree.ElementTree as ET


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
        if wanted.lower() in words.lower():
            x, y = centre(node.get("bounds") or "")
            print(f"{x} {y}")
            return 0
    print(f"nothing in the tree says {wanted!r}", file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1], sys.argv[2]))
