//! Updates through Sparkle (ADR-036). Sparkle.framework ships inside the
//! app (Contents/Frameworks) and is loaded at run time, so a build without
//! it, such as `cargo run`, still works: Check for Updates then opens the
//! changelog in the browser, as before.
//!
//! Focal never activates (ADR-033), so Sparkle's window would open behind
//! the app in use. Instead Sparkle's "gentle reminders" are used, as its
//! documentation recommends for menu-bar apps: a scheduled check that
//! finds an update never shows a window. The menu-bar icon gets a dot and
//! the menu offers the update. Only when the person asks (the menu, the
//! panel or `focal check-updates`) does Focal become a normal app for the
//! length of Sparkle's window, then goes back to never activating.

use std::cell::{Cell, OnceCell, RefCell};

use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use objc2_foundation::{NSBundle, NSObjectProtocol, NSString};

struct Sparkle {
    controller: Retained<AnyObject>,
    _delegate: Retained<Reminders>,
}

thread_local! {
    static SPARKLE: OnceCell<Option<Sparkle>> = const { OnceCell::new() };
    /// The version a scheduled check found, until the person looks at it.
    static WAITING: RefCell<Option<String>> = const { RefCell::new(None) };
    /// Focal is a normal app while Sparkle's window is up.
    static IN_FRONT: Cell<bool> = const { Cell::new(false) };
    /// What `follow` last told Sparkle.
    static AUTOMATIC: Cell<Option<bool>> = const { Cell::new(None) };
}

define_class!(
    /// Sparkle's `SPUStandardUserDriverDelegate`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FocalUpdateReminders"]
    struct Reminders;

    impl Reminders {
        #[unsafe(method(supportsGentleScheduledUpdateReminders))]
        fn gentle(&self) -> Bool {
            Bool::YES
        }

        /// A scheduled check found an update: never show it straight away,
        /// since that would mean taking focus.
        #[unsafe(method(standardUserDriverShouldHandleShowingScheduledUpdate:andInImmediateFocus:))]
        fn should_show(&self, _update: &AnyObject, _immediate: Bool) -> Bool {
            Bool::NO
        }

        #[unsafe(method(standardUserDriverWillHandleShowingUpdate:forUpdate:state:))]
        fn will_show(&self, handled: Bool, update: &AnyObject, _state: &AnyObject) {
            if handled.as_bool() {
                return;
            }
            let version: Option<Retained<NSString>> = unsafe { msg_send![update, displayVersionString] };
            let version = version.map(|v| v.to_string()).unwrap_or_default();
            log::info!("updates: Focal {version} is available");
            set_waiting(Some(version));
        }

        #[unsafe(method(standardUserDriverDidReceiveUserAttentionForUpdate:))]
        fn seen(&self, _update: &AnyObject) {
            set_waiting(None);
        }

        #[unsafe(method(standardUserDriverWillFinishUpdateSession))]
        fn finished(&self) {
            set_waiting(None);
            if IN_FRONT.replace(false) {
                NSApplication::sharedApplication(self.mtm()).setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
            }
        }
    }

    unsafe impl NSObjectProtocol for Reminders {}
);

impl Reminders {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

fn set_waiting(version: Option<String>) {
    let changed = WAITING.with(|w| w.replace(version.clone()) != version);
    if changed {
        crate::app::update_reminder_changed();
    }
}

/// The version waiting to be installed, if a scheduled check found one.
pub fn waiting() -> Option<String> {
    WAITING.with(|w| w.borrow().clone())
}

fn with_sparkle<R>(f: impl FnOnce(&Sparkle) -> R) -> Option<R> {
    SPARKLE.with(|cell| cell.get().and_then(Option::as_ref).map(f))
}

fn load(mtm: MainThreadMarker, automatic: bool) -> Option<Sparkle> {
    let frameworks = NSBundle::mainBundle().privateFrameworksPath()?;
    let path = frameworks.stringByAppendingPathComponent(&NSString::from_str("Sparkle.framework"));
    let Some(bundle) = NSBundle::bundleWithPath(&path) else {
        log::info!("updates: no Sparkle.framework in the app; Check for Updates opens the changelog");
        return None;
    };
    if let Err(e) = unsafe { bundle.loadAndReturnError() } {
        log::error!("updates: could not load Sparkle: {}", e.localizedDescription());
        return None;
    }
    let class = AnyClass::get(c"SPUStandardUpdaterController")?;
    let delegate = Reminders::new(mtm);
    let nil: *const AnyObject = std::ptr::null();
    let controller: Option<Retained<AnyObject>> = unsafe {
        let allocated: Allocated<AnyObject> = msg_send![class, alloc];
        msg_send![allocated, initWithStartingUpdater: Bool::NO, updaterDelegate: nil, userDriverDelegate: &*delegate]
    };
    let sparkle = Sparkle { controller: controller?, _delegate: delegate };
    // The setting first, so the updater starts with the right schedule.
    set_automatic(&sparkle, automatic);
    unsafe {
        let _: () = msg_send![&*sparkle.controller, startUpdater];
    }
    log::info!("updates: Sparkle started; daily checks {}", if automatic { "on" } else { "off" });
    Some(sparkle)
}

fn set_automatic(sparkle: &Sparkle, on: bool) {
    AUTOMATIC.set(Some(on));
    unsafe {
        let updater: Retained<AnyObject> = msg_send![&*sparkle.controller, updater];
        let _: () = msg_send![&*updater, setAutomaticallyChecksForUpdates: Bool::new(on)];
    }
}

/// Start the updater at launch, so its scheduled checks run. `automatic`
/// is the `check_for_updates` setting.
pub fn start(mtm: MainThreadMarker, automatic: bool) {
    SPARKLE.with(|cell| {
        cell.get_or_init(|| load(mtm, automatic));
    });
}

/// Follow the `check_for_updates` setting after a change.
pub fn follow(automatic: bool) {
    if AUTOMATIC.get() == Some(automatic) {
        return;
    }
    with_sparkle(|s| {
        set_automatic(s, automatic);
        log::info!("updates: daily checks {}", if automatic { "on" } else { "off" });
    });
}

/// "Check for Updates…": Sparkle's check, in front of the app in use, or
/// the changelog without Sparkle. With an update waiting, this shows it.
pub fn check_now(mtm: MainThreadMarker) {
    let started = with_sparkle(|s| {
        let app = NSApplication::sharedApplication(mtm);
        if !IN_FRONT.replace(true) {
            app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        }
        // Cooperative activation refuses `activate()` while another app is
        // in front (ADR-033, S9); the person asked for this window.
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
        let nil: *const AnyObject = std::ptr::null();
        unsafe {
            let _: () = msg_send![&*s.controller, checkForUpdates: nil];
        }
    });
    if started.is_none() {
        crate::app::open_link(&focal_core::controller::updates_url());
    }
}
