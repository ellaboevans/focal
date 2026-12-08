# Contributing to Focal

Thanks for your interest in Focal — the menu-bar app that blurs everything but
the window you're using. Contributions are welcome: bug reports, fixes,
documentation, tests, new features, and the Windows adapter that doesn't exist
yet. This guide explains how the project is built, how to work on it, and what a
good contribution looks like.

Focal is early and the name is still a working title, so some things will change
under you. If anything here is wrong or unclear, a PR fixing this file counts as
a contribution too.

By participating you agree to the [Code of Conduct](CODE_OF_CONDUCT.md).

## Table of contents

- [Project principles (please read first)](#project-principles-please-read-first)
- [Ways to contribute](#ways-to-contribute)
- [How the project is laid out](#how-the-project-is-laid-out)
- [Getting set up](#getting-set-up)
- [The development loop](#the-development-loop)
- [Coding conventions](#coding-conventions)
- [Testing](#testing)
- [Architecture Decision Records](#architecture-decision-records)
- [Spikes](#spikes)
- [Commit messages](#commit-messages)
- [Pull requests](#pull-requests)
- [Reporting bugs and requesting features](#reporting-bugs-and-requesting-features)
- [Security](#security)
- [Licensing of contributions](#licensing-of-contributions)
- [Questions](#questions)

## Project principles (please read first)

Focal is built around a few decisions that are not up for casual change. A PR
that breaks one of these will be sent back no matter how good the code is, so
it's worth knowing them before you start. Each is recorded in an Architecture
Decision Record (ADR) under [`docs/adr/`](docs/adr/README.md).

- **Zero permissions by default** (ADR-009). The core app asks for no
  Screen Recording, no Accessibility, no network access. Anything that needs a
  permission must be opt-in, off by default, and explained to the user at the
  point of asking.
- **No network, ever, in the app** (ADR-026). No telemetry, no analytics, no
  licensing checks, no auto-update calls. Focal does not phone home. Don't add a
  dependency that does.
- **Accessibility is not optional** (ADR-032). New UI must work with VoiceOver,
  honour Reduce Motion and Reduce Transparency, and respect Increase Contrast.
  See how the glass panel does this in `crates/macos/src/panel/ax.rs`.
- **The core stays platform-neutral** (ADR-001, ADR-002). `crates/core` must not
  touch an OS API. All behaviour lives there so both platforms share it; the
  platform crates only observe and render.
- **Everything is a command** (ADR-016). Hotkeys, gestures, menu items, the
  `focal://` URL scheme and the CLI all produce the same command objects into
  one queue. New entry points should route through it, not special-case state.
- **IP hygiene** (ADR-029). Focal is a *functional equivalent* of the commercial
  app Monocle, built from public information only. **Do not** copy Monocle's
  code, assets, branding, or decompiled internals, and do not reverse-engineer
  it. Contribute only your own original work, or clearly-licensed third-party
  work compatible with [our license](LICENSE).

If a change needs to bend one of these rules, that's an ADR discussion
(see [below](#architecture-decision-records)), not a surprise in a PR.

## Ways to contribute

- **Report a bug** or **request a feature** — see
  [Reporting bugs and requesting features](#reporting-bugs-and-requesting-features).
- **Fix a bug or add a small feature** — open a PR. For anything non-trivial,
  open an issue first so we can agree on the approach before you spend time.
- **Improve docs** — the research, architecture and ADRs in `docs/` are the
  heart of the project; corrections and clarifications are very welcome.
- **Write tests** — especially for `crates/core`, and gesture traces for the
  shake detector (see [Testing](#testing)).
- **Work on the Windows adapter** — it's designed but not built (Phase 2 of the
  [roadmap](docs/09-roadmap.md), ADR-006/007/008). This is the biggest open area
  and a great place to make a large contribution. Please open an issue to
  coordinate first.

## How the project is laid out

Focal is a Rust workspace (edition 2024, resolver 3). The pieces:

| Path | What it is |
|---|---|
| `crates/core` | The platform-neutral brain: state machine, rules engine, render planner, settings, commands, gestures, textures. No OS APIs. Fully unit-tested. |
| `crates/macos` | The macOS adapter (AppKit via `objc2`): overlays, focus tracking, the menu-bar item, hotkeys, and the glass settings panel. Compiles only on macOS. |
| `src/` | The `focal` binary, which is both the app and the command-line client (`src/main.rs`, `src/cli.rs`, `src/logger.rs`). |
| `docs/` | Research, the architecture doc, the testing strategy, the roadmap, and the [ADRs](docs/adr/README.md). Start at [`docs/README.md`](docs/README.md). |
| `spikes/` | Throwaway Phase-0 prototypes, each a standalone crate excluded from the workspace, each ending in a `RESULT.md`. Spike code is never promoted as-is. |
| `scripts/` | `build-app.sh` and `install-app.sh` — build, sign, and install `Focal.app`. |
| `assets/` | The app icon and menu-bar glyphs, generated procedurally by `assets/icon/make_icons.py` (no source images). |

Useful map: the architecture is in [`docs/08-architecture.md`](docs/08-architecture.md),
which also records "as built" notes next to the original design. The CLI/URL
grammar lives in `crates/core/src/remote.rs`; the macOS server side is in
`crates/macos/src/remote.rs`.

## Getting set up

You'll need:

- **macOS 14 or later** (the macOS adapter is all that builds today).
- **Rust 1.95 or later** via [`rustup`](https://rustup.rs). The toolchain and
  components (`rustfmt`, `clippy`) come with it.
- **Xcode Command Line Tools**: `xcode-select --install`.

If you plan to contribute code or docs, first click **Fork** on the
[Focal GitHub repository](https://github.com/ellaboevans/focal). Clone **your
fork** (replace `YOUR_USERNAME` with your GitHub username), then add the
original repository as `upstream` so you can keep your fork current:

```sh
git clone https://github.com/YOUR_USERNAME/focal.git
cd focal
git remote add upstream https://github.com/ellaboevans/focal.git
cargo run --release          # build and run the app from the terminal
FOCAL_LOG=debug cargo run    # a debug build with verbose logging
```

If you only want to try the app, you can clone the original repository directly
as shown in the [README](README.md); a fork is only needed to submit a change.

Focal has no Dock icon and never takes focus — look for the **iris in the menu
bar**. Click it for the quick panel; right-click (or Control-click) for the menu.

To build and install a real signed `Focal.app`:

```sh
./scripts/build-app.sh                 # writes build/Focal.app
./scripts/install-app.sh               # build, sign, install to /Applications
./scripts/install-app.sh --choose-identity   # pick a code-signing identity (saved for later builds)
```

`build-app.sh` honours `FOCAL_BUILD_MODE=debug` and `FOCAL_SIGN_IDENTITY`. An
ad-hoc signature is fine for local development; a real Developer ID / Apple
Development identity only matters for a stable Launch-at-Login state across
builds. See the comments in the scripts for details.

Where things live at runtime:

- Settings: `~/Library/Application Support/Focal/settings.toml` (hand-editable;
  comments are preserved).
- Log: `~/Library/Logs/Focal/focal.log`.

## The development loop

A typical change, from your cloned fork:

1. **Update and branch** from the original repository's `main`:
   ```sh
   git fetch upstream
   git switch -c my-change upstream/main
   ```
2. Make the change, keeping behaviour in `crates/core` and OS glue in the
   platform crate.
3. **Format, lint, test** (see below) until all three are clean.
4. For anything that touches the overlay, focus tracking, displays or gestures,
   run the relevant **manual scenarios** from the testing section — these bugs
   don't show up in unit tests.
5. **Commit and push your branch to your fork** (`origin`):
   ```sh
   git add path/to/changed-file
   git commit -m "Describe your change"
   git push -u origin my-change
   ```
6. On GitHub, open a pull request from `YOUR_USERNAME:my-change` into
   `ellaboevans/focal:main`. If GitHub offers **Compare & pull request** after
   your push, that button starts the same flow.

Fast feedback commands:

```sh
cargo fmt --all                          # format
cargo clippy --workspace --all-targets   # lint; keep it warning-free
cargo test --workspace                   # run the tests
cargo build --locked                     # the scripts build --locked; Cargo.lock is committed
```

## Coding conventions

- **Formatting**: stock `rustfmt`. Run `cargo fmt --all` before committing.
  There is no custom `rustfmt.toml`; the defaults are the style.
- **Lints**: stock `clippy`. Keep `cargo clippy --workspace --all-targets`
  warning-free. If a lint is genuinely wrong for a case, `#[allow(...)]` it
  locally with a comment saying why — don't silence it globally.
- **Comments explain *why*, not *what*.** The codebase leans on short comments
  that capture a non-obvious reason or a platform quirk, and they cite the ADR
  or spike that justifies the choice (e.g. "ordered directly below the focused
  window, ADR-003"). Match that: a comment should tell the next reader something
  the code can't.
- **Module doc comments** (`//!`) say what the module is for and point at the
  relevant `docs/` file or ADR. See `crates/core/src/lib.rs` and
  `crates/core/src/engine.rs` for the house style.
- **Keep the core pure.** The render planner is a pure function from state to a
  `Plan` precisely so it can be unit-tested (ADR / `docs/08-architecture.md`).
  Resist the urge to reach for an OS API inside `crates/core`.
- **Match the surrounding code.** Naming, comment density and idiom should look
  like the file you're editing.
- **Dependencies**: be conservative. `Cargo.lock` is committed and the build
  uses `--locked`. Adding a dependency — especially one that does I/O or
  networking — needs a clear justification and must not violate the
  no-network principle.

## Testing

Overlay apps fail in the seams — z-order, multi-display, sleep, Spaces, DPI — so
the project weights the environment matrix and scripted manual checks as heavily
as unit tests. The full strategy is in
[`docs/11-testing-strategy.md`](docs/11-testing-strategy.md); the short version:

- **Core unit tests** run on every change and must stay green:
  `cargo test -p focal-core`. The state machine, rules, planner, settings
  validation/migration, and URL/CLI parsing are all covered here, mostly as
  table-driven cases. New behaviour in the core should come with tests.
- **Gesture tests** replay recorded pointer traces against the shake detector
  (`crates/core/src/shake.rs`). If you touch shake detection, add traces rather
  than tweaking thresholds blind — this is how two rounds of post-release
  sensitivity bugs could have been avoided.
- **Manual scenarios** (a ~20-minute checklist per release in `docs/11`) cover
  the things unit tests can't: fast app-switching, dragging the focused window
  across displays, display hot-plug, sleep/wake/lock, Spaces and full-screen,
  context menus and sheets, file drags, desktop clicks, Stage Manager, and the
  Reduce Transparency / light-dark toggles. Run the ones your change could
  affect and say which in the PR.
- **Regression hot-list** (`docs/11` §11.3): every item there was a real bug at
  some point. If your change is near one, re-check it.

## Architecture Decision Records

Significant decisions are recorded as ADRs in
[`docs/adr/`](docs/adr/README.md). Open one when a change would:

- alter or add to the project principles above,
- pick between real design alternatives with lasting consequences,
- or touch platform behaviour in a way future contributors will need explained.

The process (see [`ADR-000`](docs/adr/ADR-000-template.md)):

- Copy the template, number it next in sequence, and fill in **Context,
  Options considered, Decision, Consequences, Revisit when**.
- New ADRs start as **Proposed** and move to **Accepted** once validated (for
  the early platform work, that meant a confirming spike).
- An accepted ADR is **never edited** except to change its status; a later ADR
  **supersedes** it. Add your ADR to the index table in `docs/adr/README.md`.

You don't need an ADR for a bug fix or a small feature that fits the existing
design — just for decisions someone will later ask "why?" about.

## Spikes

For a risky or unknown technique, prototype it as a **spike** before building it
into the app. Each spike is its own standalone crate under `spikes/` (with an
empty `[workspace]` table so it stays out of the app build), answers one
question, and ends with a `RESULT.md` recording what was learned and which ADRs
it confirms or changes. Spike code is throwaway — it's never promoted into the
app as-is. See [`spikes/README.md`](spikes/README.md) and the existing spikes
for the shape.

## Commit messages

Write in the imperative mood and describe the change from the user's point of
view. Both plain summaries ("Shake to toggle the blur, Shift-shake to peek") and
Conventional-Commits-style prefixes with a scope (`feat(panel):`, `fix(plan):`,
`docs:`, `chore:`) are used in the history — either is fine; clarity matters
more than the format. Keep the subject under ~72 characters and add a body when
the *why* isn't obvious from the subject. Reference the ADR or spike when a
commit implements one.

## Pull requests

- **Keep PRs focused.** One logical change per PR is easier to review and revert.
- **Open an issue first** for anything non-trivial, so the approach is agreed
  before you build it.
- In the description, cover: what changed and why; which ADRs it relates to (or
  a new one, if needed); which manual scenarios you ran; and the macOS version
  and hardware you tested on.
- Before you ask for review, confirm:
  - [ ] `cargo fmt --all` leaves no changes
  - [ ] `cargo clippy --workspace --all-targets` is warning-free
  - [ ] `cargo test --workspace` passes
  - [ ] behaviour lives in `crates/core` where it reasonably can
  - [ ] no new permission, network call, or dependency that needs one
  - [ ] new UI works with VoiceOver and honours Reduce Motion / Reduce Transparency
  - [ ] relevant manual scenarios run, and noted in the PR
- Expect review comments — they're about the code and the project's
  constraints, not about you.

## Reporting bugs and requesting features

Open a [GitHub issue](https://github.com/ellaboevans/focal/issues). A good bug
report includes:

- macOS version, Mac model, and display setup (built-in only, external, scaling).
- What you expected and what happened instead.
- Steps to reproduce, and whether it's reliable or intermittent.
- The relevant part of `~/Library/Logs/Focal/focal.log` (run with
  `FOCAL_LOG=debug` for more detail), and your `settings.toml` if it's relevant.
- A screen recording helps a lot for overlay, flicker, or z-order issues.

For features, say what you're trying to achieve, not just the mechanism — and
check it fits the project principles above (especially zero-permission and
no-network).

**Please don't file a public issue for a security problem** — see below.

## Security

Report security and privacy issues **privately**, not in a public issue. See
[SECURITY.md](SECURITY.md) for how. Because Focal's whole stance is
zero-permission and no-network, anything that would make it request a permission
silently, leak data, or reach the network counts as a security issue.

## Licensing of contributions

Focal is released under the [MIT License](LICENSE). By submitting a
contribution, you agree that your work is licensed under the same MIT License
and that you have the right to contribute it. Don't paste in code or assets you
don't have the right to relicense under MIT — and, per the IP-hygiene principle,
nothing derived from Monocle.

## Questions

Open a [discussion or issue](https://github.com/ellaboevans/focal/issues), or
reach the maintainer, Evans Elabo, via the **Follow on LinkedIn** link in
Focal's settings panel. Thanks for helping make Focal better.
