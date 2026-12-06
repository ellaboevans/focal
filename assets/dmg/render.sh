#!/bin/sh
# Renders background.html to background.png (640×400) and background@2x.png
# with Google Chrome. Only needed after changing the design; the PNGs are
# committed, and release.sh uses them.
set -eu
cd "$(dirname "$0")"
chrome="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
profile=$(mktemp -d "${TMPDIR:-/tmp}/focal-render.XXXXXX")
trap 'rm -rf "$profile"' EXIT
for scale in 1 2; do
  out="background.png"; [ "$scale" = 2 ] && out="background@2x.png"
  "$chrome" --headless=new --disable-gpu --hide-scrollbars --no-first-run --user-data-dir="$profile" \
    --allow-file-access-from-files --force-device-scale-factor="$scale" --window-size=640,400 \
    --virtual-time-budget=2000 --screenshot="$PWD/$out" "file://$PWD/background.html" >/dev/null 2>&1
  printf 'Rendered %s (%s)\n' "$out" "$(sips -g pixelWidth -g pixelHeight "$out" | awk '/pixel/ {printf "%s ", $2}')"
done
