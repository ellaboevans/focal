#!/bin/sh
# Renders the share cards in this folder with Google Chrome, 1200×630 each:
# home.html -> site/img/og.jpg, changelog.html -> site/img/og-changelog.jpg,
# windows.html -> site/img/og-windows.jpg, support.html -> site/img/og-support.jpg.
# After changing a card, bump the ?v= on its og:image and twitter:image tags
# so X, LinkedIn and the rest fetch the new picture.
set -eu
cd "$(dirname "$0")"
chrome="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
profile=$(mktemp -d "${TMPDIR:-/tmp}/focal-og.XXXXXX")
trap 'rm -rf "$profile"' EXIT
for pair in home:og changelog:og-changelog windows:og-windows support:og-support; do
  src=${pair%%:*}; out=../../site/img/${pair#*:}.jpg; png="$profile/$src.png"
  "$chrome" --headless=new --disable-gpu --hide-scrollbars --no-first-run --user-data-dir="$profile" \
    --allow-file-access-from-files --force-device-scale-factor=1 --window-size=1200,630 \
    --virtual-time-budget=3000 --screenshot="$png" "file://$PWD/$src.html" >/dev/null 2>&1
  sips -s format jpeg -s formatOptions 88 "$png" --out "$out" >/dev/null
  printf 'Rendered %s (%s bytes)\n' "${out#../../}" "$(wc -c < "$out" | tr -d ' ')"
done
