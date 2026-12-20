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
# Updates (ADR-035): Sparkle reads the feed below, and installs only an
# update signed with the private key that matches this public key (kept
# out of the repo, in ~/focal-keys). FOCAL_UPDATE_FEED and FOCAL_UPDATE_KEY
# override both, for testing against a local feed. FOCAL_NO_SPARKLE=1
# builds without the updater: Check for Updates then opens the changelog.
update_keys=""
if [ "${FOCAL_NO_SPARKLE:-}" != 1 ]; then
  sparkle=$(scripts/fetch-sparkle.sh)
  mkdir -p "$app/Contents/Frameworks"
  ditto "$sparkle/Sparkle.framework" "$app/Contents/Frameworks/Sparkle.framework"
  cp "$sparkle/LICENSE" "$app/Contents/Resources/Sparkle-LICENSE.txt"
  # The XPC services are only for sandboxed apps, and Focal isn't one.
  rm -rf "$app/Contents/Frameworks/Sparkle.framework/XPCServices" "$app/Contents/Frameworks/Sparkle.framework/Versions/B/XPCServices"
  feed="${FOCAL_UPDATE_FEED:-https://tryfocal.elabo.me/appcast/macos.xml}"
  key="${FOCAL_UPDATE_KEY:-$(tr -d '[:space:]' < packaging/sparkle-public-key.txt 2>/dev/null || true)}"
  # Daily checks are on without Sparkle's "Check automatically?" window
  # (it would open at login and take focus); the check_for_updates
  # setting turns them off. Updates never install without a click, so
  # Sparkle's "install automatically" choice is not offered.
  update_keys="<key>SUFeedURL</key><string>$feed</string>
<key>SUEnableAutomaticChecks</key><true/>
<key>SUAllowsAutomaticUpdates</key><false/>
<key>SUVerifyUpdateBeforeExtraction</key><true/>"
  if [ -n "$key" ]; then
    update_keys="$update_keys
<key>SUPublicEDKey</key><string>$key</string>"
  else
    printf 'No update signing key (packaging/sparkle-public-key.txt): this build will refuse every update.\n' >&2
  fi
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
<key>NSCameraUsageDescription</key><string>Focal uses the camera only if you turn on the experimental onlooker guard. It looks for a second face so it can hide your screen. Frames are looked at on this Mac, in memory, and are never stored, sent or logged.</string>
$update_keys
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
# The hardened runtime is required for notarization. Focal needs one of the
# exceptions it can grant: the camera, for the experimental onlooker guard
# (ADR-044; packaging/macos/Focal.entitlements). macOS still asks the owner,
# and only when the guard is turned on. Release builds also get a secure
# timestamp, which needs the network.
timestamp=""
[ "${FOCAL_RELEASE:-}" = 1 ] && timestamp="--timestamp"
sign() {
  # shellcheck disable=SC2086
  codesign --force --options runtime $timestamp --sign "$identity" "$@"
}
# Inside out: Sparkle's helpers, its framework, then the app (Sparkle's
# documentation for apps signed outside Xcode).
framework="$app/Contents/Frameworks/Sparkle.framework"
if [ -d "$framework" ]; then
  sign "$framework/Versions/B/Autoupdate"
  sign "$framework/Versions/B/Updater.app"
  sign "$framework"
fi
sign --entitlements packaging/macos/Focal.entitlements "$app"
printf 'Built %s (signed by %s)\n' "$app" "$identity"
