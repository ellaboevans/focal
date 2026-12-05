# 05: Competitive landscape

## 5.1 macOS

| Product | Effect | Price | Activation | Permissions | Multi-display | Notes |
|---|---|---|---|---|---|---|
| **Monocle** | Blur + tint/grain/monochrome; blur-free option | $15 / $25 (3 Macs), 7-day trial | Shake, shortcuts, menu bar, URL scheme, Corner Peek | None for core; Automation for Dock/menu-bar hide | Per-screen / Global | App Groups, App-wide focus, Stage Manager aware |
| **HazeOver** | Dim (adjustable colour and intensity) | One-time (App Store, Setapp, direct trial) | Double-click menu icon, ⌃⌥⌘H, scroll on icon to adjust, Fn while dragging disables, click desktop | Optional "control your Mac" (Accessibility) to "Improve Dimming Accuracy" (faster, more reliable active-window detection) | Highlight front window per screen, **or dim displays without keyboard focus**; per-display off | Separate Light/Dark settings; night brightness; Shortcuts, Focus Filters, AppleScript; help says it "adds a translucent dark layer behind the window"; since 2011, very mature |
| **DeskBlur** | Native blur and/or dim, set independently | €2.99 one-time (App Store), 7-day trial | Menu bar, shortcuts | None ("native effects") | Per display: dim, keep front window, or leave untouched (remembered) | **Unblur on hover** (move the pointer outside the active window to see the background); per-app intensity and exceptions; separate dark-mode intensity; detects **Reduce Transparency** and suggests dim-only; **turns blur off on first Stage Manager detection**; requires macOS 26 |
| **Hush: Screen Share Focus** | Blur everything except what matters | One-time | — | — | — | Positioned for screen sharing |
| **OwlFocus** | Dim + highlight active window | One-time | — | — | "Across multiple displays and spaces" | — |
| **Focus Window Highlighter** | Border highlight only | Free | — | — | — | — |
| **Focusdim** | Dim or coloured border | Freemium | — | — | — | Listing conflicts on whether it runs on Windows |

**Takeaways for the Mac side**
- Blur without permissions is now an established pattern (Monocle, DeskBlur), which confirms the system-material approach.
- HazeOver shows the value of **optional** Accessibility for better accuracy. Our build can offer that as an opt-in "precision mode" (ADR-005).
- Ideas worth taking: DeskBlur's **unblur on hover** and per-app intensity; HazeOver's **"dim displays without keyboard focus"** and separate Light/Dark profiles.

## 5.2 Windows

| Product | Effect | Price | Implementation (from source or docs) | Status |
|---|---|---|---|---|
| **PowerDimmer** | Dim only | Free, MIT | C# / WPF (.NET 6). Dim window = WPF window, `AllowsTransparency`, black background, extended styles **layered + transparent (click-through) + no-activate**, shown maximised; needed a 1×1 initial size so multi-monitor works. Window shade follows its target with **SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE)** out-of-context. Hotkeys: Win+Shift+D pins a window as undimmed; Win+Alt+S shades a window; Win+Alt+A shades an area. | Small, about 120 stars; reports of occasional crashes |
| **LeDimmer** | Dim | Free, closed | — | Abandoned |
| **CinemaDrape** | Dim | Free, closed | — | — |
| **WindowFX** | Window effects (Stardock) | Paid | — | Commercial |
| **domenic/display-blackout** | Blacks out whole monitors | OSS | — | Not focus-per-window |
| **PowerToys "Distraction Dimmer"** (issue #13035) | Requested since Sep 2021 | — | A maintainer suggested building a proof of concept outside PowerToys ("this can just be a C# app"). Suggested MVP: hotkey-activated underlay, colour and transparency settings, dismissed by click or Alt-Tab, never active in game mode. Related duplicates: Focus mode (2025), OLED protection (2026). In Feb 2026 a contributor proposed folding dimming into "Always On Top" and the team was open to it. | Still open, no shipped feature |

**Gap analysis:** **No verified Windows app blurs (rather than dims) inactive windows.** A Windows build with real blur, tint, monochrome, shake-to-toggle and app groups would be unique on that platform. That is useful even for personal use, because the design cannot rely on an existing app's behaviour as a reference. Windows quirks have to be discovered ourselves (doc 07).

## 5.3 Feature matrix (our target vs others)

| Capability | Monocle | HazeOver | DeskBlur | PowerDimmer | **Our build (target)** |
|---|---|---|---|---|---|
| Real blur | ✅ | — | ✅ | — | ✅ Mac / ✅ Win (Acrylic) |
| Custom blur radius | ✅ | — | ✅ | — | ✅ Mac / 🔶 Win Tier B |
| Dim / tint | ✅ | ✅ | ✅ | ✅ | ✅ |
| Monochrome | ✅ | — | — | — | ✅ Mac / 🔶 Win Tier B |
| Grain | ✅ | — | — | — | ✅ |
| Shake to toggle | ✅ | — | — | — | ✅ |
| Peek (modifier/corner/hover) | ✅ | Fn-drag | Hover | — | ✅ all three |
| Exclusions | ✅ | — | ✅ | — | ✅ |
| App groups | ✅ | — | — | — | ✅ |
| Pin individual windows | — | — | — | ✅ | ✅ (P2) |
| App-wide focus | ✅ | — | — | — | ✅ |
| Per-screen / global | ✅ | ✅ (+ dim unfocused displays) | ✅ per-display | — | ✅ + "dim unfocused displays" |
| Light/Dark profiles | — | ✅ | ✅ | — | ✅ (P2) |
| Scripting | URL | Shortcuts/AppleScript | — | — | URL + CLI with state read-back |
| Focus-mode integration | — (tried) | Focus Filters | — | — | P2 |
| Permissions for core | None | Optional | None | None | None (Tier A) |
