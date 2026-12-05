# 10: Risks and open questions

## 10.1 Risk register

| # | Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|---|
| R1 | macOS update breaks private material tweaks (radius, saturation) | High (over the years) | Medium | Isolate in the advanced-effects module behind a flag; fall back to the default material radius plus tint; check on every macOS beta (ADR-004) |
| R2 | Cut-out hole lags fast window drags on macOS (no Accessibility events) | Medium | Medium | Adaptive polling during mouse-down; optional Accessibility "precision mode" (ADR-005) |
| R3 | Floating panels, popovers or sheets of the focused app lie outside its main window bounds and get blurred | Medium | Medium | Include all on-screen windows of the frontmost PID above the overlay level, or with layer > 0, in the clear set; App-wide focus covers most cases |
| R4 | Overlay stuck on screen after a crash (and Dock/taskbar left hidden) | Low | High | Watchdog: overlays are child state of one process, so they vanish with it. Persist "original Dock/taskbar settings" and restore on next launch. Also provide a "panic" hotkey. |
| R5 | Windows Acrylic disabled (Battery Saver, Transparency off, Remote Desktop) | High (laptops) | Low | Automatic blur-free fallback with tint; notification in the tray tooltip |
| R6 | Windows z-order fights (apps re-raising themselves, topmost misuse) | Medium | Low | Re-assert on each foreground event; ignore topmost windows (they are above us by design) |
| R7 | GPU and battery cost of large live blurs (4K/5K, several displays) | Medium | Medium | Budget and telemetry-free local performance HUD; downsampled Tier B; reduce effects on battery (ADR-024) |
| R8 | Shake false positives (gaming, drawing apps) | Medium | Low | Sensitivity, per-action off, ignore gestures while some apps are frontmost, cooldown |
| R9 | Game anti-cheat or exclusive fullscreen interaction on Windows | Low | Medium | Never inject; auto-suspend on fullscreen D3D/presentation state; app-level ignore list |
| R10 | Rust GUI ecosystem gaps for the settings window | Medium | Low | ADR-019: use a small cross-platform immediate-mode or declarative UI kit only for settings; native for tray/menu |
| R11 | Legal/IP: building "exactly like" a commercial app | Low (personal use) | High if distributed | Own name, icon and code; no assets copied; don't distribute as a Monocle clone (ADR-029) |
| R12 | Screen-capture border or permission behaviour changes for Tier B on Windows | Medium | Low | Tier B is optional; Tier A remains |
| R13 | Elevated foreground windows (admin consoles) behave differently | Low | Low | Spike S5; if z-order fails, suspend while an elevated window is foreground |

## 10.2 Open questions (to resolve in spikes or by experiment)
1. Exactly how Monocle renders **Ambient (gradient) mode**: a gradient around the active window, or a screen-wide gradient? Our design: a configurable falloff from the clear region (it covers both).
2. What does **"Toggle Controls" (⌃⌥⌘C)** do? Probably an on-screen quick-controls HUD. Our design: a small floating HUD with blur/tint/mode sliders (P2).
3. How does Monocle choose the **next focus after the active app closes**? (A third-party comment says the effect drops.) Our design: on Mac, follow the next activated app; on Windows, the next foreground window. If none, suspend.
4. **macOS 26 window corner radius** values per window type (standard, utility, sheet) for mask rounding. Measure in spike S2.
5. Whether ordering relative to another app's window works on current macOS (spike S4). If it does, it could simplify App Groups.
6. Windows: can the capture border be disabled for an **unpackaged** desktop app, or is packaging (MSIX) needed? Spike S7.
7. Windows 10 support: worth it? Recommendation: **no** for personal use, unless one of your machines is on Windows 10 (ADR-007).
8. Focus-mode integration API reliability on both OSes (Monocle couldn't make it reliable). Defer to Phase 5.

## 10.3 Assumptions
- Your machines: a Mac on macOS 14.6+ (ideally 15/26) and a Windows 11 22H2+ PC.
- Personal use: no store distribution, no notarisation requirement beyond what Gatekeeper needs locally (ad-hoc or personal Developer ID signing).
- You are comfortable with Rust (the current working repository is a Rust workspace).
