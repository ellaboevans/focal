# ADR-039: Choose which screens Focal blurs

- **Status**: Proposed (macOS built and tested by the owner; Windows built, tested on one screen).
- **Date**: 2026-12-14

## Context
Focal blurs every connected screen. With a second screen that is often not what people want: they present on one screen and keep notes on the other, share one screen in a call, or dock a laptop and only want the big screen blurred. The owner asked for a choice of screens, with today's behaviour kept as the default.

"What stays sharp" (ADR-013: per-screen or global) already decides what stays sharp on a blurred screen. It does not decide which screens are blurred.

## Options considered
1. **Per-screen switches only.** Simple, but a common case, "blur where I'm working", needs the switches flipped every time the work moves.
2. **A choice of three, plus switches for the third.** All screens (the default), the screen in use, or the screens you choose.
3. **Per-screen pins, app groups and ignored apps.** Every rule list once per screen. Much harder to understand, and pins already belong to one window, so to one screen.
4. **Rules per desktop (Spaces, virtual desktops).** macOS has no public way to tell which Space is showing, and Windows has no public way to tell which virtual desktop is current. It would need private interfaces that can break with any update.

## Decision
Option 2. `[displays] blur_on = "all" | "active" | "chosen"`, and `chosen`, a list of screen keys.
- **The planner** (`focal_core::plan`) leaves an unchosen screen's overlay hidden. On "active", the screen with the focused window is blurred; while that window is on no screen (being dragged between two), all are. If none of the connected screens is chosen, the blur pauses with the reason "no connected screen is chosen to blur", so it never looks broken.
- **Remembering a screen**: display IDs change when screens come and go, so settings store a key. On macOS it is `builtin` for the Mac's own screen, else the maker, model and serial number (`CGDisplayVendorNumber`, `CGDisplayModelNumber`, `CGDisplaySerialNumber`). Identical screens without serial numbers get `#2`, `#3`, left to right. A chosen screen that isn't connected stays on the list.
- **Turning one screen off from "All screens"** (a switch, the phone, `focal screen 2 off`) moves to "I choose" with every connected screen chosen, so only that screen changes.
- **Where it shows**: More settings › Displays (a "Blur on" choice; with "I choose", a list of the connected screens, each with a switch, opens right under it and starts with every screen on), the phone remote's Displays card, `focal screens …` and `focal screen <n|name> on|off|toggle`. `focal status` lists the screens with their number, name, key, and whether each is in use and blurred.
- **Guest Lock ignores it**: a lock blurs every screen, whatever the choice (ADR-038).

## Consequences
- Nothing changes for anyone who doesn't open the setting.
- A screen whose maker, model and serial all read 0 still gets a key, but two such screens can swap keys if they swap places.
- Focal can't tell which screen a call app is sharing: the system doesn't tell other apps. People choose it themselves.
- On Windows the key comes from the monitor's EDID, which Windows keeps in the registry under the device `QueryDisplayConfig` names: the same maker, model and serial the Mac reads, so the keys look alike. If the EDID can't be read, the maker and model from `DisplayConfigGetDeviceInfo` are used with serial 0. A screen Windows says is built in (internal or embedded DisplayPort) is `builtin`, named "Built-in display", since Windows' own name for it is a part number.

## Revisit when
- People ask for per-screen rules beyond on and off.
