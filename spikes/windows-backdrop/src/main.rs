//! Spike S6 (+ the start of S5). One overlay window per monitor, kept
//! directly below the foreground window. Questions:
//!
//! 1. Does a system blur draw on a window that is click-through
//!    (`WS_EX_LAYERED | WS_EX_TRANSPARENT`) and never activated?
//!    Two blur sources:
//!    - `dwm`:  the DWM system backdrop, transient window (Desktop Acrylic).
//!    - `host`: Windows.UI.Composition's host backdrop brush (the
//!      desktop behind the window, pre-blurred by the system), with
//!      our own tint visual on top.
//! 2. Do clicks pass through to the windows underneath?
//! 3. Does "directly below the foreground window" hold as focus moves?
//!
//! 4. (Blur strength.) The host backdrop comes blurred by the system, at
//!    a fixed amount. Can our own effects go on top of it: an extra
//!    Gaussian blur (stronger than the system's) and saturation
//!    (monochrome)? While it runs, Ctrl+Alt+Shift with Up/Down changes
//!    the extra blur, M switches monochrome and T the tint.
//!
//! 5. (Window ordering, S5.) With the product rules in place, does the
//!    overlay stay right through Alt-Tab, Snap, Start, virtual desktops,
//!    elevated and Store apps, and Transparency effects turned off? The log
//!    reports each case; at exit it prints the spike's CPU use.
//!
//! Run: `windows-backdrop [host|dwm] [layered|plain] [auto] [global] [seconds]`.
//! Defaults: host, layered, 90. Quit early with Ctrl+Alt+Shift+Q.
//! It exits by itself after the given seconds, so the screen is never
//! left blurred.

#[cfg(not(windows))]
fn main() {
    eprintln!("windows-backdrop is a Windows spike");
}

#[cfg(windows)]
fn main() {
    if let Err(e) = win::run() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod effect;

#[cfg(windows)]
mod win {
    use std::cell::{Cell, RefCell};
    use std::time::Instant;

    use windows_numerics::Vector2;
    use windows::System::DispatcherQueueController;
    use windows::UI::Color;
    use windows::UI::Composition::{CompositionEffectBrush, CompositionEffectSourceParameter, Compositor, SpriteVisual};
    use windows::Graphics::Effects::IGraphicsEffectSource;
    use windows_collections::IIterable;

    use crate::effect::{Effect, GAUSSIAN_BLUR, Prop, SATURATION, Value};
    use windows::UI::Composition::Desktop::DesktopWindowTarget;
    use windows::UI::ViewManagement::UISettings;
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Dwm::*;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::*;
    use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
    use windows::Win32::System::WinRT::*;
    use windows::Win32::UI::Accessibility::*;
    use windows::Win32::UI::Controls::MARGINS;
    use windows::Win32::UI::HiDpi::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
    use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};
    use windows::core::*;

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Source {
        Dwm,
        Host,
    }

    /// Keeps the composition objects alive as long as the windows.
    struct Overlay {
        hwnd: HWND,
        /// The monitor it covers.
        rect: RECT,
        _target: Option<DesktopWindowTarget>,
        /// The effect brush (extra blur, saturation) and the tint visual.
        brush: Option<CompositionEffectBrush>,
        tint: Option<SpriteVisual>,
    }

    /// Extra blur on top of the system's, as a D2D standard deviation (DIPs).
    const BLUR_STEPS: [f32; 8] = [0.0, 2.0, 4.0, 8.0, 12.0, 20.0, 30.0, 45.0];

    struct State {
        overlays: Vec<Overlay>,
        blur_step: usize,
        mono: bool,
        tinted: bool,
        started: Instant,
        last_fg: HWND,
        /// The blur is off because the front window is elevated.
        paused: bool,
        transparency: Option<bool>,
        on_desktop: Option<bool>,
        desktops: Option<IVirtualDesktopManager>,
        follow_ups_fixed: u32,
    }

    thread_local! {
        static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
        /// The one-shot timer that places the overlay again after a
        /// foreground change (the window may not be raised yet).
        static FOLLOW_UP: Cell<usize> = const { Cell::new(0) };
        /// `global`: only the focused window is sharp; other monitors are
        /// fully blurred. Default (as on the Mac): per-screen, each monitor
        /// keeps its own front window sharp.
        static GLOBAL: Cell<bool> = const { Cell::new(false) };
    }

    const QUIT_HOTKEY: i32 = 1;
    const MORE_BLUR: i32 = 2;
    const LESS_BLUR: i32 = 3;
    const MONO: i32 = 4;
    const TINT: i32 = 5;
    /// `auto`: blur up through every step, monochrome on and off, tint off
    /// and on, then blur back down.
    const AUTO_SEQUENCE: [i32; 18] = [
        MORE_BLUR, MORE_BLUR, MORE_BLUR, MORE_BLUR, MORE_BLUR, MORE_BLUR, MORE_BLUR, MONO, MONO, TINT, TINT, LESS_BLUR,
        LESS_BLUR, LESS_BLUR, LESS_BLUR, LESS_BLUR, LESS_BLUR, LESS_BLUR,
    ];

    fn t() -> f64 {
        STATE.with(|s| s.borrow().as_ref().map_or(0.0, |s| s.started.elapsed().as_secs_f64()))
    }

    pub fn run() -> Result<()> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let source = if args.iter().any(|a| a == "dwm") { Source::Dwm } else { Source::Host };
        let layered = !args.iter().any(|a| a == "plain");
        let seconds: u32 = args.iter().find_map(|a| a.parse().ok()).unwrap_or(90);
        let auto = args.iter().any(|a| a == "auto");
        GLOBAL.set(args.iter().any(|a| a == "global"));
        println!("displays: {}", if GLOBAL.get() { "global (only the focused window sharp)" } else { "per-screen (each monitor keeps its front window sharp)" });
        println!("source {source:?}, layered {layered}, exits after {seconds} s (or Ctrl+Alt+Shift+Q)");

        unsafe {
            if let Err(e) = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) {
                println!("per-monitor-v2 DPI awareness: {e}");
            }
        }
        match UISettings::new().and_then(|u| u.AdvancedEffectsEnabled()) {
            Ok(on) => println!("transparency effects (Settings › Personalisation › Colours): {}", if on { "on" } else { "OFF" }),
            Err(e) => println!("transparency effects: unknown ({e})"),
        }

        // Windows.UI.Composition needs a dispatcher queue on this thread.
        let _queue: Option<DispatcherQueueController> = if source == Source::Host {
            let options = DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            };
            Some(unsafe { CreateDispatcherQueueController(options)? })
        } else {
            None
        };
        let compositor = if source == Source::Host { Some(Compositor::new()?) } else { None };

        let instance: HINSTANCE = unsafe { GetModuleHandleW(None)? }.into();
        let class = w!("FocalSpikeOverlay");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            lpszClassName: class,
            hbrBackground: HBRUSH(unsafe { GetStockObject(BLACK_BRUSH) }.0),
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
            ..Default::default()
        };
        if unsafe { RegisterClassW(&wc) } == 0 {
            return Err(Error::from_thread());
        }

        let mut overlays = Vec::new();
        for (i, r) in monitors().iter().enumerate() {
            let mut ex = WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
            if layered {
                ex |= WS_EX_LAYERED;
            }
            if source == Source::Host {
                // Content comes only from the compositor.
                ex |= WS_EX_NOREDIRECTIONBITMAP;
            }
            let hwnd = unsafe {
                CreateWindowExW(
                    ex,
                    class,
                    w!("Focal spike overlay"),
                    WS_POPUP,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    None,
                    None,
                    Some(instance),
                    None,
                )?
            };
            if layered {
                // A layered window shows nothing until it has attributes.
                unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)? };
            }
            let mut brush = None;
            let mut tint = None;
            let target = match source {
                Source::Dwm => {
                    let margins = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
                    report("extend frame", unsafe { DwmExtendFrameIntoClientArea(hwnd, &margins) });
                    report("DWMWA_SYSTEMBACKDROP_TYPE = transient window", set_attr(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_TRANSIENTWINDOW.0));
                    None
                }
                Source::Host => {
                    report("DWMWA_USE_HOSTBACKDROPBRUSH", set_attr(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, 1));
                    let c = compositor.as_ref().expect("compositor");
                    let (target, b, t) = host_backdrop(c, hwnd)?;
                    brush = b;
                    tint = Some(t);
                    Some(target)
                }
            };
            println!("overlay {i}: {}×{} at ({}, {}), hwnd {:?}", r.right - r.left, r.bottom - r.top, r.left, r.top, hwnd.0);
            {
                let m = unsafe { MonitorFromRect(r, MONITOR_DEFAULTTONEAREST) };
                let (mut dx, mut dy) = (0u32, 0u32);
                let _ = unsafe { GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) };
                let mut got = RECT::default();
                let _ = unsafe { GetWindowRect(hwnd, &mut got) };
                let same = got == *r;
                println!(
                    "  monitor scaling {}% (dpi {dx}); window rect {}×{} at ({}, {}){}",
                    dx * 100 / 96,
                    got.right - got.left,
                    got.bottom - got.top,
                    got.left,
                    got.top,
                    if same { ", matches the monitor" } else { "  !! does NOT match the monitor" }
                );
            }
            overlays.push(Overlay { hwnd, rect: *r, _target: target, brush, tint });
        }

        STATE.with(|s| {
            *s.borrow_mut() = Some(State {
                overlays,
                blur_step: 0,
                mono: false,
                tinted: true,
                started: Instant::now(),
                last_fg: HWND::default(),
                paused: false,
                transparency: transparency(),
                on_desktop: None,
                desktops: unsafe { CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL) }
                    .inspect_err(|e| println!("virtual desktop manager: {e}"))
                    .ok(),
                follow_ups_fixed: 0,
            })
        });

        let timers: (usize, usize, usize);
        unsafe {
            if RegisterHotKey(None, QUIT_HOTKEY, MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, u32::from(b'Q')).is_err() {
                println!("could not register Ctrl+Alt+Shift+Q; wait for the timeout instead");
            }
            let mods = MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT;
            for (id, key, what) in [
                (MORE_BLUR, VK_UP.0 as u32, "Up: more blur"),
                (LESS_BLUR, VK_DOWN.0 as u32, "Down: less blur"),
                (MONO, u32::from(b'M'), "M: monochrome"),
                (TINT, u32::from(b'T'), "T: tint"),
            ] {
                match RegisterHotKey(None, id, mods, key) {
                    Ok(()) => println!("  hotkey Ctrl+Alt+Shift+{what}: registered"),
                    Err(e) => println!("  could not register Ctrl+Alt+Shift+{what}: {e}"),
                }
            }
            if source == Source::Host {
                println!("keys: Ctrl+Alt+Shift + Up/Down (extra blur), M (monochrome), T (tint), Q (quit)");
            }
            // Thread timers (no window) get IDs of their own: keep them.
            timers = (
                SetTimer(None, 0, seconds * 1000, None),
                SetTimer(None, 0, 1000, None),
                if auto { SetTimer(None, 0, 3000, None) } else { usize::MAX },
            );
            if auto {
                println!("auto: one step every 3 s (blur up to 45, monochrome on/off, tint off/on, blur back down)");
            }
            let hook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(on_event),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            if hook.is_invalid() {
                println!("SetWinEventHook failed");
            }
        }
        restack(unsafe { GetForegroundWindow() }, "start");

        let mut auto_i = 0usize;
        let mut msg = MSG::default();
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
            if msg.hwnd.is_invalid() {
                match (msg.message, msg.wParam.0) {
                    (WM_HOTKEY, id) if id as i32 == QUIT_HOTKEY => break,
                    (WM_HOTKEY, id) => {
                        println!("{:.1}s WM_HOTKEY id {id}", t());
                        adjust(id as i32)
                    }
                    (WM_TIMER, id) if id == timers.2 => {
                        let step = AUTO_SEQUENCE[auto_i % AUTO_SEQUENCE.len()];
                        auto_i += 1;
                        adjust(step)
                    }
                    (WM_TIMER, id) if id == timers.0 => break,
                    (WM_TIMER, id) if id == timers.1 => check(),
                    (WM_TIMER, id) if id == FOLLOW_UP.get() => {
                        unsafe {
                            let _ = KillTimer(None, id);
                        }
                        FOLLOW_UP.set(0);
                        follow_up();
                    }
                    _ => {}
                }
            }
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        println!("{:.1}s quit", t());
        cpu_report();
        STATE.with(|s| {
            if let Some(st) = s.borrow_mut().take() {
                for o in st.overlays {
                    unsafe {
                        let _ = DestroyWindow(o.hwnd);
                    }
                }
            }
        });
        Ok(())
    }

    fn report(what: &str, r: Result<()>) {
        match r {
            Ok(()) => println!("  {what}: ok"),
            Err(e) => println!("  {what}: FAILED {e}"),
        }
    }

    fn set_attr(hwnd: HWND, attr: DWMWINDOWATTRIBUTE, value: i32) -> Result<()> {
        unsafe { DwmSetWindowAttribute(hwnd, attr, &value as *const i32 as *const _, size_of::<i32>() as u32) }
    }

    /// The host backdrop brush filling the window, run through our own
    /// effects (extra Gaussian blur, then saturation), with a light tint on
    /// top. If the compositor refuses the effects, the plain host brush.
    fn host_backdrop(c: &Compositor, hwnd: HWND) -> Result<(DesktopWindowTarget, Option<CompositionEffectBrush>, SpriteVisual)> {
        let interop: ICompositorDesktopInterop = c.cast()?;
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
        let root = c.CreateSpriteVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        let host = c.CreateHostBackdropBrush()?;
        let brush = match effect_brush(c) {
            Ok(brush) => {
                brush.SetSourceParameter(&HSTRING::from("backdrop"), &host)?;
                root.SetBrush(&brush)?;
                println!("  effects on the host backdrop (blur + saturation): ok");
                Some(brush)
            }
            Err(e) => {
                println!("  effects on the host backdrop: FAILED {e}; plain host backdrop instead");
                root.SetBrush(&host)?;
                None
            }
        };
        let tint = c.CreateSpriteVisual()?;
        tint.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        tint.SetBrush(&c.CreateColorBrushWithColor(Color { A: 30, R: 255, G: 255, B: 255 })?)?;
        root.Children()?.InsertAtTop(&tint)?;
        target.SetRoot(&root)?;
        Ok((target, brush, tint))
    }

    /// backdrop → Gaussian blur ("Blur.BlurAmount") → saturation
    /// ("Saturation.Saturation"), both animatable, so they change live.
    fn effect_brush(c: &Compositor) -> Result<CompositionEffectBrush> {
        let source: IGraphicsEffectSource = CompositionEffectSourceParameter::Create(&HSTRING::from("backdrop"))?.cast()?;
        let blur = Effect::create(
            "Blur",
            GAUSSIAN_BLUR,
            vec![
                Prop { name: "BlurAmount", value: Value::F32(BLUR_STEPS[0]) },
                // Balanced optimisation; hard border, so the screen edges stay opaque.
                Prop { name: "Optimization", value: Value::U32(1) },
                Prop { name: "BorderMode", value: Value::U32(1) },
            ],
            vec![source],
        );
        let saturation = Effect::create(
            "Saturation",
            SATURATION,
            vec![Prop { name: "Saturation", value: Value::F32(1.0) }],
            vec![blur.cast()?],
        );
        let animatable: IIterable<HSTRING> =
            vec![HSTRING::from("Blur.BlurAmount"), HSTRING::from("Saturation.Saturation")].into();
        let factory = c.CreateEffectFactoryWithProperties(&saturation, &animatable)?;
        factory.CreateBrush()
    }

    /// A hotkey: change the extra blur, monochrome or tint on every overlay.
    fn adjust(id: i32) {
        STATE.with(|s| {
            let mut b = s.borrow_mut();
            let Some(st) = b.as_mut() else { return };
            match id {
                MORE_BLUR => st.blur_step = (st.blur_step + 1).min(BLUR_STEPS.len() - 1),
                LESS_BLUR => st.blur_step = st.blur_step.saturating_sub(1),
                MONO => st.mono = !st.mono,
                TINT => st.tinted = !st.tinted,
                _ => return,
            }
            let blur = BLUR_STEPS[st.blur_step];
            let saturation = if st.mono { 0.0 } else { 1.0 };
            for o in &st.overlays {
                if let Some(brush) = &o.brush {
                    let props = brush.Properties();
                    let r = props
                        .and_then(|p| p.InsertScalar(&HSTRING::from("Blur.BlurAmount"), blur).map(|_| p))
                        .and_then(|p| p.InsertScalar(&HSTRING::from("Saturation.Saturation"), saturation));
                    if let Err(e) = r {
                        println!("  could not change the effect: {e}");
                    }
                }
                if let Some(t) = &o.tint {
                    let _ = t.SetIsVisible(st.tinted);
                }
            }
            println!(
                "{:.1}s extra blur {blur} (step {}/{}), monochrome {}, tint {}",
                st.started.elapsed().as_secs_f64(),
                st.blur_step,
                BLUR_STEPS.len() - 1,
                if st.mono { "on" } else { "off" },
                if st.tinted { "on" } else { "off" }
            );
        });
    }

    fn monitors() -> Vec<RECT> {
        unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
            let list = unsafe { &mut *(data.0 as *mut Vec<RECT>) };
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if unsafe { GetMonitorInfoW(m, &mut info) }.as_bool() {
                list.push(info.rcMonitor);
            }
            TRUE
        }
        let mut list: Vec<RECT> = Vec::new();
        unsafe {
            let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut list as *mut _ as isize));
        }
        list
    }

    fn class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        let n = unsafe { GetClassNameW(hwnd, &mut buf) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    fn exe_name(hwnd: HWND) -> String {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
            return format!("pid {pid} (no access)");
        };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len) };
        unsafe {
            let _ = CloseHandle(process);
        }
        match ok {
            Ok(()) => {
                let path = String::from_utf16_lossy(&buf[..len as usize]);
                format!("{} (pid {pid})", path.rsplit('\\').next().unwrap_or(&path))
            }
            Err(_) => format!("pid {pid}"),
        }
    }

    fn ours(hwnd: HWND) -> bool {
        STATE.with(|s| s.borrow().as_ref().is_some_and(|s| s.overlays.iter().any(|o| o.hwnd == hwnd)))
    }

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Kind {
        /// Bare desktop: hide the overlay.
        Desktop,
        /// Taskbar, Start, search, Alt-Tab, Task View, flyouts: keep the
        /// previous placement (ordering below a topmost shell window would
        /// make the overlay topmost).
        Shell,
        Normal,
    }

    fn kind(hwnd: HWND) -> Kind {
        let class = class_name(hwnd);
        // Variants carry suffixes, e.g. `XamlExplorerHostIslandWindow_WASDK`.
        if class.starts_with("XamlExplorerHostIslandWindow") {
            return Kind::Shell;
        }
        match class.as_str() {
            "Progman" | "WorkerW" => Kind::Desktop,
            "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "XamlExplorerHostIslandWindow"
            | "MultitaskingViewFrame"
            | "ForegroundStaging"
            | "TaskListThumbnailWnd"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
            | "Xaml_WindowedPopupClass"
            | "#32768"
            | "VirtualDesktopHotkeySwitcher"
            | "VirtualDesktopGestureSwitcher"
            | "ApplicationManager_DesktopShellWindow" => Kind::Shell,
            _ => Kind::Normal,
        }
    }

    fn set_paused(paused: bool) {
        STATE.with(|s| {
            if let Some(st) = s.borrow_mut().as_mut() {
                st.paused = paused;
            }
        });
    }

    /// Put every overlay directly below `fg`; hide them for the desktop and
    /// for elevated windows; leave them for shell surfaces.
    fn restack(fg: HWND, why: &str) {
        if fg.is_invalid() {
            return;
        }
        if ours(fg) {
            println!("{:.1}s {why}: !! the OVERLAY became the foreground window", t());
            return;
        }
        let class = class_name(fg);
        let k = kind(fg);
        let begin = Instant::now();
        STATE.with(|s| {
            if let Some(st) = s.borrow_mut().as_mut() {
                st.last_fg = fg;
            }
        });
        if k == Kind::Shell {
            println!("{:.1}s {why}: {class} · {} → shell surface, placement kept", t(), exe_name(fg));
            return;
        }
        let plan = plan(fg, k);
        let mut fg_denied = false;
        let mut parts = Vec::new();
        for (i, &(o, _, target)) in plan.iter().enumerate() {
            let what = unsafe {
                match target {
                    None => {
                        let _ = ShowWindow(o, SW_HIDE);
                        if k == Kind::Desktop { "hidden (desktop)".to_string() } else { "hidden (no window on it)".to_string() }
                    }
                    Some(w) if elevated(w) => {
                        fg_denied |= w == fg;
                        let _ = ShowWindow(o, SW_HIDE);
                        format!("ELEVATED {}, blur paused", exe_name(w))
                    }
                    Some(w) => {
                        // Show first: showing a hidden window raises it to
                        // the top, which would undo the placement.
                        let _ = ShowWindow(o, SW_SHOWNA);
                        if place_below(o, w) {
                            if w == fg { "below it".to_string() } else { format!("below its own front window, {} · {}", class_name(w), exe_name(w)) }
                        } else {
                            fg_denied |= w == fg;
                            let _ = ShowWindow(o, SW_HIDE);
                            format!("REFUSED below {} (not elevated: integrity or protection?), blur paused", exe_name(w))
                        }
                    }
                }
            };
            parts.push(format!("screen {i} {what}"));
        }
        set_paused(fg_denied);
        let bad = misplaced(&plan);
        println!(
            "{:.1}s {why}: {class} · {} → {} in {:.1} ms{}",
            t(),
            exe_name(fg),
            parts.join("; "),
            begin.elapsed().as_secs_f64() * 1000.0,
            if bad.is_empty() { "" } else { "  !! not directly below" }
        );
        for line in bad {
            println!("     {line}");
        }
    }

    /// For each overlay: the window it should sit directly below, or `None`
    /// to hide it.
    fn plan(fg: HWND, k: Kind) -> Vec<(HWND, RECT, Option<HWND>)> {
        let overlays: Vec<(HWND, RECT)> = STATE.with(|s| s.borrow().as_ref().map_or(Vec::new(), |st| st.overlays.iter().map(|o| (o.hwnd, o.rect)).collect()));
        overlays
            .into_iter()
            .map(|(o, rect)| {
                let target = if k == Kind::Desktop {
                    None
                } else if GLOBAL.get() || overlaps(frame(fg), rect) {
                    Some(fg)
                } else {
                    top_window_on(rect)
                };
                (o, rect, target)
            })
            .collect()
    }

    /// What is wrong with the current order, per overlay (empty: all right).
    fn misplaced(plan: &[(HWND, RECT, Option<HWND>)]) -> Vec<String> {
        let mut out = Vec::new();
        for (i, &(o, rect, target)) in plan.iter().enumerate() {
            let Some(w) = target else { continue };
            if !unsafe { IsWindowVisible(o) }.as_bool() {
                continue; // paused
            }
            match visible_between(w, o, rect) {
                Some(between) if between.is_empty() => {}
                Some(between) => out.push(format!("screen {i}: visible windows between: {}", between.join(", "))),
                None => out.push(format!("screen {i}: the overlay is not below {} at all", exe_name(w))),
            }
        }
        out
    }

    /// The window's visible frame (without the invisible resize borders).
    fn frame(hwnd: HWND) -> RECT {
        let mut r = RECT::default();
        let ok = unsafe { DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut _, size_of::<RECT>() as u32) }.is_ok();
        if !ok {
            let _ = unsafe { GetWindowRect(hwnd, &mut r) };
        }
        r
    }

    /// At least an 8×8 overlap, so a window's shadow or a pixel of border
    /// on the next monitor doesn't count.
    fn overlaps(a: RECT, b: RECT) -> bool {
        a.right.min(b.right) - a.left.max(b.left) >= 8 && a.bottom.min(b.bottom) - a.top.max(b.top) >= 8
    }

    fn cloaked(hwnd: HWND) -> bool {
        let mut c = 0u32;
        unsafe { DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut c as *mut _ as *mut _, size_of::<u32>() as u32) }.is_ok() && c != 0
    }

    /// A window the user sees as an app window: visible, not minimised, not
    /// cloaked (other virtual desktop, suspended app), not a tool or topmost
    /// window, not the shell, not ours.
    fn app_window(w: HWND) -> bool {
        unsafe {
            if !IsWindowVisible(w).as_bool() || IsIconic(w).as_bool() || cloaked(w) || ours(w) {
                return false;
            }
            let ex = GetWindowLongW(w, GWL_EXSTYLE) as u32;
            if ex & (WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0 | WS_EX_NOACTIVATE.0) != 0 {
                return false;
            }
        }
        let f = frame(w);
        kind(w) == Kind::Normal && f.right - f.left > 0 && f.bottom - f.top > 0
    }

    /// The front-most app window on the monitor `rect`.
    fn top_window_on(rect: RECT) -> Option<HWND> {
        let mut w = unsafe { GetTopWindow(None) }.ok()?;
        for _ in 0..2000 {
            if w.is_invalid() {
                return None;
            }
            if app_window(w) && overlaps(frame(w), rect) {
                return Some(w);
            }
            w = unsafe { GetWindow(w, GW_HWNDNEXT) }.ok()?;
        }
        None
    }

    /// Order `o` directly below `fg`. False when Windows refuses because
    /// `fg` belongs to an elevated process (UIPI).
    fn place_below(o: HWND, fg: HWND) -> bool {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        match unsafe { SetWindowPos(o, Some(fg), 0, 0, 0, 0, flags) } {
            Ok(()) => true,
            Err(e) if e.code() == E_ACCESSDENIED => false,
            Err(e) => {
                println!("  SetWindowPos below {:?} ({}): {e}", fg.0, exe_name(fg));
                true
            }
        }
    }

    /// Whether `hwnd`'s process runs elevated (asked directly, rather than
    /// inferred from a refused `SetWindowPos`). If the process can't be
    /// opened at all, report not elevated and let `SetWindowPos` decide.
    fn elevated(hwnd: HWND) -> bool {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else { return false };
        let mut token = HANDLE::default();
        let mut out = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let ok = unsafe {
            OpenProcessToken(process, TOKEN_QUERY, &mut token).is_ok()
                && GetTokenInformation(token, TokenElevation, Some(&mut out as *mut _ as *mut _), size_of::<TOKEN_ELEVATION>() as u32, &mut len).is_ok()
        };
        unsafe {
            if !token.is_invalid() {
                let _ = CloseHandle(token);
            }
            let _ = CloseHandle(process);
        }
        ok && out.TokenIsElevated != 0
    }

    /// About 50 ms after a foreground change: the window may have been
    /// raised since. Place again if the order is off.
    fn follow_up() {
        let fg = unsafe { GetForegroundWindow() };
        let paused = STATE.with(|s| s.borrow().as_ref().is_some_and(|s| s.paused));
        if paused || kind(fg) != Kind::Normal || ours(fg) {
            return;
        }
        if !misplaced(&plan(fg, Kind::Normal)).is_empty() {
            STATE.with(|s| s.borrow_mut().as_mut().expect("state").follow_ups_fixed += 1);
            restack(fg, "follow-up 50 ms (window raised late)");
        }
    }

    fn transparency() -> Option<bool> {
        UISettings::new().and_then(|u| u.AdvancedEffectsEnabled()).ok()
    }

    /// The spike's own CPU time over the run.
    fn cpu_report() {
        let (mut c, mut e, mut k, mut u) = Default::default();
        if unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) }.is_err() {
            return;
        }
        let secs = |f: FILETIME| ((u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime)) as f64 / 1e7;
        let cpu = secs(k) + secs(u);
        let wall = t().max(0.001);
        let follow = STATE.with(|s| s.borrow().as_ref().map_or(0, |s| s.follow_ups_fixed));
        println!("cpu: {cpu:.2} s over {wall:.0} s = {:.2}% of one core; follow-ups that fixed the order: {follow}", cpu / wall * 100.0);
    }

    /// The visible windows between `top` and `o` in z-order, or `None` if
    /// `o` is not below `top`.
    fn visible_between(top: HWND, o: HWND, rect: RECT) -> Option<Vec<String>> {
        let mut out = Vec::new();
        let mut w = top;
        for _ in 0..2000 {
            w = match unsafe { GetWindow(w, GW_HWNDNEXT) } {
                Ok(n) if !n.is_invalid() => n,
                _ => return None,
            };
            if w == o {
                return Some(out);
            }
            if unsafe { IsWindowVisible(w) }.as_bool() && !ours(w) && !cloaked(w) && overlaps(frame(w), rect) {
                out.push(format!("{} · {}", class_name(w), exe_name(w)));
            }
        }
        None
    }

    /// The safety poll: is the overlay still directly below the foreground?
    fn check() {
        let fg = unsafe { GetForegroundWindow() };
        let last = STATE.with(|s| s.borrow().as_ref().expect("state").last_fg);
        watch_settings();
        if fg != last {
            restack(fg, "poll found a new foreground (missed event?)");
            return;
        }
        let paused = STATE.with(|s| s.borrow().as_ref().is_some_and(|s| s.paused));
        if paused || kind(fg) != Kind::Normal || ours(fg) {
            return;
        }
        let plan = plan(fg, Kind::Normal);
        let hidden_but_needed = plan.iter().any(|&(o, _, t)| t.is_some_and(|w| !elevated(w)) && !unsafe { IsWindowVisible(o) }.as_bool());
        if hidden_but_needed || !misplaced(&plan).is_empty() {
            restack(fg, "poll found the order changed");
        }
    }

    /// Log changes to Transparency effects and to whether the overlay is on
    /// the current virtual desktop.
    fn watch_settings() {
        STATE.with(|s| {
            let mut b = s.borrow_mut();
            let Some(st) = b.as_mut() else { return };
            let now = transparency();
            if now != st.transparency {
                println!("{:.1}s transparency effects changed: {:?} → {:?}", st.started.elapsed().as_secs_f64(), st.transparency, now);
                st.transparency = now;
            }
            if let (Some(m), Some(o)) = (&st.desktops, st.overlays.first()) {
                let on = unsafe { m.IsWindowOnCurrentVirtualDesktop(o.hwnd) }.ok().map(|b| b.as_bool());
                if on != st.on_desktop {
                    println!("{:.1}s overlay on the current virtual desktop: {on:?}", st.started.elapsed().as_secs_f64());
                    st.on_desktop = on;
                }
            }
        });
    }

    unsafe extern "system" fn on_event(_: HWINEVENTHOOK, event: u32, hwnd: HWND, id_object: i32, _: i32, _: u32, _: u32) {
        if event == EVENT_SYSTEM_FOREGROUND && id_object == OBJID_WINDOW.0 {
            restack(hwnd, "foreground");
            unsafe {
                if FOLLOW_UP.get() != 0 {
                    let _ = KillTimer(None, FOLLOW_UP.get());
                }
                FOLLOW_UP.set(SetTimer(None, 0, 50, None));
            }
        }
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                println!("{:.1}s display change (msg {msg:#x}): overlays are NOT resized in the spike", t());
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }
}
