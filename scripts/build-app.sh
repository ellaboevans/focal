#!/bin/sh
# Builds build/Focal.app and signs it. FOCAL_BUILD_MODE=debug for a debug build.
set -eu
cd "$(dirname "$0")/.."
mode="${FOCAL_BUILD_MODE:-release}"
case "$mode" in
  debug) cargo build --locked -p focal -p focal-settings ;;
  release) cargo build --release --locked -p focal -p focal-settings ;;
  *) printf "Unknown build mode: %s\n" "$mode" >&2; exit 1 ;;
esac
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
# A new build number every build: macOS caches app icons (the Dock, the
# app launcher) by bundle ID and build, so with a fixed one a new icon
# never shows. Commits, then seconds since 1970: always increasing.
build="$(git rev-list --count HEAD 2>/dev/null || echo 0).$(date +%s)"
app="build/Focal.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "target/$mode/focal" "$app/Contents/MacOS/focal"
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
<key>CFBundleIdentifier</key><string>uk.co.degreat.Focal</string>
<key>CFBundleName</key><string>Focal</string>
<key>CFBundleDisplayName</key><string>Focal</string>
$icon_key
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$build</string>
<key>LSMinimumSystemVersion</key><string>14.0</string>
<key>LSBackgroundOnly</key><true/>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
# The Settings window is its own regular app (ADR-033): the overlay process
# may never take focus, so it cannot own a window you type into. Focal opens
# it from the menu or the Settings shortcut.
helper="$app/Contents/Helpers/Focal Settings.app"
mkdir -p "$helper/Contents/MacOS" "$helper/Contents/Resources"
cp "target/$mode/focal-settings" "$helper/Contents/MacOS/focal-settings"
[ -f assets/AppIcon.icns ] && cp assets/AppIcon.icns "$helper/Contents/Resources/AppIcon.icns"
cat > "$helper/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>focal-settings</string>
<key>CFBundleIdentifier</key><string>uk.co.degreat.Focal.Settings</string>
<key>CFBundleName</key><string>Focal Settings</string>
<key>CFBundleDisplayName</key><string>Focal Settings</string>
$icon_key
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$build</string>
<key>LSMinimumSystemVersion</key><string>14.0</string>
<key>NSHighResolutionCapable</key><true/>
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
# Inside out: the helper first, then the app that contains it.
codesign --force --sign "$identity" "$helper"
codesign --force --sign "$identity" "$app"
printf 'Built %s (signed by %s)\n' "$app" "$identity"
