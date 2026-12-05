# 03: Version history (reconstructed)

Primary source: the official changelog at trymonocle.app/changelog, cross-checked against Product Hunt maker posts, MacUpdate, the Homebrew cask, and the Raycast extension changelog. The wording is paraphrased.

| Version | Date | Highlights |
|---|---|---|
| **3.6** | "coming soon" (as of Dec 2026) | Heading only, no content published. |
| **3.5.1** | 19 May 2026 | "Blur Stage Manager" toggle (cover the thumbnails with the overlay); Stage Manager fade fix when the strip is on the right (left-aligned Dock); **many more scripting commands**: blur level, monochrome intensity, tint presets and custom hex, tint opacity, grain, display mode, app-wide focus. Raycast extension requires ≥3.5.1. Current Homebrew version. |
| **3.5** | 18 May 2026 | **App Groups**; **Stage Manager support** (auto-detected); **Per-Screen / Global** multi-screen modes (Global restored); detects "Displays have separate Spaces"; **Corner Peek**; **Reveal effects** (Fade / Cursor); **Blur-free mode**; more scripting commands; each shake action can be set to Off; licence works across user profiles; **rebuilt blur rendering** (leaner pipeline); better idle CPU; shake-to-peek continues past 2 s while the modifier is held; Dock and menu-bar auto-hide fixes; multi-select Ignored Apps picker; sleep/wake/lock fixes; **fixed multi-monitor "only one display blurs"**; overlays rebuild on hot-plug. |
| 3.0.3 | 6–7 Jan 2026 | Moved update files to a new server; launch-at-login toggle state fix; Contact tile links updated; **removed the experimental before/after GIF feature**; code cleanup. |
| 3.0.2 | 22 Dec 2025 | Shake intensity (sensitivity) slider. |
| 3.0.1 | 21 Dec 2025 | Shake sensitivity improvements and optional modifiers; **overlay hides temporarily while dragging files**; two-finger swipe to dismiss Settings. |
| **3.0** | 8 Dec 2025 | Rebuilt UI with a "native macOS feel"; **custom blur radius** ("hacked NSVisualEffectView"); **shake to toggle**, **Shift+shake to peek**; **grayscale mode**; **custom tint colours** (presets and system accent); **URL-scheme automation** (Shell, AppleScript, Shortcuts); Homebrew cask; new icon; configurable menu-bar left-click; global Settings shortcut; major performance optimisation (the developer says it runs cooler with better battery life); licence-reset flow and key remembered on failure; excluded apps respect screen bounds; **removed the Global multi-screen mode** (restored in 3.5). Pricing at launch: $9 / $20 for three seats. |
| **2.0** | 8 Oct 2025 | Smoother window-to-window transitions (experimental); keep same-app windows unblurred (experimental, the precursor to App-wide focus); before/after GIF generator (experimental); licence reset; **macOS 26 Tahoe support**; Ideas/Issues button; menu-bar icons for Excluded and Gradient states; refreshed settings; theme picker. |
| 1.1.2 | 4 May 2025 | Rules view cleanup; Cmd+W closes the Settings and License windows; trash icon to clear shortcuts. |
| 1.1.1 | 25 Mar 2025 | Grain fix (repeating patterns and stripes). |
| **1.1** | 17 Mar 2025 | External-monitor blur fixes; "click wallpaper to reveal desktop" fix; blur works with hidden desktop icons; **overlay opacity** and **fade timing** sliders (experimental); **auto-hide Dock and/or menu bar in focus mode** (experimental); F1–F12 allowed in shortcuts; fixed flicker switching **Deep ↔ Ambient**. |
| 1.0.2 | 4 Mar 2025 | macOS 14 blur fix; new global shortcuts for focus mode and exclude/include app; **Finder excluded by default**. |
| 1.0.1 | 25 Feb 2025 | First-run tooltip. |
| **1.0** | 23 Feb 2025 | Initial release (Product Hunt 26 Feb 2025: "A sleek, modern take on window dimming for macOS"). |

## What the history tells us (lessons for our build)

1. **Multi-monitor is the hardest area.** It had fixes in 1.1, the Global mode was removed in 3.0 and restored in 3.5, and the "only one display blurs" bug lasted until 3.5. Design for N displays from day one (ADR-013), with hot-plug and Spaces handling.
2. **Performance needed a rewrite twice** (3.0 and 3.5). Live blur over large areas is GPU-expensive. Set a budget and measure early (ADR-024).
3. **Several features shipped as experiments and were later removed or promoted** (GIF tool removed; same-app windows promoted to App-wide focus). Use feature flags (ADR-030).
4. **Sleep, wake, lock and hot-plug are a separate class of bugs.** Treat "environment change" as a first-class event that rebuilds all overlays (ADR-021).
5. **Gesture tuning took two point releases.** Make shake thresholds configurable and testable offline with recorded pointer traces (ADR-010, doc 11).
6. **Users wanted scripting.** It grew from a handful of commands (3.0) to 26 (3.5.1). Design the command surface up front (ADR-016).
