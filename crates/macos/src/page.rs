//! Where a browser's page is in its window, for Guest Lock (ADR-038): a
//! locked browser window is held to its page, so everything in the window
//! outside the page (tabs, toolbar, a sidebar or side panel) catches
//! clicks (`focal_core::lock::browser_controls`).
//!
//! With Accessibility, the page is found in the window's accessibility
//! tree (see [`page`]). Chromium shows its page as a scroll area until its
//! own accessibility is turned on (Focal doesn't turn it on); Safari and
//! Firefox show a web area. Only roles and
//! frames are read, never titles, values or text, and every call has a
//! short time limit, so a busy browser can't hold Focal up. Without
//! Accessibility, or when the page can't be found, a fixed band along the
//! top stands in ([`fallback_band`]).

use std::ffi::c_void;
use std::time::{Duration, Instant};

use focal_core::Rect;
use objc2_core_foundation::{CFString, CGPoint, CGSize};

type Ref = *const c_void;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCreateApplication(pid: i32) -> Ref;
    fn AXUIElementCopyAttributeValue(element: Ref, attribute: Ref, value: *mut Ref) -> i32;
    fn AXUIElementCopyElementAtPosition(element: Ref, x: f32, y: f32, out: *mut Ref) -> i32;
    fn AXUIElementSetMessagingTimeout(element: Ref, seconds: f32) -> i32;
    fn AXValueGetValue(value: Ref, kind: u32, out: *mut c_void) -> u8;
    fn AXValueGetTypeID() -> usize;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(cf: *const c_void);
    fn CFGetTypeID(cf: Ref) -> usize;
    fn CFStringGetTypeID() -> usize;
}

const AX_POINT: u32 = 1;
const AX_SIZE: u32 = 2;

/// Each call to the browser waits at most this long (s).
const CALL_LIMIT: f32 = 0.1;
/// The whole search, at most.
const SEARCH_LIMIT: Duration = Duration::from_millis(200);
/// How far up from the hit to look for the window.
const MAX_DEPTH: usize = 40;
/// A page smaller than this share of its window isn't the page.
const MIN_SHARE: f64 = 0.3;

/// A Core Foundation object this module owns.
struct Owned(Ref);

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) };
    }
}

fn copy(element: Ref, attribute: &str) -> Option<Owned> {
    let name = CFString::from_str(attribute);
    let mut value: Ref = std::ptr::null();
    let ok = unsafe { AXUIElementCopyAttributeValue(element, (&*name as *const CFString).cast(), &mut value) } == 0;
    (ok && !value.is_null()).then(|| Owned(value))
}

fn role(element: Ref) -> Option<String> {
    let value = copy(element, "AXRole")?;
    (unsafe { CFGetTypeID(value.0) } == unsafe { CFStringGetTypeID() }).then(|| unsafe { &*value.0.cast::<CFString>() }.to_string())
}

fn frame(element: Ref) -> Option<Rect> {
    let (position, size) = (copy(element, "AXPosition")?, copy(element, "AXSize")?);
    let value = |v: &Owned| unsafe { CFGetTypeID(v.0) } == unsafe { AXValueGetTypeID() };
    if !value(&position) || !value(&size) {
        return None;
    }
    let (mut p, mut s) = (CGPoint::new(0.0, 0.0), CGSize::new(0.0, 0.0));
    let ok = unsafe {
        AXValueGetValue(position.0, AX_POINT, (&raw mut p).cast()) != 0 && AXValueGetValue(size.0, AX_SIZE, (&raw mut s).cast()) != 0
    };
    ok.then(|| Rect::new(p.x, p.y, s.width, s.height))
}

fn close(a: &Rect, b: &Rect) -> bool {
    (a.x - b.x).abs() <= 1.0 && (a.y - b.y).abs() <= 1.0 && (a.w - b.w).abs() <= 1.0 && (a.h - b.h).abs() <= 1.0
}

/// Where the page is in `pid`'s window at `window` (CoreGraphics
/// coordinates, as the window list gives them), if it can be told.
///
/// A point in the window is hit-tested in the browser's own accessibility
/// tree, and the walk up to the window keeps the outermost web area or
/// scroll area: the page, whatever is inside it. Chromium lists its page
/// among the window's children only once its own accessibility is on, but
/// a hit-test reaches it either way. A few points, in case one lands on
/// something over the page (a find bar, another window of the browser).
pub fn page(pid: i32, window: Rect) -> Option<Rect> {
    if !crate::keyfilter::trusted() {
        return None;
    }
    let app = unsafe { AXUIElementCreateApplication(pid) };
    if app.is_null() {
        return None;
    }
    let app = Owned(app);
    unsafe { AXUIElementSetMessagingTimeout(app.0, CALL_LIMIT) };
    let started = Instant::now();
    for (fx, fy) in [(0.5, 0.5), (0.5, 0.75), (0.75, 0.6), (0.25, 0.6)] {
        if started.elapsed() > SEARCH_LIMIT {
            break;
        }
        let (x, y) = (window.x + window.w * fx, window.y + window.h * fy);
        let mut hit: Ref = std::ptr::null();
        if unsafe { AXUIElementCopyElementAtPosition(app.0, x as f32, y as f32, &mut hit) } != 0 || hit.is_null() {
            continue;
        }
        let mut element = Owned(hit);
        let mut page = None;
        for _ in 0..MAX_DEPTH {
            match role(element.0).as_deref() {
                Some("AXWebArea" | "AXScrollArea") => page = frame(element.0).or(page),
                Some("AXWindow") => {
                    if frame(element.0).is_some_and(|f| close(&f, &window))
                        && let Some(page) = page.filter(|p| fits(p, &window))
                    {
                        return Some(page);
                    }
                    break;
                }
                _ => {}
            }
            let Some(parent) = copy(element.0, "AXParent") else { break };
            element = parent;
        }
    }
    None
}

/// Inside the window, and most of it.
fn fits(page: &Rect, window: &Rect) -> bool {
    let inside = page.x >= window.x - 1.0
        && page.y >= window.y - 1.0
        && page.x + page.w <= window.x + window.w + 1.0
        && page.y + page.h <= window.y + window.h + 1.0;
    inside && page.w * page.h >= MIN_SHARE * window.w * window.h
}

/// Without Accessibility: how far down from a window's top the page
/// starts, for the browsers that keep their controls along the top. Tall
/// enough for the tabs, the toolbar and a bookmarks or favorites bar; with
/// no such bar, the top of the page is caught too (it still shows). Arc
/// keeps its controls in a sidebar, so a band along the top can't hold it.
pub fn fallback_band(app_id: &str) -> Option<f64> {
    let browser = focal_core::lock::browser(app_id)?;
    match browser.name {
        "Arc" => None,
        "Safari" => Some(SAFARI_BAND),
        _ => Some(CHROMIUM_BAND),
    }
}

const CHROMIUM_BAND: f64 = 122.0;
const SAFARI_BAND: f64 = 132.0;

#[cfg(test)]
mod tests {
    /// Against the browsers running now: `cargo test -p focal-macos page -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn finds_the_page_in_running_browsers() {
        let obs = crate::windowlist::observe(0);
        for w in obs.windows {
            let Some(app) = objc2_app_kit::NSRunningApplication::runningApplicationWithProcessIdentifier(w.pid) else { continue };
            let Some(id) = app.bundleIdentifier().map(|s| s.to_string()) else { continue };
            if focal_core::lock::browser(&id).is_none() {
                continue;
            }
            let started = std::time::Instant::now();
            let page = super::page(w.pid, w.frame);
            println!("{id} window {:?} page {:?} in {:?}", w.frame, page, started.elapsed());
        }
    }
}
