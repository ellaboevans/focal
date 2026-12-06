# Sourced by build-app.sh before it builds. Checks for what a build needs:
# the Xcode Command Line Tools and Rust at the version in Cargo.toml.
# Anything missing is offered for install, after asking. FOCAL_YES=1 (set by
# `install-app.sh --yes`) answers yes, for setups with no one at the keyboard.

# Asks a yes/no question on the terminal; yes is the default.
focal_ask() {
  if [ "${FOCAL_YES:-}" = 1 ]; then
    printf '%s [Y/n] yes (--yes)\n' "$1"
    return 0
  fi
  if ! { : < /dev/tty; } 2>/dev/null; then
    printf '%s\nThere is no terminal to answer on. Run the script again with --yes to agree.\n' "$1" >&2
    return 1
  fi
  printf '%s [Y/n] ' "$1"
  read -r focal_reply < /dev/tty || return 1
  case "$focal_reply" in
    ''|[Yy]|[Yy][Ee][Ss]) return 0 ;;
    *) return 1 ;;
  esac
}

# True when version $1 (major.minor) is at least $2.
focal_version_at_least() {
  [ "${1%%.*}" -gt "${2%%.*}" ] || { [ "${1%%.*}" -eq "${2%%.*}" ] && [ "${1#*.}" -ge "${2#*.}" ]; }
}

focal_ensure_toolchain() {
  # The Xcode Command Line Tools provide the linker and macOS SDK Rust builds with.
  if ! xcode-select -p >/dev/null 2>&1; then
    printf 'Focal needs the Xcode Command Line Tools to build. Opening Apple'"'"'s installer...\n'
    xcode-select --install >/dev/null 2>&1 || true
    printf 'When the install finishes, run this script again.\n'
    exit 1
  fi

  cargo_env="${CARGO_HOME:-$HOME/.cargo}/env"
  # Just installed, but this shell hasn't picked up the PATH change yet.
  if ! command -v cargo >/dev/null 2>&1 && [ -f "$cargo_env" ]; then
    . "$cargo_env"
  fi

  if ! command -v cargo >/dev/null 2>&1; then
    printf 'Focal is written in Rust, and Rust is not installed.\n'
    printf 'rustup (https://rustup.rs) installs it into ~/.cargo and ~/.rustup and adds it to your PATH.\n'
    if focal_ask 'Install Rust now with rustup?'; then
      curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
      . "$cargo_env"
    else
      printf 'To install it yourself, see https://rustup.rs, then run this script again.\n' >&2
      exit 1
    fi
  fi

  min_rust=$(sed -n 's/^rust-version = "\([0-9]*\.[0-9]*\).*"/\1/p' Cargo.toml | head -n 1)
  # With rustup but no toolchain chosen, cargo and rustc exist but can't run.
  if ! rustc --version >/dev/null 2>&1; then
    if command -v rustup >/dev/null 2>&1 && focal_ask 'rustup has no Rust toolchain set up. Install the latest stable Rust?'; then
      rustup default stable
    else
      printf 'Rust is installed but not working: `rustc --version` fails.\n' >&2
      exit 1
    fi
  fi
  have_rust=$(rustc --version | sed -n 's/^rustc \([0-9]*\.[0-9]*\).*/\1/p')
  if [ -n "$min_rust" ] && [ -n "$have_rust" ] && ! focal_version_at_least "$have_rust" "$min_rust"; then
    printf 'Focal needs Rust %s or later; this Mac has %s.\n' "$min_rust" "$have_rust"
    if command -v rustup >/dev/null 2>&1 && focal_ask 'Update Rust with rustup?'; then
      rustup update stable
      # Build with stable without changing the default someone may have pinned.
      if ! focal_version_at_least "$(rustc +stable --version | sed -n 's/^rustc \([0-9]*\.[0-9]*\).*/\1/p')" "$min_rust"; then
        printf 'Rust stable is still older than %s.\n' "$min_rust" >&2
        exit 1
      fi
      export RUSTUP_TOOLCHAIN=stable
    else
      printf 'Update Rust to %s or later (with rustup: `rustup update stable`), then run this script again.\n' "$min_rust" >&2
      exit 1
    fi
  fi
}

focal_ensure_toolchain
