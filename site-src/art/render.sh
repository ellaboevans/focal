#!/bin/sh
# Renders the presets in art.html with Google Chrome: WebP for the site
# (site/img/art/), and PNG at 1x and 2x for the DMG background
# (assets/dmg/art.png, art@2x.png). Only needed after changing art.html;
# the images are committed. Needs cwebp (brew install webp).
set -eu
cd "$(dirname "$0")"
here=$PWD
site="$here/../../site/img/art"
dmg="$here/../../assets/dmg"
mkdir -p "$site"
chrome="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
tmp=$(mktemp -d "${TMPDIR:-/tmp}/focal-art.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
shot() { # preset scale width height out.png
  "$chrome" --headless=new --use-angle=swiftshader --enable-unsafe-swiftshader --hide-scrollbars --no-first-run \
    --user-data-dir="$tmp/profile-$1-$2" --allow-file-access-from-files --force-device-scale-factor="$2" \
    --window-size="$3,$4" --virtual-time-budget=20000 --screenshot="$5" "file://$here/art.html?preset=$1&scale=$2" >/dev/null 2>&1
}
for p in hero aurora ember dusk tide; do
  shot "$p" 2 1600 1000 "$tmp/$p.png"
  cwebp -quiet -q 82 -resize 2400 0 "$tmp/$p.png" -o "$site/$p.webp"
  cwebp -quiet -q 78 -resize 1200 0 "$tmp/$p.png" -o "$site/$p-sm.webp"
  printf 'Rendered %s (%s KB)\n' "img/art/$p.webp" "$(( $(wc -c < "$site/$p.webp") / 1024 ))"
done
# The DMG window's art, drawn a little larger than the 640×400 window so
# background.html can let it bleed past the edges.
shot dmg 1 660 422 "$dmg/art.png"
shot dmg 2 660 422 "$dmg/art@2x.png"
printf 'Rendered assets/dmg/art.png and art@2x.png\n'
