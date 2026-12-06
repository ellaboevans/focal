#!/bin/sh
# Renders the share cards in this folder with Google Chrome:
# changelog.html -> site/img/og-changelog.jpg (1200×630).
set -eu
cd "$(dirname "$0")"
chrome="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
profile=$(mktemp -d "${TMPDIR:-/tmp}/focal-og.XXXXXX")
png="$profile/card.png"
trap 'rm -rf "$profile"' EXIT
"$chrome" --headless=new --disable-gpu --hide-scrollbars --no-first-run --user-data-dir="$profile" \
  --allow-file-access-from-files --force-device-scale-factor=1 --window-size=1200,630 \
  --virtual-time-budget=3000 --screenshot="$png" "file://$PWD/changelog.html" >/dev/null 2>&1
sips -s format jpeg -s formatOptions 88 "$png" --out ../../site/img/og-changelog.jpg >/dev/null
printf 'Rendered site/img/og-changelog.jpg (%s bytes)\n' "$(wc -c < ../../site/img/og-changelog.jpg | tr -d ' ')"
