# ADR-025: Personal distribution. Local builds, self-signing, no stores

- **Status**: Proposed (waiting on S7 and Phase 1 packaging)
- **Date**: 2026-12-05

## Context
The build is for personal use on your own Mac and Windows machines. Monocle uses Gumroad, Sparkle, Homebrew and notarisation [01]; none of these are needed here.

## Decision
- **macOS**: build locally; sign with a personal Apple Development or Developer ID certificate if available, otherwise ad-hoc. A stable signature matters because TCC grants (Automation, optional Accessibility) are tied to the code signature. Ad-hoc signatures change every build, and the grants would be reset each time. Install to /Applications. No sandbox needed (a sandbox only adds friction for System Events and the window list).
- **Windows**: build locally; optionally self-sign. Run unpackaged from a per-user folder (for example, under LocalAppData\Programs). Register the URL protocol and the login item in the current-user registry hive. MSIX packaging is only considered if spike S7 shows Tier B needs package identity (for example, for the borderless-capture capability).
- **Uninstall**: a CLI `uninstall` subcommand removes the login item, protocol registration and (optionally) the settings, and restores any changed system preferences (ADR-020).

## Consequences
- Gatekeeper and SmartScreen warnings on first run are expected and accepted.

## Revisit when
- You decide to share the tool with others. Then signing, notarisation and an updater become requirements, and ADR-029 matters more.
