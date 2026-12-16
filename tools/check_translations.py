#!/usr/bin/env python3
"""Check every catalog in po/ against the strings the code actually asks for.

gettext itself will happily compile a catalog whose msgid no longer exists in the source, and it
will happily compile a translation that dropped a %s. The first means a translation silently
stops being used; the second means a sentence with a missing value. Both are cheap to catch here.

This runs without gettext installed, which matters because the sandbox that writes the catalogs
has no xgettext: the msgids are read straight out of the source.
"""
import glob
import json
import os
import re
import sys


def source_strings() -> dict[str, str]:
    """Every string the app asks for, desktop and phone.

    The desktop calls t(), the phone calls Strings.t(); both read the same catalogs, so both
    have to be in the same check.
    """
    found: dict[str, str] = {}
    patterns = [
        (r'\bt\(\s*"((?:[^"\\]|\\.)*)"', "src/*.rs"),
        (r'\bt\(\s*"((?:[^"\\]|\\.)*)"', "crates/core/src/*.rs"),
        (r'Strings\.t\(\s*"((?:[^"\\]|\\.)*)"', "android/app/src/main/java/app/tinyasr/dictate/*.kt"),
    ]
    for pattern, glob_pattern in patterns:
        for path in sorted(glob.glob(glob_pattern)):
            text = open(path, encoding="utf-8").read()
            for match in re.finditer(pattern, text):
                found.setdefault(match.group(1), path)
    return found


def po_entries(path: str) -> list[tuple[str, str]]:
    text = open(path, encoding="utf-8").read()
    entries = []
    msgid = msgstr = None
    for block in text.split("\n\n"):
        msgid = msgstr = None
        for line in block.split("\n"):
            if line.startswith("msgid "):
                msgid = line[6:].strip().strip('"')
            elif line.startswith("msgstr "):
                msgstr = line[7:].strip().strip('"')
        if msgid:
            entries.append((msgid, msgstr or ""))
    return entries


def main() -> int:
    strings = source_strings()
    problems = 0
    catalogs = sorted(glob.glob("po/*.po"))
    if not catalogs:
        print("no catalogs in po/ yet")
        return 0
    for path in catalogs:
        entries = po_entries(path)
        print(f"{path}: {len(entries)} entries")
        for msgid, msgstr in entries:
            if msgid not in strings:
                print(f"  not in the source any more: {msgid!r}")
                problems += 1
                continue
            if not msgstr:
                print(f"  untranslated: {msgid!r}")
                problems += 1
                continue
            wanted = msgid.count("%s")
            got = msgstr.count("%s")
            if wanted != got:
                print(f"  {wanted} placeholder(s) in the source, {got} in the translation: {msgid!r}")
                problems += 1
        missing = [msgid for msgid in strings if msgid not in {m for m, _ in entries}]
        if missing:
            print(f"  {len(missing)} string(s) in the source with no entry here")
            for msgid in missing:
                print(f"    {msgid!r}")

        # The phone reads the catalogs as JSON from its assets. Those files are generated from
        # these catalogs, so a mismatch means the phone and the window disagree.
        language = os.path.basename(path)[:-3]
        asset = f"android/app/src/main/assets/translations/{language}.json"
        if os.path.exists(asset):
            phone = json.load(open(asset, encoding="utf-8"))
            window = {m: t for m, t in entries if t}
            if phone != window:
                print(f"  {asset} does not match this catalog")
                problems += 1
        else:
            print(f"  no phone asset at {asset}")
    if problems:
        print(f"\n{problems} problem(s)")
        return 1
    print("\nEvery catalog matches the source, and every translation keeps its placeholders.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
