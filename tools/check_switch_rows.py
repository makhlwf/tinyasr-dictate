#!/usr/bin/env python3
"""Check that no switch sits on top of its own label.

The screenshots showed it and the words did not: "Type the text into the focused field" ran under
the switch and was cut off at font scale 1.0. A screen reader user never sees it, but anyone
looking at the screen does, and a label that is clipped is a label that cannot be read.

Compose publishes the row as a checkable node with the label and the switch as children, so the
geometry is in the tree: the label's right edge has to stop before the switch's left edge.
"""
import re
import sys
import xml.etree.ElementTree as ET


def bounds(node):
    hit = re.match(r"\[(-?\d+),(-?\d+)\]\[(-?\d+),(-?\d+)\]", node.get("bounds") or "")
    if not hit:
        return None
    return tuple(int(part) for part in hit.groups())


def main(paths) -> int:
    failures = []
    rows = 0
    for path in paths:
        tree = ET.parse(path)
        for node in tree.iter("node"):
            if node.get("checkable") != "true":
                continue
            children = node.findall("node")
            row = bounds(node)
            labels = [c for c in children if (c.get("text") or "").strip() and bounds(c)]
            # The row publishes a merged copy of itself as a child with the row's own bounds; that
            # is not the switch, and taking it as one reported a switch starting at the row's left
            # edge. The switch is the child in the right half of the row.
            others = [c for c in children
                      if not (c.get("text") or "").strip() and bounds(c) and bounds(c) != row
                      and bounds(c)[0] > row[0] + (row[2] - row[0]) // 2]
            if not labels or not others:
                # Nothing measurable in this dump: a row clipped by the screen edge can lose its
                # switch entirely, and a row with no switch in the tree is not a pass.
                continue
            rows += 1
            switch = max(others, key=lambda c: bounds(c)[0])
            switch_left = bounds(switch)[0]
            for label in labels:
                left, top, right, bottom = bounds(label)
                if right > switch_left:
                    words = (label.get("text") or "").strip()
                    print(f"{path}: '{words}' ends at x={right} but its switch starts at x={switch_left}")
                    failures.append(words)
    print(f"{rows} switch row(s) across {len(paths)} dump(s)")
    if failures:
        print(f"\nFAILED: {len(failures)} switch label(s) run under their switch")
        return 1
    print("every switch label stops before its switch")
    return 0


if __name__ == "__main__":
    if len(sys.argv) < 2:
        print("give at least one uiautomator dump")
        sys.exit(2)
    sys.exit(main(sys.argv[1:]))
