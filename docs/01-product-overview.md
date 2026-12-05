# 01: Product overview

## Identity

| Item | Value | Confidence |
|---|---|---|
| Product | Monocle for Mac ("Monocle for macOS") | Confirmed |
| Tagline(s) | "Blur everything but the window in use"; "Elegant noise-cancelling for your screen"; launch tagline: "A sleek, modern take on window dimming for macOS" | Confirmed |
| Developer | Dominik Kandravý, independent (heyiam.dk). Also makes "Hoy" (gethoy.app). | Confirmed |
| Websites | trymonocle.app (current). heyiam.dk/monocle and monocle.heyiam.dk both 301-redirect there. | Confirmed |
| Bundle identifier | `dk.heyiam.monocle` (from the Homebrew cask's zap paths) | Confirmed (indirect) |
| Shared settings group | `com.monocle.settings` (Group Container), which suggests an app extension or a shared-defaults container | Confirmed path; purpose inferred |
| Sandboxing | Has `~/Library/Containers/dk.heyiam.monocle` and `~/Library/Application Scripts/...`, so it runs **App-Sandboxed** even though it is sold outside the Mac App Store | Inferred from cask |
| Update mechanism | Sparkle appcast at files.heyiam.dk/updates/monocle/appcast.xml; cask marks `auto_updates: true` | Confirmed |
| Download artefact | Zip, `Monocle-3-5-1.zip`, about 8.2 MB | Confirmed |
| Min OS | macOS 14.6+ according to listings; Homebrew says Sonoma (14) or later. macOS 26 Tahoe supported since 2.0. | Corroborated |
| Architectures | Apple Silicon + Intel (universal) | Corroborated |
| Origin story | The developer says they built it with no prior coding experience, using AI, and restarted three times before 1.0 | Confirmed (Product Hunt maker comment) |

## Pricing and licensing

| Period | Pricing | Source |
|---|---|---|
| 3.0 launch (Dec 2025) | 7-day trial, then $9 single seat / $20 three seats | Product Hunt maker comment |
| MacUpdate listing (Jan 2026) | $9 one-time | MacUpdate |
| Now (terms updated Oct 2026) | **$15 Single (1 Mac), $25 Multi (up to 3 Macs)**, one-time, all updates included, 7-day trial, no card needed | Official site |
| Promotions | 50% "easter egg" discount code until 31 May 2026 | Product Hunt |

- Sold through **Gumroad**. The app checks the licence against Gumroad.
- Licence features: **licence reset** (free seats from old machines, added in 2.0); remembers the key if activation fails (3.0); activation across **multiple user profiles on the same Mac** (3.5).
- Terms: no resale, redistribution or sharing; **no reverse engineering**; provided as-is; Czech law applies.

## Distribution channels
- Direct (Gumroad zip), **Homebrew** (`monocle-app` cask), Product Hunt launches.
- Not on the Mac App Store (no listing found).
- Third-party ecosystem: an official-looking **Raycast extension** (author "emlez", contributor heyiamdk), about 700 installs, MIT licensed, 26 commands.

## Launch timeline and traction
| Date | Event |
|---|---|
| 23 Feb 2025 | 1.0 released |
| 26 Feb 2025 | Product Hunt launch #1 |
| 8 Oct 2025 | 2.0 released (Product Hunt 17 Oct, #4 of the day) |
| 8 Dec 2025 | 3.0 released (Product Hunt 18 Dec, #2 of the day) |
| 24 Dec 2025 | MacRumors coverage |
| 14 Jan 2026 | Raycast extension first published |
| 11 Apr 2026 | Snazzy Labs coverage |
| 4 May 2026 | Tom's Guide article |
| 18–19 May 2026 | 3.5 / 3.5.1 released (Product Hunt 19 May) |
| 15 Jun 2026 | Raycast extension expanded for 3.5.1 commands |
| Oct 2026 | Terms updated; 3.6 "coming soon" on changelog |

Marketing claims on the homepage (unverified): 4.9/5 from 120 Gumroad ratings, about 5,400 buyers, coverage from Lifehacker and MacVince.

## Positioning
- **Against HazeOver** (the category incumbent): blur instead of a dark dim, plus cursor-shake activation. The developer frames focus as "a quick reset when cluttered" rather than "being constantly dimmed".
- **Against fullscreen apps**: Monocle keeps windows where they are, and fullscreen "doesn't work on large displays".
- **Secondary use cases mentioned by the developer**: video calls and screen sharing (hiding a cluttered desktop), and tutorial recording (keeping viewers on one window).

## User-reported issues and requests
- Pre-3.0 GPU usage was too high (a reviewer says 3.0 fixed it).
- About 1.8% CPU idle with blur on (M3), and 0% when inactive. CPU is higher than black-overlay dimmers, especially when switching windows.
- Users asked for: adjustable shake sensitivity (delivered in 3.0.1/3.0.2), **macOS Focus-mode auto-toggle** (tried, "wasn't reliable enough to ship", in backlog), multi-monitor fixes (3.5), Stage Manager (3.5).
- A third-party AlternativeTo comment says that when you close the active app, Monocle drops the effect on the next focused app, unlike HazeOver. This is unverified.
- A gray overlay instead of blur happens when **Reduce Transparency** is on (from search results summarising the Gumroad page). This is consistent with how macOS system materials behave.
