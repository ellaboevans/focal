# Monocle for macOS: research and a plan to build a personal Mac + Windows equivalent

Prepared 5 December 2026. Research only: this folder contains no code, by request.

---

## Executive summary

**What Monocle is.** Monocle is a paid macOS menu-bar utility by independent developer Dominik Kandravý (heyiam.dk, now trymonocle.app). It **blurs every window except the one you are using**. Its tagline is "noise-cancelling for your screen". Optional **tint, grain and monochrome** effects can be layered on top of the blur, or used without it. You turn it on with a **cursor shake**, a global shortcut, the menu bar, or automation through a `monocle://` URL scheme. It has run from 1.0 (23 Feb 2025) to 3.5.1 (19 May 2026), and 3.6 is announced as "coming soon". It costs $15 once for one Mac or $25 for three, with a 7-day trial.

**What makes it different from HazeOver and other dimmers:**
1. It uses **real blur** instead of a dark layer, and the blur radius is adjustable. The developer says this comes from "hacking" `NSVisualEffectView`, because Apple doesn't expose a blur radius.
2. It needs **no Screen Recording and no Accessibility permission**, because macOS draws the blur itself. It asks for Automation permission only to auto-hide the Dock and menu bar.
3. **Cursor-shake activation** with sensitivity settings, **Shift+shake to peek**, and **Corner Peek**.
4. **Two focus modes**: Ambient (a gradient overlay) and Deep (a full overlay).
5. **Rules**: ignored apps, **App Groups** (several apps share focus), and **App-wide focus** (all windows of the active app stay sharp).
6. **Environment awareness**: per-screen or global multi-display mode, Stage Manager detection, "Displays have separate Spaces" detection, display hot-plug, and sleep/wake.
7. **Scriptable**: about 26 URL commands, used by a Raycast extension, Shortcuts, AppleScript and the shell.
8. Privacy: **no analytics**. The app contacts the network only for the Gumroad licence check and the Sparkle update feed.

**Can we build it for Mac and Windows?** Yes. Every feature maps onto public or well-known OS mechanisms on both platforms. The main differences:

| Concern | macOS | Windows |
|---|---|---|
| Live blur of other apps' windows, no capture permission | Yes: system "behind-window" material (the Monocle approach) | Yes: DWM Acrylic system backdrop (Win 11 22H2+), with a fixed blur amount |
| Custom blur radius | Only through undocumented internals of the system material | Needs a screen-capture pipeline (Windows.Graphics.Capture + GPU blur) |
| Monochrome / desaturate background | Undocumented saturation filter on the system material | Needs the capture pipeline |
| Keep the active window sharp | Overlay with a "hole" cut at the active window's bounds | Insert the overlay in z-order directly below the foreground window (documented and cross-process) |
| Foreground tracking without special permission | NSWorkspace notifications + CGWindowList bounds | SetWinEventHook (foreground and location-change events) |
| Cursor shake / hotkeys | Pointer polling + Carbon hotkeys, no permission | Pointer polling + RegisterHotKey, no permission |

**Recommended approach (details in the ADRs):**
- **One Rust codebase**: a shared, platform-neutral core (state machine, rules, settings, shake detector, command router) plus two thin native platform layers (AppKit through objc2 on macOS, Win32/DWM through windows-rs on Windows). Your current repository is already a Rust workspace, so this uses skills you have.
- **macOS**: a full-screen overlay per display with a cut-out for the focused window, rendered with the system behind-window material. Custom radius, saturation and grain are added in a separate, feature-flagged "advanced effects" module, because it depends on private internals.
- **Windows**, in two tiers: **Tier A**, a DWM Acrylic overlay ordered just below the foreground window (no capture; fixed blur; tint and dim work). **Tier B**, an optional capture-based renderer for custom radius, monochrome and grain.
- **Personal-use build**: drop licensing, trials, update servers and the GIF feature. Use a local settings file, a URL scheme and CLI, and a tray/menu-bar UI.
- **Use a different name and icon.** This is a functional equivalent for your own use, not a copy of Monocle's branding, assets or code. Monocle's licence terms prohibit reverse engineering, and this research used only public information (website, changelog, Product Hunt, Homebrew cask, the open-source Raycast extension).

**Estimated effort** (one experienced developer, part-time): about 3–4 weeks for a macOS MVP, about 3–4 weeks for a Windows Tier A MVP, and about 4–6 more weeks to reach feature parity on both. The milestones are in `09-roadmap.md`.

---

## Folder contents

| File | Contents |
|---|---|
| `01-product-overview.md` | Who makes it, positioning, pricing, distribution, timeline, press |
| `02-feature-inventory.md` | **All features found** (50), with source, version introduced, confidence, and priority for our build |
| `03-version-history.md` | Changelog reconstructed from 1.0 to 3.6 |
| `04-automation-and-shortcuts.md` | The full `monocle://` URL-scheme reference, default shortcuts, gestures |
| `05-competitive-landscape.md` | HazeOver, DeskBlur, Hush, OwlFocus, PowerDimmer, LeDimmer, the PowerToys request, and gaps |
| `06-macos-technical-teardown.md` | How Monocle most likely works, inferred from public facts (no reverse engineering) |
| `07-windows-feasibility.md` | Mapping every feature to Windows mechanisms, limitations, and the two-tier design |
| `08-architecture.md` | Proposed system design: components, state machine, data model, event flows |
| `09-roadmap.md` | Phased plan, spikes, milestones, acceptance criteria |
| `10-risks-and-open-questions.md` | Risk register, unknowns, items to verify |
| `11-testing-strategy.md` | How to test overlay/z-order/multi-monitor behaviour |
| `12-sources.md` | Every source consulted, with notes on reliability |
| `guest-lock-research.md` | Locking the computer to chosen windows: platform facts, threat model, design (Guest Lock, ADR-038) |
| `screen-sharing-detection-research.md` | How an app could tell that the screen is being shared, on macOS 14+ and Windows 11: public and private signals, what other apps do (input for a later spike; Presenter Mode is a manual switch) |
| `adr/` | **32 Architecture Decision Records** plus a template (index in `adr/README.md`) |

## Confidence labels used throughout

- **Confirmed**: stated on the official site (trymonocle.app), its changelog, or by the developer on Product Hunt, or visible in public artefacts (Homebrew cask, Raycast extension source).
- **Corroborated**: from third-party listings (MacUpdate, AlternativeTo, onmymenubar.app) and consistent with official sources.
- **Inferred**: my engineering inference from confirmed facts. Treat it as a hypothesis to test in a spike.
