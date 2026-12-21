#!/usr/bin/env python3
"""Copies the site's shared base styles from site/index.html to its other pages.

Every page carries its CSS inline (no extra request, works from a file). The
part they share (type, colours, navigation, buttons, art, footer and the
settings people choose, like Reduce Motion) sits between these two lines in
each page's <style>:

    /* ======== Shared base: start ========
    ...
    /* ======== Shared base: end ======== */

index.html holds the copy you edit. Run this after changing it:

    python3 scripts/sync-site-base.py           # copy it to the other pages
    python3 scripts/sync-site-base.py --check   # fail if any page differs (CI)
"""
import pathlib
import sys

SITE = pathlib.Path(__file__).resolve().parent.parent / "site"
SOURCE = "index.html"
PAGES = ["changelog.html", "windows.html", "support.html"]
START = "/* ======== Shared base: start ========"
END = "/* ======== Shared base: end ======== */"


def block(text, name):
    start = text.find(START)
    end = text.find(END)
    if start < 0 or end < start:
        sys.exit(f"{name}: no shared base block (the start and end lines are missing or out of order)")
    if text.count(START) != 1 or text.count(END) != 1:
        sys.exit(f"{name}: the shared base block appears more than once")
    return start, end + len(END)


def main():
    check = "--check" in sys.argv[1:]
    source = (SITE / SOURCE).read_text(encoding="utf-8")
    s, e = block(source, SOURCE)
    base = source[s:e]
    stale = []
    for name in PAGES:
        path = SITE / name
        text = path.read_text(encoding="utf-8")
        ps, pe = block(text, name)
        if text[ps:pe] == base:
            continue
        stale.append(name)
        if not check:
            path.write_text(text[:ps] + base + text[pe:], encoding="utf-8")
            print(f"updated site/{name}")
    if check and stale:
        print("The shared base styles differ from site/index.html in: " + ", ".join(f"site/{n}" for n in stale))
        print("Run: python3 scripts/sync-site-base.py")
        sys.exit(1)
    if not stale:
        print("shared base styles are in step")


if __name__ == "__main__":
    main()
