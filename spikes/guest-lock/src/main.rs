//! Spike S11 (docs/guest-lock-research.md §9): the six questions the Guest
//! Lock design rests on, one mode each. Nothing here needs a permission
//! except `tap` (Accessibility). Every mode ends by itself after a set
//! time, so a barrier can never strand the Mac.
//!
//! Usage:
//!   guest-lock layers                       the system surfaces on screen and their window levels
//!   guest-lock barrier [seconds]            Q1: cover everything but the window in front
//!   guest-lock auth [seconds]               Q2: the system unlock prompt, from a never-active app
//!   guest-lock tap [seconds]                Q3: which keys and gestures an event tap can stop
//!   guest-lock hide <bundle-id> [back-id]   Q4: hide another app; ask `back-id` to come forward
//!   guest-lock session [seconds]            Q5: which signals report the screen unlocking
//!   guest-lock click                        does a click on a click catcher stop there?
//!   GL_TMP=<dir> guest-lock spaces          which windows stay through a desktop switch, and which blurs die
//!                                           (records the test area; measure with spaces-measure.swift)
//!   guest-lock spaces membership            which ordinary-level windows belong to one desktop; Mission Control
//!   guest-lock spaces key right|left        press Ctrl-arrow once (for test scripts)
//!   guest-lock mc                           does Mission Control hide a Transient raised window?
//!   guest-lock failclosed dry|displaysleep|sac [--self-kill|--clean]
//!                                           Q6: a helper that locks the Mac when we die
//!
//! Environment:
//!   GL_LEVEL=25          window level of the barrier (25 status, 101 pop-up menu, 1000 screen saver)
//!   GL_BARRIER=tiles     tiles: up to four windows around the hole, nothing over it (default);
//!                        mask: one window per screen with a transparent hole
//!   GL_POLICY=prohibited auth: prohibited (as Focal, default) or accessory
//!   GL_ACTIVATE=1        auth: activate ourselves before asking
//!   GL_BARRIER_UP=1      auth: put the barrier up first
//!   GL_SWALLOW=0         tap: watch only, drop nothing
//!   GL_GESTURES=0        tap: let trackpad gesture events through

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("S11 is a macOS spike");
}

#[cfg(target_os = "macos")]
mod auth;
#[cfg(target_os = "macos")]
mod barrier;
#[cfg(target_os = "macos")]
mod common;
#[cfg(target_os = "macos")]
mod failclosed;
#[cfg(target_os = "macos")]
mod hide;
#[cfg(target_os = "macos")]
mod mc;
#[cfg(target_os = "macos")]
mod click;
#[cfg(target_os = "macos")]
mod session;
#[cfg(target_os = "macos")]
mod spaces;
#[cfg(target_os = "macos")]
mod tap;

#[cfg(target_os = "macos")]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rest = args.get(1..).unwrap_or(&[]);
    let seconds = |default: u64| rest.first().and_then(|s| s.parse().ok()).unwrap_or(default);
    match args.first().map(String::as_str) {
        Some("layers") => common::print_layers(),
        Some("barrier") => barrier::run(seconds(30)),
        Some("auth") => auth::run(seconds(40)),
        Some("tap") => tap::run(seconds(60)),
        Some("hide") => hide::run(rest),
        Some("session") => session::run(seconds(90)),
        Some("mc") => mc::run(),
        Some("spaces") if rest.first().map(String::as_str) == Some("membership") => spaces::membership(),
        Some("spaces") if rest.first().map(String::as_str) == Some("key") => spaces::key(rest.get(1).map(String::as_str)),
        Some("spaces") => spaces::run(),
        Some("click") => click::run(),
        Some("failclosed") => failclosed::run(rest),
        // Started by `failclosed`, never by hand.
        Some("helper") => failclosed::helper(rest),
        _ => {
            eprintln!("usage: guest-lock layers|barrier|auth|tap|hide|session|failclosed (see src/main.rs)");
            std::process::exit(2);
        }
    }
}
