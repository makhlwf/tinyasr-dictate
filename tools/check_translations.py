#!/usr/bin/env python3
"""Check every catalog in po/ against the strings the code actually asks for.

gettext itself will happily compile a catalog whose msgid no longer exists in the source, and it
will happily compile a translation that dropped a %s. The first means a translation silently
stops being used; the second means a sentence with a missing value. Both are cheap to catch here.

This runs without gettext installed, which matters because the sandbox that writes the catalogs
has no xgettext: the msgids are read straight out of the source.
"""
import glob
import re
import sys


def source_strings() -> dict[str, str]:
    found: dict[str, str] = {}
    for path in sorted(glob.glob("src/*.rs") + glob.glob("crates/core/src/*.rs")):
        text = open(path, encoding="utf-8").read()
        for match in re.finditer(r'\bt\(\s*"((?:[^"\\]|\\.)*)"\s*\)', text):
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
    if problems:
        print(f"\n{problems} problem(s)")
        return 1
    print("\nEvery catalog matches the source, and every translation keeps its placeholders.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
