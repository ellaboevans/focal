#!/bin/sh
# Downloads the pinned Sparkle release (the updater, ADR-035) into
# target/sparkle/<version>, checks its SHA-256, and prints that folder.
# Run again, it reuses the download. build-app.sh embeds its
# Sparkle.framework; release.sh uses its bin/sign_update.
set -eu
cd "$(dirname "$0")/.."
version=2.10.1
sha256=1a856d2a9edb8e628de88121d7be04cf0e2167f8641650b78fca00b14244cf27
dir="target/sparkle/$version"
if [ ! -d "$dir/Sparkle.framework" ]; then
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  archive="$tmp/Sparkle-$version.tar.xz"
  printf 'Downloading Sparkle %s\n' "$version" >&2
  curl -fsSL -o "$archive" "https://github.com/sparkle-project/Sparkle/releases/download/$version/Sparkle-$version.tar.xz"
  actual=$(shasum -a 256 "$archive" | cut -d ' ' -f 1)
  if [ "$actual" != "$sha256" ]; then
    printf 'Sparkle %s has the wrong SHA-256 (%s); not using it.\n' "$version" "$actual" >&2
    exit 1
  fi
  mkdir -p "$tmp/x"
  tar -xJf "$archive" -C "$tmp/x"
  mkdir -p "$(dirname "$dir")"
  rm -rf "$dir"
  mv "$tmp/x" "$dir"
fi
printf '%s\n' "$dir"
