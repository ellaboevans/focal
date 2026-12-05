#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
source_app="$repo_root/build/Focal.app"
install_dir="${FOCAL_INSTALL_DIR:-/Applications}"
destination="$install_dir/Focal.app"

usage() {
  cat <<USAGE
Usage: $(basename "$0") [--choose-identity]

Builds Focal.app, signs it and installs it to \$FOCAL_INSTALL_DIR (default /Applications).

  --choose-identity  List the code-signing identities in your keychain and pick
                     the one to sign with. The choice is saved to
                     .signing-identity and reused by later builds.
  -h, --help         Show this help.

\$FOCAL_SIGN_IDENTITY, if set, overrides the saved choice. With neither, the build
signs with the first Developer ID or Apple Development certificate it finds.
USAGE
}

choose_identity=false
for arg in "$@"; do
  case "$arg" in
    --choose-identity) choose_identity=true ;;
    -h|--help) usage; exit 0 ;;
    *) printf 'Unknown option: %s\n\n' "$arg" >&2; usage >&2; exit 1 ;;
  esac
done

if [ "$(uname -s)" != "Darwin" ]; then
  printf 'Focal can only be installed as an app on macOS.\n' >&2
  exit 1
fi

# Prints the team (OU) and organisation (O) of the certificate with SHA-1 $1,
# since two identities can share a name across teams.
certificate_team() {
  security find-certificate -a -Z -p 2>/dev/null \
    | awk -v h="$1" '/^SHA-1 hash:/ { p = ($3 == h); next } p { print } p && /-----END/ { exit }' \
    | openssl x509 -noout -subject -nameopt sep_multiline,utf8 2>/dev/null \
    | awk -F= '/^ *OU=/ { ou = $2 } /^ *O=/ { o = $2 } END { if (ou != "") printf "team %s%s", ou, (o != "" ? ", " o : "") }'
}

pick_identity() {
  list=$(security find-identity -v -p codesigning 2>/dev/null \
    | sed -n 's/^ *[0-9][0-9]*) \([0-9A-F]\{40\}\) "\(.*\)"$/\1 \2/p')
  if [ -z "$list" ]; then
    printf 'No code-signing identities found in your keychain; the app will be signed ad hoc.\n' >&2
    return
  fi
  current=""
  [ -f "$repo_root/.signing-identity" ] && current=$(tr -d '[:space:]' < "$repo_root/.signing-identity")
  printf 'Code-signing identities:\n'
  count=0
  while IFS= read -r line; do
    count=$((count + 1))
    hash=${line%% *}
    name=${line#* }
    team=$(certificate_team "$hash")
    marker=""
    [ "$hash" = "$current" ] && marker=" (current)"
    printf '  %d) %s%s\n     %s%s\n' "$count" "$name" "$marker" "$hash" "${team:+  [$team]}"
  done <<EOF_LIST
$list
EOF_LIST
  while :; do
    printf 'Sign with [1-%d]: ' "$count"
    read -r choice < /dev/tty || exit 1
    case "$choice" in
      ''|*[!0-9]*) ;;
      *) [ "$choice" -ge 1 ] && [ "$choice" -le "$count" ] && break ;;
    esac
    printf 'Enter a number between 1 and %d.\n' "$count"
  done
  chosen=$(printf '%s\n' "$list" | sed -n "${choice}p")
  printf '%s\n' "${chosen%% *}" > "$repo_root/.signing-identity"
  printf 'Saved %s; later builds will sign with it.\n' "${chosen#* }"
}

if $choose_identity; then
  pick_identity
fi

"$repo_root/scripts/build-app.sh"

if [ ! -d "$install_dir" ]; then
  if ! mkdir -p "$install_dir" 2>/dev/null; then
    printf 'Creating %s requires administrator access.\n' "$install_dir"
    sudo mkdir -p "$install_dir"
  fi
fi

# Quit the installed copy before replacing it. A Settings window left open
# keeps running the old build, and opening Settings brings that one forward,
# so new pages would not show up. Settings save as they change: nothing is lost.
focal_exe="$destination/Contents/MacOS/focal"
settings_exe="$destination/Contents/Helpers/Focal Settings.app/Contents/MacOS/focal-settings"
was_running=false
if pgrep -fx "$focal_exe" >/dev/null 2>&1; then
  was_running=true
fi
pkill -fx "$settings_exe" 2>/dev/null || true
pkill -fx "$focal_exe" 2>/dev/null || true

if [ -w "$install_dir" ] && { [ ! -e "$destination" ] || [ -w "$destination" ]; }; then
  ditto "$source_app" "$destination"
else
  printf 'Installing to %s requires administrator access.\n' "$install_dir"
  sudo ditto "$source_app" "$destination"
fi

codesign --verify --deep --strict "$destination"
# Tell Launch Services about the new copy, so Finder, the Dock and the app
# launcher show its current icon instead of one cached from an older build.
lsregister=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
for bundle in "$destination" "$destination/Contents/Helpers/Focal Settings.app"; do
  # One bundle per call: given two, it registers only the first.
  [ -x "$lsregister" ] && "$lsregister" -f "$bundle" 2>/dev/null || true
  touch "$bundle"
done
# Forget the build copy: two apps with one bundle ID can leave the app
# launcher showing a stale icon.
for bundle in "$source_app" "$source_app/Contents/Helpers/Focal Settings.app"; do
  [ -x "$lsregister" ] && "$lsregister" -u "$bundle" 2>/dev/null || true
done
printf 'Installed %s\n' "$destination"
if $was_running; then
  open "$destination"
  printf 'Restarted Focal.\n'
else
  printf 'Start it with: open "%s"\n' "$destination"
fi

