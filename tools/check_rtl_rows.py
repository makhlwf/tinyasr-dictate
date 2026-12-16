#!/usr/bin/env python3
"""Check that a right-to-left language name cannot reorder the row it sits in.

A name in a right-to-left script, dropped into a left-to-right sentence, moves the numbers and
commas around it: the Arabic row rendered as "30 ,العربية megabytes, not installed", with the size
in front and the comma on the wrong side. The fix is a Unicode isolate around the name, and this
checks it on the emulator's own accessibility tree, which keeps the characters even though only a
screenshot shows the result.

The rows are found by scrolling, so several dumps are passed in and a name only has to appear in
one of them. A name that appears nowhere is reported as missing rather than passed silently, and
an occurrence without its isolate fails the run.
"""
import sys
import xml.etree.ElementTree as ET

# FIRST STRONG ISOLATE … POP DIRECTIONAL ISOLATE, and the directional isolates, any of which
# stops a name from flipping the sentence around it.
START = ("\u2068", "\u2066", "\u2067")
END = "\u2069"

RTL_NAMES = ["العربية", "עברית", "اردو"]


def texts_of(path: str) -> list[str]:
    tree = ET.parse(path)
    texts = []
    for node in tree.iter("node"):
        for attribute in ("text", "content-desc"):
            value = (node.get(attribute) or "").strip()
            if value:
                texts.append(value)
    return texts


def main(paths: list[str]) -> int:
    texts: list[str] = []
    for path in paths:
        texts.extend(texts_of(path))

    failures = []
    for name in RTL_NAMES:
        rows = sorted({text for text in texts if name in text})
        if not rows:
            print(f"{name}: not in any of the {len(paths)} dumps")
            failures.append(f"{name} not found")
            continue
        for row in rows:
            wrapped = any(f"{start}{name}{END}" in row for start in START)
            shown = row
            for start in START:
                shown = shown.replace(start, "<isolate>")
            shown = shown.replace(END, "<pop>")
            print(f"{name}: {'isolated' if wrapped else 'NOT ISOLATED'}: {shown}")
            if not wrapped:
                failures.append(f"{name} is not isolated")

    if failures:
        print("\nFAILED: " + "; ".join(failures))
        return 1
    print("\nEvery right-to-left name on screen is isolated from the sentence around it.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
