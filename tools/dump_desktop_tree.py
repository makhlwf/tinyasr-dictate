#!/usr/bin/env python3
"""Dump the accessibility tree the desktop window publishes, the way a screen reader sees it.

The phone has an emulator that dumps uiautomator's tree; this is the same idea for the window,
using AT-SPI, which is the bus Orca and every other Linux screen reader read. It launches the
binary, waits for its window to appear, writes the tree as XML and stops the app again.

Usage: dump_desktop_tree.py <binary> <output.xml> [seconds-to-wait]
"""
import subprocess
import sys
import time
import xml.etree.ElementTree as ET

import pyatspi


def text_of(accessible) -> str:
    try:
        text = accessible.queryText()
        return (text.getText(0, text.characterCount) or "").strip()
    except NotImplementedError:
        return ""
    except Exception:
        return ""


def describe(accessible, parent: ET.Element) -> None:
    try:
        role = accessible.getRoleName()
        name = accessible.name or ""
        states = accessible.getState()
        showing = states.contains(pyatspi.STATE_SHOWING)
        focusable = states.contains(pyatspi.STATE_FOCUSABLE)
    except Exception:
        return
    node = ET.SubElement(
        parent,
        "node",
        {
            "role": role,
            "name": name,
            "text": text_of(accessible),
            "showing": "true" if showing else "false",
            "focusable": "true" if focusable else "false",
        },
    )
    try:
        count = accessible.childCount
    except Exception:
        count = 0
    for index in range(count):
        try:
            child = accessible.getChildAtIndex(index)
        except Exception:
            continue
        describe(child, node)


def find_app(wanted: str, seconds: float):
    deadline = time.time() + seconds
    while time.time() < deadline:
        desktop = pyatspi.Registry.getDesktop(0)
        for index in range(desktop.childCount):
            application = desktop.getChildAtIndex(index)
            if application is None:
                continue
            if wanted.lower() in (application.name or "").lower():
                return application
        time.sleep(1)
    return None


def main(argv: list[str]) -> int:
    binary, output = argv[0], argv[1]
    wait = float(argv[2]) if len(argv) > 2 else 90.0

    app = subprocess.Popen([binary], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        application = find_app("tinyasr", wait)
        if application is None:
            print(f"AT-SPI never listed an application for {binary}: nothing to dump")
            print("applications on the bus: ", end="")
            desktop = pyatspi.Registry.getDesktop(0)
            print([desktop.getChildAtIndex(i).name for i in range(desktop.childCount)])
            return 2
        root = ET.Element("tree", {"application": application.name or ""})
        describe(application, root)
        ET.ElementTree(root).write(output, encoding="utf-8", xml_declaration=True)
        nodes = list(root.iter("node"))
        print(f"{len(nodes)} nodes from {application.name!r}, written to {output}")
        return 0
    finally:
        app.terminate()
        try:
            app.wait(timeout=10)
        except subprocess.TimeoutExpired:
            app.kill()


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
