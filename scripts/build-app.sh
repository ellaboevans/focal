#!/bin/sh
# Builds build/Focal.app and signs it. FOCAL_BUILD_MODE=debug for a debug build.
# Offers to install the Xcode Command Line Tools or Rust if they're missing
# (FOCAL_YES=1 agrees without asking). For release.sh: FOCAL_UNIVERSAL=1 builds
# one binary for Apple silicon and Intel Macs, and FOCAL_RELEASE=1 adds the
# secure timestamp notarization requires.
set -eu
cd "$(dirname "$0")/.."
. scripts/ensure-toolchain.sh
mode="${FOCAL_BUILD_MODE:-release}"
if [ "${FOCAL_UNIVERSAL:-}" = 1 ]; then
  [ "$mode" = release ] || { printf 'A universal build is a release build.\n' >&2; exit 1; }
  targets="aarch64-apple-darwin x86_64-apple-darwin"
  if command -v rustup >/dev/null 2>&1; then
    # shellcheck disable=SC2086
    rustup target add $targets
  fi
  for target in $targets; do
    cargo build --release --locked -p focal --target "$target"
  done
  binary="target/universal-apple-darwin/release/focal"
  mkdir -p "$(dirname "$binary")"
  lipo -create -output "$binary" target/aarch64-apple-darwin/release/focal target/x86_64-apple-darwin/release/focal
else
  case "$mode" in
    debug) cargo build --locked -p focal ;;
    release) cargo build --release --locked -p focal ;;
    *) printf "Unknown build mode: %s\n" "$mode" >&2; exit 1 ;;
  esac
  binary="target/$mode/focal"
fi
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
# A new build number every build: macOS caches app icons (the Dock, the
# app launcher) by bundle ID and build, so with a fixed one a new icon
# never shows. Commits, then seconds since 1970: always increasing.
build="$(git rev-list --count HEAD 2>/dev/null || echo 0).$(date +%s)"
app="build/Focal.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$binary" "$app/Contents/MacOS/focal"
icon_key=""
if [ -f assets/AppIcon.icns ]; then
  cp assets/AppIcon.icns "$app/Contents/Resources/AppIcon.icns"
  icon_key="<key>CFBundleIconFile</key><string>AppIcon</string>"
fi
# LSBackgroundOnly: the process never activates, not even at launch, so it
# can never take focus from the app you are working in (ADR-033). The
# menu-bar item still works (spike S9).
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>focal</string>
<key>CFBundleIdentifier</key><string>io.github.ellaboevans.focal</string>
<key>CFBundleName</key><string>Focal</string>
<key>CFBundleDisplayName</key><string>Focal</string>
$icon_key
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$build</string>
<key>LSMinimumSystemVersion</key><string>14.0</string>
<key>LSBackgroundOnly</key><true/>
<key>NSHighResolutionCapable</key><true/>
<key>CFBundleURLTypes</key><array><dict>
<key>CFBundleURLName</key><string>io.github.ellaboevans.focal</string>
<key>CFBundleURLSchemes</key><array><string>focal</string></array>
</dict></array>
</dict></plist>
PLIST
# Focal needs no permissions, but macOS ties the login item (and any future
# opt-in permission) to the app's signature. An ad-hoc signature is just a
# hash of this build, so every update looks like a new app. A real identity
# keeps them across builds. In order: FOCAL_SIGN_IDENTITY if set, else the identity
# saved by `install-app.sh --choose-identity` (if still in the keychain), else
# the first Developer ID or Apple Development certificate.
saved_identity_file=".signing-identity"
identity="${FOCAL_SIGN_IDENTITY:-}"
identities=$(security find-identity -v -p codesigning 2>/dev/null || true)
if [ -z "$identity" ] && [ -f "$saved_identity_file" ]; then
  saved=$(tr -d '[:space:]' < "$saved_identity_file")
  if [ -n "$saved" ] && printf '%s\n' "$identities" | grep -qF "$saved"; then
    identity="$saved"
  else
    printf 'Saved signing identity %s is no longer in the keychain; run install-app.sh --choose-identity to pick another.\n' "$saved" >&2
  fi
fi
if [ -z "$identity" ]; then
  for kind in "Developer ID Application" "Apple Development"; do
    identity=$(printf '%s\n' "$identities" | sed -n "s/.*\"\($kind: .*\)\"/\1/p" | head -n 1)
    [ -n "$identity" ] && break
  done
fi
if [ -z "$identity" ]; then
  identity="-"
  printf 'No signing identity found: signing ad hoc, so Launch at Login may need re-approving after each update.\n' >&2
fi
# The hardened runtime is required for notarization, and Focal needs none of
# the exceptions it can grant (it only receives Apple Events, for focal://
# links). Release builds also get a secure timestamp, which needs the network.
if [ "${FOCAL_RELEASE:-}" = 1 ]; then
  codesign --force --options runtime --timestamp --sign "$identity" "$app"
else
  codesign --force --options runtime --sign "$identity" "$app"
fi
printf 'Built %s (signed by %s)\n' "$app" "$identity"
