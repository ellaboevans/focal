# 12: Sources

Accessed 5 December 2026. Reliability: **A** = official or primary artefact; **B** = developer statements on third-party platforms; **C** = third-party listing or review; **D** = community or anecdotal.

## Monocle (primary)
| Source | Reliability | Used for |
|---|---|---|
| [trymonocle.app](https://trymonocle.app/) (official site; heyiam.dk/monocle and monocle.heyiam.dk 301-redirect here) | A | Features, shortcuts, permissions, privacy, pricing, FAQ |
| [trymonocle.app/changelog](https://trymonocle.app/changelog) | A | Version history 1.0–3.6 |
| [trymonocle.app/terms](https://trymonocle.app/terms) | A | Licence terms (no reverse engineering, seats, Czech law) |
| [Homebrew cask `monocle-app`](https://raw.githubusercontent.com/Homebrew/homebrew-cask/master/Casks/m/monocle-app.rb) | A | Version 3.5.1, bundle ID (via zap paths), Sparkle appcast, sandbox containers, min OS |
| [Raycast extension (store page)](https://www.raycast.com/emlez/monocle) and [source](https://github.com/raycast/extensions/tree/main/extensions/monocle) | A | Full `monocle://` command list, argument ranges, tint presets |
| [Gumroad listing](https://iamdk.gumroad.com/l/monocle-elegant-macos-window-blur-focus) | A (partially rendered) | Current version title 3.5.1; Reduce Transparency note (via search summary) |
| [Product Hunt: product page](https://www.producthunt.com/products/monocle-clear-workspace-clear-mind), [launches](https://www.producthunt.com/products/monocle-clear-workspace-clear-mind/launches), [3.0](https://www.producthunt.com/p/monocle-clear-workspace-clear-mind/monocle-3-0-for-macos), [3.5](https://www.producthunt.com/p/monocle-clear-workspace-clear-mind/monocle-3-5-for-macos), [reviews](https://www.producthunt.com/products/monocle-clear-workspace-clear-mind/reviews) | B | Maker statements: "hacked NSVisualEffectView", CPU figures, roadmap, launch pricing, multi-display, Focus-mode attempt |

## Monocle (secondary)
| Source | Reliability | Used for |
|---|---|---|
| [MacUpdate](https://monocle.macupdate.com/) | C | 3.0.3 release notes, price at the time |
| [AlternativeTo](https://alternativeto.net/software/monocle-for-macos/about) | C | Alternatives list; anecdotal close-app behaviour |
| [onmymenubar.app](https://onmymenubar.app/monocle/) | C | Gradient/fullscreen mode naming, Shift-click |
| [Tom's Guide article](https://www.tomsguide.com/computing/this-mac-app-made-me-realize-how-easily-distracted-i-am-and-helped-me-combat-it) | C | Body not retrievable; headline only |

## Competitors
| Source | Reliability |
|---|---|
| [HazeOver](https://hazeover.com/), [HazeOver help](https://hazeover.com/help.html) | A (for HazeOver) |
| [DeskBlur](https://deskblur.app/) | A (for DeskBlur) |
| [PowerDimmer (GitHub)](https://github.com/shayne/PowerDimmer) | A (source code) |
| [PowerToys issue #13035, Distraction Dimmer](https://github.com/microsoft/PowerToys/issues/13035) | B |
| [AlternativeTo: HazeOver alternatives](https://alternativeto.net/software/hazeover/) | C |

## Platform documentation and technical references
| Source | Used for |
|---|---|
| [Apple: NSVisualEffectView](https://developer.apple.com/documentation/appkit/nsvisualeffectview) | Behind-window material |
| [Apple: NSWindow order(_:relativeTo:)](https://developer.apple.com/documentation/appkit/nswindow/order(_:relativeto:)) | Ordering semantics |
| [Apple: CGWindowListCreate](https://developer.apple.com/documentation/coregraphics/cgwindowlistcreate) | Window list |
| [cocoa-dev 2013 thread on cross-app ordering](https://lists.apple.com/archives/cocoa-dev/2013/Oct/msg00677.html) | Unreliability of cross-process ordering |
| [par-term macos_blur.rs](https://docs.rs/crate/par-term/0.40.0/source/src/macos_blur.rs) | Private window background-blur call used by terminals; radius-0 bug note |
| [window-vibrancy crate](https://docs.rs/window-vibrancy/0.5.2/src/window_vibrancy/macos.rs.html) | Rust vibrancy references |
| [Gist: private-API NSVisualEffectView alternative](https://gist.github.com/torarnv/8b915957196d1a88e6e2fa81c67be8cb) | Behind-window blending restrictions |
| [Microsoft: DWM_SYSTEMBACKDROP_TYPE](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwm_systembackdrop_type) | Transient-window (Acrylic) backdrop, build 22621+ |
| [Microsoft: System backdrops](https://learn.microsoft.com/windows/apps/develop/ui/system-backdrops) / [Materials](https://learn.microsoft.com/en-gb/windows/apps/design/signature-experiences/materials) | Acrylic behaviour; Battery Saver disables it |
| [Gist: SetWindowCompositionAttribute accent policy](https://gist.github.com/ysc3839/b08d2bff1c7dacde529bed1d37e85ccf) | Win 10 acrylic fallback |
| [vscode-vibrancy drag-lag issue](https://www.github.com/EYHN/vscode-vibrancy/issues/5) | Acrylic drag-lag reports |

## Not obtained
- Tom's Guide article body (fetch returned navigation only).
- Product Hunt 3.0 comments page 2; the original 1.0 and 2.0 launch comment text.
- Gumroad page full text (JavaScript-rendered).
- Dwarves Foundation "Blurred" repo (404 at the guessed URL).
