//! Asking the system whether the person at the Mac is its owner, to end a
//! guest lock (ADR-038): Touch ID, Apple Watch or the login password,
//! through LocalAuthentication. Focal gets a yes or no; the password and
//! the fingerprint never reach it.
//!
//! The prompt is the system's own window, at a level far above the
//! barrier, and it shows for an app that is never active (spike S11).

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2_foundation::{NSError, NSString};

use focal_core::lock::Proof;

// Linked so the LAContext class is loaded.
#[link(name = "LocalAuthentication", kind = "framework")]
unsafe extern "C" {}

/// What the prompt says, after "“Focal” is trying to".
const REASON: &str = "unlock this Mac. Its owner locked it to the window you were using (Guest Lock). Only the owner can unlock it; Cancel takes you back to that window.";

/// LAPolicyDeviceOwnerAuthentication: biometrics or watch, else the password.
const DEVICE_OWNER_AUTHENTICATION: isize = 2;
/// LAErrorAuthenticationFailed: wrong finger or password, too many times.
const AUTHENTICATION_FAILED: isize = -1;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGSessionCopyCurrentDictionary() -> *mut std::ffi::c_void;
}

/// Whether the system's lock screen is up, from the window server's own
/// session record. Unlike the `com.apple.screenIs…` notifications, which
/// any process can post, nothing but the window server writes it. `None`
/// when there is no session record (S11 saw it flip within 0.3 s of the
/// notifications, both ways).
pub fn screen_locked() -> Option<bool> {
    let raw = unsafe { CGSessionCopyCurrentDictionary() };
    // A Copy function: the dictionary is ours to release, which
    // `Retained` does.
    let dict: Retained<objc2_foundation::NSDictionary<NSString, AnyObject>> = unsafe { Retained::from_raw(raw.cast()) }?;
    let flag = dict.objectForKey(&NSString::from_str("CGSSessionScreenIsLocked"));
    Some(flag.and_then(|v| v.downcast_ref::<objc2_foundation::NSNumber>().map(|n| n.boolValue())).unwrap_or(false))
}

fn context() -> Option<Retained<AnyObject>> {
    let class = AnyClass::get(c"LAContext")?;
    Some(unsafe { msg_send![class, new] })
}

/// Whether the system can verify the owner at all. Not on a Mac with no
/// login password: a lock there could never be ended, so none may start.
pub fn can_verify() -> bool {
    let Some(context) = context() else { return false };
    unsafe { msg_send![&*context, canEvaluatePolicy: DEVICE_OWNER_AUTHENTICATION, error: std::ptr::null_mut::<*mut NSError>()] }
}

/// Show the system's prompt. `done` runs on the main thread with the answer.
pub fn verify(done: impl Fn(Proof) + Clone + Send + 'static) {
    let Some(context) = context() else {
        log::error!("guest lock: LocalAuthentication is missing");
        done(Proof::Cancelled);
        return;
    };
    // The system puts "“Focal” is trying to" in front of this. It is often
    // a guest who sees it (a click outside the locked windows, another app),
    // so it says what is going on and what Cancel does.
    let reason = NSString::from_str(REASON);
    // The block keeps the context alive until the answer: releasing it
    // would cancel the prompt. The answer comes on a queue of its own.
    let keep = context.clone();
    let reply = RcBlock::new(move |ok: Bool, error: *mut NSError| {
        let _ = &keep;
        let proof = match unsafe { error.as_ref() } {
            _ if ok.as_bool() => Proof::Verified,
            Some(e) if e.code() == AUTHENTICATION_FAILED => Proof::Failed,
            // Cancelled, by the person or the system (sleep, another prompt).
            _ => Proof::Cancelled,
        };
        let done = done.clone();
        DispatchQueue::main().exec_async(move || done(proof));
    });
    let _: () = unsafe { msg_send![&*context, evaluatePolicy: DEVICE_OWNER_AUTHENTICATION, localizedReason: &*reason, reply: &*reply] };
}
