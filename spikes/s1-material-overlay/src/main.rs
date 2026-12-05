//! Spike S1 (docs/09-roadmap.md): one borderless, transparent, click-through
//! window per screen whose content view is a behind-window visual-effect
//! view. Question: does it blur other apps' windows with no permission
//! prompt? Exits by itself after the given number of seconds.
//!
//! Usage: s1-material-overlay [seconds] [material]
//! material: fullscreen (default), hud, window, under, sidebar, menu,
//! popover, header, sheet, titlebar, content, tooltip

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("S1 is a macOS spike");
}

#[cfg(target_os = "macos")]
fn main() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor,
        NSFloatingWindowLevel, NSScreen, NSVisualEffectBlendingMode, NSVisualEffectMaterial,
        NSVisualEffectState, NSVisualEffectView, NSWindow, NSWindowCollectionBehavior,
        NSWindowStyleMask, NSWorkspace,
    };
    use objc2_foundation::{NSPoint, NSRect};

    let mut args = std::env::args().skip(1);
    let seconds: u64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(8);
    let material_name = args.next().unwrap_or_else(|| "fullscreen".into());
    let material = match material_name.as_str() {
        "hud" => NSVisualEffectMaterial::HUDWindow,
        "window" => NSVisualEffectMaterial::WindowBackground,
        "under" => NSVisualEffectMaterial::UnderWindowBackground,
        "sidebar" => NSVisualEffectMaterial::Sidebar,
        "menu" => NSVisualEffectMaterial::Menu,
        "popover" => NSVisualEffectMaterial::Popover,
        "header" => NSVisualEffectMaterial::HeaderView,
        "sheet" => NSVisualEffectMaterial::Sheet,
        "titlebar" => NSVisualEffectMaterial::Titlebar,
        "content" => NSVisualEffectMaterial::ContentBackground,
        "tooltip" => NSVisualEffectMaterial::ToolTip,
        _ => NSVisualEffectMaterial::FullScreenUI,
    };

    let mtm = MainThreadMarker::new().expect("must run on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    // Accessory: no Dock icon, never takes focus from the app being blurred around.
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    let reduce_transparency =
        NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency();
    println!("reduce transparency: {reduce_transparency}");
    println!("material: {material_name}, quitting after {seconds}s");

    let screens = NSScreen::screens(mtm);
    let mut windows = Vec::new();
    for (i, screen) in screens.iter().enumerate() {
        let frame = screen.frame();
        println!(
            "screen {i}: origin ({}, {}) size {}x{} scale {}",
            frame.origin.x, frame.origin.y, frame.size.width, frame.size.height,
            screen.backingScaleFactor()
        );
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                mtm.alloc::<NSWindow>(),
                frame,
                NSWindowStyleMask::Borderless,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        window.setHasShadow(false);
        window.setIgnoresMouseEvents(true);
        window.setLevel(NSFloatingWindowLevel);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );

        let bounds = NSRect::new(NSPoint::new(0.0, 0.0), frame.size);
        let view = NSVisualEffectView::initWithFrame(mtm.alloc::<NSVisualEffectView>(), bounds);
        view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        view.setMaterial(material);
        view.setState(NSVisualEffectState::Active);
        window.setContentView(Some(&view));
        window.setFrame_display(frame, true);
        window.orderFrontRegardless();
        windows.push(window);
    }
    println!("overlays: {}", windows.len());

    // Test harness: with S1_SNAPSHOT_DIR set, capture every display 2s in
    // (the capture permission belongs to the terminal, not to this spike).
    if let Ok(dir) = std::env::var("S1_SNAPSHOT_DIR") {
        let count = windows.len();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let files: Vec<String> =
                (0..count).map(|i| format!("{dir}/overlay-{i}.png")).collect();
            let status = std::process::Command::new("screencapture").arg("-x").args(&files).status();
            println!("snapshot: {status:?} -> {files:?}");
        });
    }

    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(seconds));
        println!("time up, exiting");
        std::process::exit(0);
    });
    app.run();
}
