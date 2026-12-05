# ADR-029: Our own name, icon and code. Functional equivalence, not a copy

- **Status**: Accepted (design decision; no spike needed, revisit as stated below)
- **Date**: 2026-12-05

## Context
The request is "something exactly like Monocle" for personal use. Monocle is a commercial product with its own name, icon (an "M" merged with the Finder smile), marketing copy and licence terms prohibiting reverse engineering [01]. Behaviour and ideas (blurring inactive windows, shake-to-toggle) are not protected the way names, artwork and code are, and the category has many similar apps (HazeOver, DeskBlur, PowerDimmer…) [05].

## Decision
- Use a different product name (placeholder "Focal"), a different icon, our own wording, and our own URL-scheme name.
- No Monocle binaries, assets, strings or code are inspected, decompiled or reused. The research relied only on public pages, the changelog, the Homebrew cask metadata and the open-source (MIT) Raycast extension.
- Keeping the URL path grammar compatible is a convenience for scripts. It is a functional interface, not copied code.
- If the tool is ever shared publicly, don't market it as a "Monocle clone"; describe it on its own merits.

## Consequences
- None for personal use beyond picking a name and drawing an icon.

## Revisit when
- Before any public release.
