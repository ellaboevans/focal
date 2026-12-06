#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
source_app="$repo_root/build/Focal.app"
install_dir="${FOCAL_INSTALL_DIR:-/Applications}"
destination="$install_dir/Focal.app"

usage() {
  cat <<USAGE
Usage: $(basename "$0") [--yes] [--choose-identity]

Builds Focal.app, signs it and installs it to \$FOCAL_INSTALL_DIR (default /Applications).
If the Xcode Command Line Tools or Rust are missing, it offers to install them.

  -y, --yes          Agree to installing Rust (or updating it) without asking.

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
    -y|--yes) export FOCAL_YES=1 ;;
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

# Quit the installed copy before replacing it. Settings save as they
# change: nothing is lost.
focal_exe="$destination/Contents/MacOS/focal"
# Builds before 0.1 shipped a separate Settings app inside Focal.app.
old_settings="$destination/Contents/Helpers/Focal Settings.app"
was_running=false
if pgrep -fx "$focal_exe" >/dev/null 2>&1; then
  was_running=true
fi
pkill -fx "$old_settings/Contents/MacOS/focal-settings" 2>/dev/null || true
pkill -fx "$focal_exe" 2>/dev/null || true

lsregister=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
# ditto merges into the old copy, so remove the retired Settings app first.
if [ -d "$old_settings" ]; then
  [ -x "$lsregister" ] && "$lsregister" -u "$old_settings" 2>/dev/null || true
  rm -rf "$old_settings" 2>/dev/null || sudo rm -rf "$old_settings"
  rmdir "$destination/Contents/Helpers" 2>/dev/null || true
fi
if [ -w "$install_dir" ] && { [ ! -e "$destination" ] || [ -w "$destination" ]; }; then
  ditto "$source_app" "$destination"
else
  printf 'Installing to %s requires administrator access.\n' "$install_dir"
  sudo ditto "$source_app" "$destination"
fi

codesign --verify --deep --strict "$destination"
# Tell Launch Services about the new copy, so Finder, the Dock and the app
# launcher show its current icon instead of one cached from an older build.
[ -x "$lsregister" ] && "$lsregister" -f "$destination" 2>/dev/null || true
touch "$destination"
# Forget the build copy: two apps with one bundle ID can leave the app
# launcher showing a stale icon.
[ -x "$lsregister" ] && "$lsregister" -u "$source_app" 2>/dev/null || true
printf 'Installed %s\n' "$destination"

# The `focal` command line is the app's own executable (ADR-016). Link it
# into ~/.local/bin when that folder is already on PATH; never replace a
# different `focal` found there.
cli_dir="$HOME/.local/bin"
cli_link="$cli_dir/focal"
case ":$PATH:" in
  *":$cli_dir:"*) on_path=true ;;
  *) on_path=false ;;
esac
if $on_path && [ -d "$cli_dir" ] && { [ ! -e "$cli_link" ] || [ "$(readlink "$cli_link")" = "$focal_exe" ]; }; then
  ln -sf "$focal_exe" "$cli_link"
  printf 'Linked the focal command: %s\n' "$cli_link"
elif [ "$(readlink "$cli_link" 2>/dev/null)" != "$focal_exe" ]; then
  printf 'For the focal command, link it onto your PATH, e.g.:\n  ln -s "%s" /usr/local/bin/focal\n' "$focal_exe"
fi
if $was_running; then
  open "$destination"
  printf 'Restarted Focal.\n'
else
  printf 'Start it with: open "%s"\n' "$destination"
fi

