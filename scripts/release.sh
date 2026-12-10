#!/bin/sh
# Builds the Focal.dmg people download: one app for Apple silicon and Intel
# Macs, signed with a Developer ID, notarized by Apple and stapled, so it
# opens without a Gatekeeper warning. The result goes in dist/. See
# docs/releasing.md for the one-time setup and for publishing it.
set -eu
cd "$(dirname "$0")/.."

profile="${FOCAL_NOTARY_PROFILE:-focal-notary}"
dist="dist"
dmg="$dist/Focal.dmg"
app="build/Focal.app"

usage() {
  cat <<USAGE
Usage: $(basename "$0") [--dry-run]

Builds $dmg: a universal Focal.app, signed with your Developer ID Application
certificate, notarized by Apple and stapled, in a disk image that is itself
signed, notarized and stapled.

  --dry-run   Build and package without the Developer ID or notarization, to
              check the steps. The disk image it makes is not for sharing.
  -h, --help  Show this help.

\$FOCAL_SIGN_IDENTITY picks the certificate when there is more than one.
\$FOCAL_NOTARY_PROFILE names the notarytool keychain profile (default $profile).
USAGE
}

dry_run=false
for arg in "$@"; do
  case "$arg" in
    --dry-run) dry_run=true ;;
    -h|--help) usage; exit 0 ;;
    *) printf 'Unknown option: %s\n\n' "$arg" >&2; usage >&2; exit 1 ;;
  esac
done

if [ "$(uname -s)" != "Darwin" ]; then
  printf 'Focal releases are built on macOS.\n' >&2
  exit 1
fi

step() { printf '\n==> %s\n' "$1"; }
fail() { printf '\n%s\n' "$1" >&2; exit 1; }

# Submits $1 for notarization and waits for Apple's answer (usually a few
# minutes). On a rejection, prints Apple's log, which names each problem.
notarize() {
  result="$dist/notarize-result.json"
  xcrun notarytool submit "$1" --keychain-profile "$profile" --wait --output-format json > "$result" ||
    fail "Submitting $1 for notarization failed (see the message above)."
  status=$(plutil -extract status raw -o - "$result" 2>/dev/null || echo unknown)
  id=$(plutil -extract id raw -o - "$result" 2>/dev/null || echo "")
  rm -f "$result"
  if [ "$status" != Accepted ]; then
    printf 'Apple did not accept %s for notarization (status: %s). Its log:\n' "$1" "$status" >&2
    [ -n "$id" ] && xcrun notarytool log "$id" --keychain-profile "$profile" >&2 || true
    exit 1
  fi
  printf 'Notarized %s (submission %s).\n' "$1" "$id"
}

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)

if $dry_run; then
  identity="${FOCAL_SIGN_IDENTITY:-}"
else
  step "Checking the signing certificate"
  identities=$(security find-identity -v -p codesigning 2>/dev/null || true)
  identity="${FOCAL_SIGN_IDENTITY:-}"
  if [ -z "$identity" ]; then
    identity=$(printf '%s\n' "$identities" | sed -n 's/.*"\(Developer ID Application: .*\)"/\1/p' | head -n 1)
  fi
  case "$identity" in
    "Developer ID Application: "*) ;;
    "") fail "No Developer ID Application certificate is in your keychain.
Apps downloaded from the web must be signed with one. Import the .p12 file
(double-click it and enter its password, or run
  security import Focal.p12 -k ~/Library/Keychains/login.keychain-db -T /usr/bin/codesign
) and run this script again. docs/releasing.md has the details." ;;
    *) fail "$identity is not a Developer ID Application certificate, which a download needs.
Unset FOCAL_SIGN_IDENTITY or set it to the Developer ID Application one." ;;
  esac
  printf '%s\n' "$identities" | grep -qF "$identity" ||
    fail "The certificate \"$identity\" is not in your keychain, or its private key is missing."
  printf 'Signing as %s\n' "$identity"

  step "Checking the notarization credentials"
  xcrun notarytool history --keychain-profile "$profile" >/dev/null 2>&1 ||
    fail "No working notarytool profile named \"$profile\" (or Apple could not be reached).
Save the credentials once, with an App Store Connect API key:
  xcrun notarytool store-credentials $profile --key AuthKey_XXXXXXXXXX.p8 --key-id XXXXXXXXXX --issuer <issuer-uuid>
or with an Apple ID, an app-specific password and the team ID:
  xcrun notarytool store-credentials $profile --apple-id <apple-id> --team-id <team-id>
docs/releasing.md explains where each value comes from."
  printf 'Using keychain profile %s\n' "$profile"

  # Focal installs only updates signed with this key (ADR-036). A build
  # without it could never update again, so check before building.
  step "Checking the update signing key"
  sparkle=$(scripts/fetch-sparkle.sh)
  public=$(tr -d '[:space:]' < packaging/macos/sparkle-public-key.txt 2>/dev/null || true)
  [ -n "$public" ] || fail "No update signing key: packaging/macos/sparkle-public-key.txt is missing.
Make the key once with $sparkle/bin/generate_keys, which keeps the private
key in your keychain and prints the public key. Put the public key in that
file and commit it. docs/releasing.md has the details."
  in_keychain=$("$sparkle/bin/generate_keys" -p 2>/dev/null || true)
  [ "$in_keychain" = "$public" ] || fail "The update signing key in your keychain doesn't match packaging/macos/sparkle-public-key.txt.
Updates signed with it would be refused. If the key was moved, import the
backup: $sparkle/bin/generate_keys -f <backup file>"
  printf 'Update key OK.\n'
fi

step "Building Focal $version for Apple silicon and Intel"
if $dry_run; then
  FOCAL_UNIVERSAL=1 FOCAL_SIGN_IDENTITY="$identity" sh scripts/build-app.sh
else
  FOCAL_UNIVERSAL=1 FOCAL_RELEASE=1 FOCAL_SIGN_IDENTITY="$identity" sh scripts/build-app.sh
fi
[ -n "$identity" ] || identity=$(codesign -dvv "$app" 2>&1 | sed -n 's/^Authority=//p' | head -n 1)

step "Checking the app"
archs=$(lipo -archs "$app/Contents/MacOS/focal")
case "$archs" in
  *arm64*x86_64*|*x86_64*arm64*) printf 'Architectures: %s\n' "$archs" ;;
  *) fail "The app should hold arm64 and x86_64 code, but has: $archs" ;;
esac
codesign --verify --strict --verbose=2 "$app"
details=$(codesign -dvv "$app" 2>&1)
printf '%s\n' "$details" | grep -q 'flags=.*runtime' || fail "The app is not signed with the hardened runtime."
"$app/Contents/MacOS/focal" --version >/dev/null || fail "The signed app does not run (focal --version failed)."
if ! $dry_run; then
  printf '%s\n' "$details" | grep -q '^Timestamp=' || fail "The app's signature has no secure timestamp."
  printf '%s\n' "$details" | grep -q '^Authority=Developer ID Application' || fail "The app is not signed with a Developer ID."
fi
printf 'Signature OK.\n'

rm -rf "$dist"
mkdir -p "$dist"

if ! $dry_run; then
  step "Notarizing the app"
  ditto -c -k --keepParent "$app" "$dist/Focal.zip"
  notarize "$dist/Focal.zip"
  rm -f "$dist/Focal.zip"
  # The ticket in the app lets it open the first time even offline.
  xcrun stapler staple "$app"
fi

step "Making the disk image"
# dmgbuild (MIT, https://github.com/dmgbuild/dmgbuild) lays out the window:
# the background in assets/dmg, Focal and Applications side by side, no
# toolbar. It writes Finder's layout file itself, so no Finder window opens.
# It's installed once into build/dmgbuild-venv, at pinned versions.
venv="build/dmgbuild-venv"
if [ ! -x "$venv/bin/dmgbuild" ]; then
  python3 -m venv "$venv"
  "$venv/bin/pip" install --quiet --disable-pip-version-check dmgbuild==2.0.0 ds_store==1.3.4 mac_alias==2.2.4 ||
    fail "Installing dmgbuild failed (it needs the network the first time)."
fi
"$venv/bin/dmgbuild" -s assets/dmg/dmg-settings.py -D app="$app" -D assets=assets "Focal" "$dmg"
printf 'Made %s\n' "$dmg"

if ! $dry_run; then
  step "Signing and notarizing the disk image"
  codesign --force --timestamp --sign "$identity" "$dmg"
  notarize "$dmg"
  xcrun stapler staple "$dmg"

  step "Checking it the way Gatekeeper will"
  xcrun stapler validate "$dmg"
  spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
  spctl --assess --type execute --verbose=2 "$app"

  # The signature Focal checks before installing this as an update, for
  # scripts/add-to-appcast.py once the release is published.
  step "Signing the disk image for updates"
  signed=$("$sparkle/bin/sign_update" "$dmg") || fail "sign_update could not sign $dmg with the key in your keychain."
  signature=$(printf '%s' "$signed" | sed -n 's/.*edSignature="\([^"]*\)".*/\1/p')
  length=$(printf '%s' "$signed" | sed -n 's/.*length="\([0-9]*\)".*/\1/p')
  [ -n "$signature" ] && [ -n "$length" ] || fail "sign_update printed something unexpected: $signed"
  build=$(/usr/libexec/PlistBuddy -c "Print CFBundleVersion" "$app/Contents/Info.plist")
  printf 'version=%s\nbuild=%s\nsignature=%s\nlength=%s\n' "$version" "$build" "$signature" "$length" > "$dmg.sparkle"
  printf 'Signed for updates (build %s).\n' "$build"
fi

(cd "$dist" && shasum -a 256 Focal.dmg > Focal.dmg.sha256)

if $dry_run; then
  printf '\nDry run done: %s is not signed with a Developer ID or notarized, so do not share it.\n' "$dmg"
  exit 0
fi

cat <<DONE

Focal $version is ready: $dmg (SHA-256 in $dmg.sha256).

Before publishing, open the disk image on this Mac, drag Focal to Applications
and start it, to see what people will see. Then attach both files to a GitHub
release, keeping the name Focal.dmg so the download link always works:

  gh release create v$version $dmg $dmg.sha256 --title "Focal $version" --notes "..."
  (or, for a release that exists: gh release upload v$version $dmg $dmg.sha256 --clobber)

  https://github.com/ellaboevans/focal/releases/latest/download/Focal.dmg

Once it's published, offer it to everyone running Focal: add the release to
the changelog and to the update feed in the same change (docs/releasing.md):

  scripts/add-to-appcast.py $version
DONE
