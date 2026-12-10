# ADR-026: No network access at all. No licensing, telemetry or auto-update

- **Status**: Accepted, except update checks: superseded by ADR-036 (Focal checks a feed once a day, can be turned off). No licensing or telemetry still holds.
- **Date**: 2026-12-05

## Context
Monocle has no analytics and contacts only Gumroad (licence) and its update host [01]. Our personal build needs neither.

## Decision
The application makes **zero network requests**. Licensing, trials, seats, the GIF sharing tool, update checks and the "Ideas/Issues" link are all dropped. Crash and diagnostic information is written to local log files only (ADR-031).

## Consequences
- Updates mean rebuilding from source.
- The macOS build declares no network client entitlement if sandboxed (not planned). On Windows the firewall never prompts.

## Revisit when
- Distribution to others (see ADR-025).
