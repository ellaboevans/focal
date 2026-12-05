# 04: Automation surface, shortcuts and gestures

## 4.1 Monocle's URL scheme (complete list, verified from the open-source Raycast extension)

Every command is opened as a URL, `monocle://<path>`. Monocle 3.5.1+ must be running. Commands are **fire-and-forget**: no state is returned. `{pct}` is an integer 0–100 (the Raycast helper rounds the value and rejects anything outside that range).

| Group | Path | Effect |
|---|---|---|
| Overlay | `toggle` | Toggle the overlay on or off |
| | `on` | Overlay on |
| | `off` | Overlay off |
| Mode | `mode/toggle` | Switch Ambient ↔ Deep |
| | `mode/ambient` | Ambient (gradient) mode |
| | `mode/deep` | Deep focus (full overlay) mode |
| Exclusions | `ignore/toggle` | Exclude or include the frontmost app |
| | `ignore` | Exclude the frontmost app |
| | `unignore` | Include the frontmost app |
| Blur | `blur/{pct}` | Set blur intensity |
| Grain | `grain/{pct}` | Set grain amount |
| Monochrome | `grayscale/toggle` | Toggle monochrome |
| | `grayscale/on` | Monochrome on |
| | `grayscale/off` | Monochrome off (inferred from the command list) |
| | `grayscale/{pct}` | Monochrome intensity |
| Tint | `tint/color/{preset}` | Preset: `system`, `blue`, `purple`, `pink`, `red`, `orange`, `yellow`, `green`, `graphite`, `black` |
| | `tint/color/{RRGGBB}` | Custom hex tint (no `#`) |
| | `tint/opacity/{pct}` | Tint opacity |
| Displays | `display/perScreen` | Per-screen mode |
| | `display/global` | Global mode |
| App-wide focus | `reveal-all/toggle` | Toggle "show all windows of the focused app" |
| | `reveal-all/on` | On |
| | `reveal-all/off` | Off (inferred) |
| App | `settings` | Open the Settings window |
| | `check-updates` | Run the Sparkle update check |
| | `quit` | Quit Monocle |

Notes:
- The scheme uses no AppleScript dictionary, `defaults` keys or CLI. Everything goes through URL routing.
- Not exposed through the scheme (as far as public sources show): App Groups management, the ignored-apps list contents, shake settings, reveal effect, Stage Manager blur, Dock/menu-bar auto-hide, blur-free mode as a named command (it may be reachable through `blur/0`).

## 4.2 Default global shortcuts (from the official homepage)

| Action | Default |
|---|---|
| Toggle Monocle | ⌃⌥⌘F |
| Switch Mode | ⌃⌥⌘M |
| Ignore App | ⌃⌥⌘E |
| Toggle Controls | ⌃⌥⌘C |
| Toggle Settings window | user-defined (3.0) |

All are rebindable; F1–F12 are allowed; any shortcut can be cleared.

## 4.3 Gestures

| Gesture | Effect | Settings |
|---|---|---|
| Shake cursor (no modifier) | Toggle overlay | Sensitivity Low → High; action can be set to Off |
| Shift + shake | Peek (reveal) for at least 2 s, longer while Shift is held | Modifier configurable (3.0.1 "optional modifiers"); action can be set to Off |
| Flick to a screen corner | Corner Peek | In the "Gestures" tile |
| Click the wallpaper | Reveal the desktop | — |
| Start dragging a file | Overlay hides temporarily | — |
| Menu-bar left-click | Configurable: open Settings or toggle | — |
| Menu-bar Shift-click | Switch mode (third-party source) | — |
| Control-click on menu-bar icon | Acts as right-click (menu) | — |

## 4.4 Proposed automation surface for our build (design, not code)

Keep **behavioural parity** with Monocle's commands so the same mental model and Raycast-style launchers work. Use our own scheme name, and add read-back (see ADR-016):

1. **URL scheme** `focal://` (placeholder name) with the same path grammar as the table above, plus:
   - `blurfree/on|off|toggle`
   - `group/<name>/on|off`
   - `peek/<seconds>`
   - `profile/<name>`, to load a saved effect preset
   - `ignore/<app-id>` with an explicit target, not only the frontmost app
2. **CLI**, the same binary with subcommands, which talks to the running instance over a local socket or named pipe and can **return JSON state** (`status`, `get <key>`). This fills the main gap in Monocle's fire-and-forget design.
3. **macOS Shortcuts / App Intents** (P2): native Shortcuts actions with parameters.
4. **Windows**: the custom protocol registered in the user's registry hive, plus the CLI. PowerToys Run, Flow Launcher and AutoHotkey can call either.

Proposed default shortcuts (avoiding clashes with common apps on both OSes):

| Action | macOS | Windows |
|---|---|---|
| Toggle | ⌃⌥⌘F | Ctrl+Alt+Win+F |
| Switch mode | ⌃⌥⌘M | Ctrl+Alt+Win+M |
| Ignore frontmost app | ⌃⌥⌘E | Ctrl+Alt+Win+E |
| Peek (hold) | ⌃⌥⌘Space | Ctrl+Alt+Win+Space |
| Settings | ⌃⌥⌘, | Ctrl+Alt+Win+, |

(On Windows, Win-key combinations can collide with OS shortcuts. RegisterHotKey fails cleanly if a combination is taken, and the UI must report that. See ADR-011.)
