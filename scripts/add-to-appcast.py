#!/usr/bin/env python3
"""Adds a published release to the Mac update feed, site/appcast/macos.xml
(ADR-036). Run it after the release is published on GitHub, in the same
change as the release's changelog entry:

    scripts/add-to-appcast.py 1.5.0

It needs dist/Focal.dmg and dist/Focal.dmg.sparkle from release.sh, and the
release's entry in site/changelog.html, whose text becomes the notes in
Focal's update window. It refuses when the DMG on GitHub isn't this one, so
the feed can only ever offer the file that was signed.
"""

import hashlib
import html
import re
import sys
import urllib.request
from email.utils import formatdate
from html.parser import HTMLParser
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FEED = ROOT / "site/appcast/macos.xml"
CHANGELOG = ROOT / "site/changelog.html"
DMG = ROOT / "dist/Focal.dmg"
SPARKLE = ROOT / "dist/Focal.dmg.sparkle"
DOWNLOAD = "https://github.com/ellaboevans/focal/releases/download/v{v}/{name}"
MINIMUM_MACOS = "14.0"


def fail(message):
    sys.exit(f"add-to-appcast: {message}")


class Notes(HTMLParser):
    """The changelog entry, as plain HTML for Sparkle's notes view: its title,
    summary and lists, without the version line, links or class names, and
    without the bullets that start "On Windows"."""

    KEEP = {"h2", "h4", "p", "ul", "li", "b", "code", "strong", "em"}

    def __init__(self):
        super().__init__(convert_charrefs=False)
        self.out, self.skip, self.depth = [], 0, 0
        self.item = None

    def handle_starttag(self, tag, attrs):
        cls = dict(attrs).get("class", "")
        if self.skip:
            self.skip += tag not in ("br", "img")
            return
        if "rel-head" in cls or "rel-links" in cls:
            self.skip = 1
            return
        if tag == "li":
            self.item = []
        if tag in self.KEEP:
            self.emit(f"<{tag}>")

    def handle_endtag(self, tag):
        if self.skip:
            self.skip -= 1
            return
        if tag in self.KEEP:
            self.emit(f"</{tag}>")
        if tag == "li" and self.item is not None:
            text = "".join(self.item)
            self.item = None
            if not re.match(r"<li>\s*<b>On Windows", text):
                self.out.append(text)

    def handle_data(self, data):
        if not self.skip:
            self.emit(data)

    def handle_entityref(self, name):
        self.handle_data(f"&{name};")

    def handle_charref(self, name):
        self.handle_data(f"&#{name};")

    def emit(self, text):
        (self.item if self.item is not None else self.out).append(text)


def notes(version):
    page = CHANGELOG.read_text(encoding="utf-8")
    m = re.search(rf'<article class="release[^"]*" id="v{re.escape(version)}".*?</article>', page, re.S)
    if not m:
        fail(f"site/changelog.html has no entry for {version}; add it first")
    parser = Notes()
    parser.feed(m.group(0))
    text = re.sub(r"\s+", " ", "".join(parser.out)).strip()
    text = text.replace("<article>", "").replace("</article>", "")
    return re.sub(r"<ul>\s*</ul>", "", text)


def sparkle_fields():
    if not SPARKLE.exists():
        fail("no dist/Focal.dmg.sparkle: run scripts/release.sh for this version first")
    fields = dict(line.split("=", 1) for line in SPARKLE.read_text().splitlines() if "=" in line)
    for key in ("version", "build", "signature", "length"):
        if not fields.get(key):
            fail(f"dist/Focal.dmg.sparkle has no {key}")
    return fields


def check_published(version):
    local = hashlib.sha256(DMG.read_bytes()).hexdigest()
    url = DOWNLOAD.format(v=version, name="Focal.dmg.sha256")
    try:
        with urllib.request.urlopen(url, timeout=30) as r:
            published = r.read().decode().split()[0]
    except Exception as e:  # noqa: BLE001
        fail(f"could not read {url} ({e}); is v{version} published?")
    if published != local:
        fail(f"the Focal.dmg published for v{version} is not dist/Focal.dmg (SHA-256 {published} vs {local})")


def main():
    if len(sys.argv) != 2 or not re.fullmatch(r"\d+\.\d+\.\d+", sys.argv[1]):
        fail("usage: scripts/add-to-appcast.py <version>, e.g. 1.5.0")
    version = sys.argv[1]
    fields = sparkle_fields()
    if fields["version"] != version:
        fail(f"dist/ holds Focal {fields['version']}, not {version}")
    feed = FEED.read_text(encoding="utf-8")
    if f"<sparkle:shortVersionString>{version}<" in feed:
        fail(f"the feed already has {version}")
    check_published(version)
    url = DOWNLOAD.format(v=version, name="Focal.dmg")
    item = f"""    <item>
      <title>Focal {version}</title>
      <pubDate>{formatdate(usegmt=True)}</pubDate>
      <sparkle:version>{html.escape(fields["build"])}</sparkle:version>
      <sparkle:shortVersionString>{version}</sparkle:shortVersionString>
      <sparkle:minimumSystemVersion>{MINIMUM_MACOS}</sparkle:minimumSystemVersion>
      <sparkle:fullReleaseNotesLink>https://tryfocal.elabo.me/changelog</sparkle:fullReleaseNotesLink>
      <description><![CDATA[{notes(version)}]]></description>
      <enclosure url="{url}" length="{fields["length"]}" type="application/octet-stream" sparkle:edSignature="{fields["signature"]}"/>
    </item>
"""
    marker = "<language>en</language>\n"
    if marker not in feed:
        fail("the feed's channel header changed; add the item by hand after it")
    FEED.write_text(feed.replace(marker, marker + item, 1), encoding="utf-8")
    print(f"Added Focal {version} to {FEED.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
