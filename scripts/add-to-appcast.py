#!/usr/bin/env python3
"""Adds a published release to the update feeds (ADR-036): the Mac's,
site/appcast/macos.xml, and Windows', site/appcast/windows.xml. Run it on
the Mac after the release is published on GitHub, in the same change as
the release's changelog entry:

    scripts/add-to-appcast.py 1.5.0

Mac: it needs dist/Focal.dmg and dist/Focal.dmg.sparkle from release.sh,
and refuses when the DMG on GitHub isn't this one.

Windows: it downloads Focal-Setup.exe from the release, checks it against
the release's Focal-Setup.exe.sha256, and signs it with the update key in
your keychain. A release without the installer is added for the Mac only.

The release's entry in site/changelog.html becomes the notes in the update
window. A feed that already has the version is left alone, so running it
again after the Windows installer is uploaded adds just that.
"""

import hashlib
import html
import re
import subprocess
import sys
import tempfile
import urllib.error
import urllib.request
from email.utils import formatdate
from html.parser import HTMLParser
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MAC_FEED = ROOT / "site/appcast/macos.xml"
WINDOWS_FEED = ROOT / "site/appcast/windows.xml"
CHANGELOG = ROOT / "site/changelog.html"
DMG = ROOT / "dist/Focal.dmg"
SPARKLE = ROOT / "dist/Focal.dmg.sparkle"
DOWNLOAD = "https://github.com/ellaboevans/focal/releases/download/v{v}/{name}"
MINIMUM_MACOS = "14.0"
# WinSparkle shows the notes in Windows' old HTML view, which in dark mode
# draws black text on a near-black background, in Times. So the Windows
# notes bring their own colours and font.
WINDOWS_NOTES_STYLE = (
    '<style>body{background:#fff;color:#1a1a1a;font:13px/1.45 "Segoe UI",sans-serif;margin:10px 14px}'
    "h2{font-size:16px;margin:0 0 6px}h4{font-size:13px;margin:14px 0 4px}p{margin:0 0 8px}"
    "ul{margin:4px 0 0;padding-left:20px}li{margin:0 0 6px}code{font:12px Consolas,monospace}</style>"
)
# No minimum for Windows: WinSparkle checks it against the version Windows
# reports, which is 6.2 in Focal 1.5.0 (built without a manifest), so it
# turned every update down. The installer refuses Windows before 11 22H2.
# Inno Setup: install with no questions, and focal.iss quits Focal first and
# starts it again afterwards.
INSTALLER_ARGUMENTS = "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART"


def fail(message):
    sys.exit(f"add-to-appcast: {message}")


class Notes(HTMLParser):
    """The changelog entry, as plain HTML for the update window's notes: its
    title, summary and lists, without the version line, links or class
    names, and without the bullets for the other system (those that start
    "On Windows" in the Mac's notes, and "On the Mac" in Windows')."""

    KEEP = {"h2", "h4", "p", "ul", "li", "b", "code", "strong", "em"}

    def __init__(self, other):
        super().__init__(convert_charrefs=False)
        self.out, self.skip, self.depth = [], 0, 0
        self.item = None
        self.other = other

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
            if not re.match(rf"<li>\s*<b>On {self.other}", text):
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


def notes(version, other):
    page = CHANGELOG.read_text(encoding="utf-8")
    m = re.search(rf'<article class="release[^"]*" id="v{re.escape(version)}".*?</article>', page, re.S)
    if not m:
        fail(f"site/changelog.html has no entry for {version}; add it first")
    parser = Notes(other)
    parser.feed(m.group(0))
    text = re.sub(r"\s+", " ", "".join(parser.out)).strip()
    text = text.replace("<article>", "").replace("</article>", "")
    text = re.sub(r"<ul>\s*</ul>", "", text)
    # A heading whose items were all for the other system: drop it too.
    return re.sub(r"<h4>[^<]*</h4>\s*(?=<h4>|$)", "", text).strip()


def sparkle_fields():
    if not SPARKLE.exists():
        fail("no dist/Focal.dmg.sparkle: run scripts/release.sh for this version first")
    fields = dict(line.split("=", 1) for line in SPARKLE.read_text().splitlines() if "=" in line)
    for key in ("version", "build", "signature", "length"):
        if not fields.get(key):
            fail(f"dist/Focal.dmg.sparkle has no {key}")
    return fields


def fetch(url):
    with urllib.request.urlopen(url, timeout=120) as r:
        return r.read()


def published_sha(version, name):
    """The SHA-256 the release publishes for `name`, or None when it has no
    such file."""
    url = DOWNLOAD.format(v=version, name=f"{name}.sha256")
    try:
        return fetch(url).decode().split()[0]
    except urllib.error.HTTPError as e:
        if e.code == 404:
            return None
        fail(f"could not read {url} ({e})")
    except Exception as e:  # noqa: BLE001
        fail(f"could not read {url} ({e}); is v{version} published?")


def add(feed_path, version, item):
    feed = feed_path.read_text(encoding="utf-8")
    marker = "<language>en</language>\n"
    if marker not in feed:
        fail(f"{feed_path.name}'s channel header changed; add the item by hand after it")
    feed_path.write_text(feed.replace(marker, marker + item, 1), encoding="utf-8")
    print(f"Added Focal {version} to {feed_path.relative_to(ROOT)}")


def has(feed_path, version):
    return f"<sparkle:shortVersionString>{version}<" in feed_path.read_text(encoding="utf-8")


def mac(version):
    if has(MAC_FEED, version):
        print(f"{MAC_FEED.relative_to(ROOT)} already has {version}")
        return False
    fields = sparkle_fields()
    if fields["version"] != version:
        fail(f"dist/ holds Focal {fields['version']}, not {version}")
    published = published_sha(version, "Focal.dmg")
    if published is None:
        fail(f"v{version} has no Focal.dmg.sha256; is it published?")
    local = hashlib.sha256(DMG.read_bytes()).hexdigest()
    if published != local:
        fail(f"the Focal.dmg published for v{version} is not dist/Focal.dmg (SHA-256 {published} vs {local})")
    url = DOWNLOAD.format(v=version, name="Focal.dmg")
    add(MAC_FEED, version, f"""    <item>
      <title>Focal {version}</title>
      <pubDate>{formatdate(usegmt=True)}</pubDate>
      <sparkle:version>{html.escape(fields["build"])}</sparkle:version>
      <sparkle:shortVersionString>{version}</sparkle:shortVersionString>
      <sparkle:minimumSystemVersion>{MINIMUM_MACOS}</sparkle:minimumSystemVersion>
      <sparkle:fullReleaseNotesLink>https://tryfocal.elabo.me/changelog</sparkle:fullReleaseNotesLink>
      <description><![CDATA[{notes(version, "Windows")}]]></description>
      <enclosure url="{url}" length="{fields["length"]}" type="application/octet-stream" sparkle:edSignature="{fields["signature"]}"/>
    </item>
""")
    return True


def sign_update():
    """Sparkle's sign_update, which signs with the key in the keychain."""
    folder = subprocess.run([ROOT / "scripts/fetch-sparkle.sh"], check=True, capture_output=True, text=True).stdout.strip()
    return Path(folder) / "bin/sign_update"


def windows(version):
    if has(WINDOWS_FEED, version):
        print(f"{WINDOWS_FEED.relative_to(ROOT)} already has {version}")
        return False
    published = published_sha(version, "Focal-Setup.exe")
    if published is None:
        print(f"v{version} has no Windows installer yet; run this again once it's uploaded")
        return False
    url = DOWNLOAD.format(v=version, name="Focal-Setup.exe")
    with tempfile.TemporaryDirectory() as tmp:
        setup = Path(tmp) / "Focal-Setup.exe"
        setup.write_bytes(fetch(url))
        actual = hashlib.sha256(setup.read_bytes()).hexdigest()
        if actual != published:
            fail(f"the Focal-Setup.exe downloaded for v{version} doesn't match its .sha256 ({actual} vs {published})")
        signed = subprocess.run([sign_update(), setup], check=True, capture_output=True, text=True).stdout
    m = re.search(r'sparkle:edSignature="([^"]+)"\s+length="(\d+)"', signed)
    if not m:
        fail(f"sign_update gave no signature: {signed.strip()}")
    signature, length = m.groups()
    add(WINDOWS_FEED, version, f"""    <item>
      <title>Focal {version}</title>
      <pubDate>{formatdate(usegmt=True)}</pubDate>
      <sparkle:version>{version}</sparkle:version>
      <sparkle:shortVersionString>{version}</sparkle:shortVersionString>
      <sparkle:fullReleaseNotesLink>https://tryfocal.elabo.me/changelog</sparkle:fullReleaseNotesLink>
      <description><![CDATA[{WINDOWS_NOTES_STYLE}{notes(version, "the Mac")}]]></description>
      <enclosure url="{url}" length="{length}" type="application/octet-stream" sparkle:os="windows-x64" sparkle:installerArguments="{INSTALLER_ARGUMENTS}" sparkle:edSignature="{signature}"/>
    </item>
""")
    return True


def main():
    if len(sys.argv) != 2 or not re.fullmatch(r"\d+\.\d+\.\d+", sys.argv[1]):
        fail("usage: scripts/add-to-appcast.py <version>, e.g. 1.5.0")
    version = sys.argv[1]
    notes(version, "Windows")  # fails early without a changelog entry
    added = [mac(version), windows(version)]
    if not any(added):
        fail(f"nothing to add for {version}")


if __name__ == "__main__":
    main()
