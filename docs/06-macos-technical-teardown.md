# 06: How Monocle most likely works on macOS

> **Method:** inference only, from public statements, the changelog, the Homebrew cask and Apple documentation. I did not inspect, disassemble or run Monocle's binary, and Monocle's licence forbids reverse engineering. Each claim is labelled **Confirmed** or **Inferred**. Inferred items become spikes in the roadmap.

## 6.1 Constraints Monocle has publicly committed to

| Constraint | Source | Implication |
|---|---|---|
| No Screen Recording permission | Official homepage | It **cannot capture other apps' pixels**. Blur must come from the WindowServer compositor through a system material. It also cannot read other apps' **window titles** (titles need that permission since macOS 10.15), but it **can** read window bounds, owner PID, layer and on-screen order through the CoreGraphics window list. |
| No Accessibility permission | Official homepage | It cannot use the AX API to query or observe windows (focused window, move/resize notifications), and it cannot post synthetic events. Focus tracking must use **NSWorkspace app-activation notifications plus window-list polling**. |
| Automation permission, only for Dock/menu-bar auto-hide | Official homepage | It uses Apple Events to **System Events** to flip the system "automatically hide and show the Dock / menu bar" preferences, then restores them. |
| "Hacked NSVisualEffectView" for a custom radius; "Apple doesn't expose this" | Developer, Product Hunt 3.0 | It uses the system behind-window material and reaches into its **private backing layer** to change the blur filter radius. |
| A gray look with Reduce Transparency on | Gumroad, via search summary | Consistent with system materials, which render opaque gray when Reduce Transparency is on. Further evidence for the system-material approach. |
| App-Sandboxed (Containers + Application Scripts paths) | Homebrew cask zap list | Even sandboxed, NSWorkspace, CGWindowList, NSVisualEffectView, global hotkeys (Carbon) and pointer polling all keep working. Apple Events to System Events need an entitlement or temporary exception, which fits the Automation prompt. |

## 6.2 Probable architecture (Inferred)

**1. Overlay windows.** One borderless, transparent, non-activating, click-through window per display. Its content view is a behind-window visual-effect view (the system material that blurs whatever is composited beneath the window). Window properties that matter:
- **Ignores mouse events** (click-through), so the user can still click background windows to focus them. That is how "click wallpaper to reveal desktop" and normal window switching work.
- **Joins all Spaces** and is allowed alongside full-screen apps, so the overlay follows Space switches.
- **Excluded from the window cycle and Mission Control**, and it never becomes key or main.
- Placed at a **window level above normal app windows** but below the menu bar, Dock and pop-up menus. Context menus and tooltips from the focused app therefore still appear above the overlay.

**2. Keeping the active window sharp: "cut-out" masking.** Without Accessibility, an app cannot reliably insert its window *between* other apps' windows. Apple's `order(_:relativeTo:)` is documented for windows, but ordering against another process's window number is reported as unreliable or unsupported. The robust approach is to place the overlay **above** everything and **mask out** (punch a hole in) the rectangle of the focused window, read from the CoreGraphics window list. Evidence:
- "Excluded apps **respect screen bounds**" (3.0) points to rectangle/mask logic per screen.
- "Keep same-app windows unblurred" and App-wide focus mean **several holes** (a union of rectangles).
- App Groups also become a union of holes from windows of several apps.
- Stage Manager support "keeps the window strip visible", which is another cut-out region, unless "Blur Stage Manager" is on.
- The Dock and menu bar sit at higher window levels, so they stay above the overlay. That is why hiding them needs a separate mechanism (Automation).

Corner rounding: on macOS 26 Tahoe, windows have larger corner radii. A rectangular hole would show blurred corners or sharp slivers, so the mask likely uses rounded rectangles with radii guessed per OS version.

**3. Focus tracking.**
- Subscribe to the "app did activate" notification from NSWorkspace to learn the **frontmost application (PID, bundle ID)**.
- Query the **on-screen window list** (CoreGraphics), filtered to normal-layer windows of that PID. The first one in front-to-back order is the focused window. Its bounds give the hole.
- **Window moves and resizes**: without Accessibility there are no AX move/resize notifications, so the app must **poll** the window list (for example at display refresh rate while the pointer button is down, and at a low rate otherwise) or watch global mouse-drag events. This explains the CPU numbers: about 1.8% idle with blur on, and more during switching (re-masking and animating).
- **Space changes**: the "active space did change" notification, then rebuild.
- **Display changes**: the screen-parameters notification and CoreGraphics display reconfiguration callback, then rebuild all overlays (3.5 "hot-plug rebuild").
- **Sleep, wake and lock**: workspace and distributed notifications, then tear down and rebuild (3.5 fix).

**4. The effects stack**, from bottom to top within the overlay:
1. **Behind-window blur material**, with the radius changed by editing the blur filter on the material's internal backdrop layer (the "hack"). At radius 0 you get **blur-free mode**.
2. **Saturation filter** on the same backdrop layer; saturation 0 gives **monochrome**, and intermediate values give intensity. This is the most plausible way to get grayscale of other apps' content without capture: the system backdrop has a colour-saturation stage, and changing its amount is the same kind of hack as the radius.
3. **Tint layer**: a solid colour with adjustable opacity (presets, accent colour, hex).
4. **Grain layer**: a tiled noise image at low opacity. The 1.1.1 fix for "repeating patterns and stripes" suggests a tiled texture whose tile seams were visible.
5. **Ambient (gradient) mode**: a soft-edged **gradient mask**, so the effect fades in with distance from the focused window and nearby context stays partly legible. Deep mode uses a uniform full-strength mask.
6. **Animations**: Core Animation fades for the overlay opacity and mask transitions (window-to-window), plus a radial mask expanding from the cursor position for the "Cursor" reveal effect.

**5. Input and gestures** (no permissions needed):
- **Pointer polling** (reading the current mouse location on a timer) or a global mouse-moved event monitor. Neither needs Accessibility, unlike global keyboard monitoring. That is why shake works permission-free.
- **Modifier state** (Shift for peek) is readable without permission.
- **Global hotkeys** through Carbon hot-key registration, which needs no permission.
- **File-drag detection**: watch the drag pasteboard's change count while the mouse button is down, and hide the overlay temporarily (3.0.1).

**6. Settings and storage.**
- Standard user defaults (`dk.heyiam.monocle.plist`) plus a shared group container (`com.monocle.settings`), probably so a helper, widget or intents extension can read the same settings.
- Launch at login through the modern login-item service API (the 3.0.3 fix was about reflecting its state).

**7. Licensing and updates.**
- Gumroad licence verification API; seat reset.
- Sparkle appcast for updates.

## 6.3 Why this design is clever, and what it costs

| Benefit | Cost |
|---|---|
| Zero permission prompts make onboarding easier and build trust | Depends on undocumented internals for radius and saturation; can break on any macOS update (Tahoe needed a 2.0 update) |
| The compositor does the blur on the GPU; no pixel copies | Large live blurs cost GPU time, and every window switch re-composites; the developer admits higher CPU than dimmers |
| Click-through overlay keeps normal window management working | The hole must track window geometry by polling, so it can lag behind during fast drags. Floating panels and popovers outside the window bounds get blurred unless handled. |
| Works sandboxed | Dock/menu-bar hiding needs Automation and modifies a system preference, which must be restored on crash |

## 6.4 Alternatives Monocle evidently did not choose
- **Screen capture + Core Image blur**: needs Screen Recording permission (rejected publicly), and adds latency and power cost.
- **Accessibility-driven ordering below the focused window**: needs Accessibility. HazeOver offers this as optional "Improve Dimming Accuracy".
- **Private window-server calls to set a blur radius on a window**: the window-level background blur used by some terminals. This is another private-API option. It may be what "hacked" means, but the developer specifically named the visual-effect view.
