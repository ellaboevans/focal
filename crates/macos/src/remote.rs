//! Automation on macOS (ADR-016): `focal://` URLs arrive as Apple events,
//! and the `focal` command line talks to the running app over a Unix
//! socket beside the settings file. Both are parsed by
//! `focal_core::remote` and carried out by the controller.
//!
//! The socket protocol is one JSON line each way. The request is
//! `{"command":"blur/40"}`; the reply is `{"ok":true,"status":{…}}` or
//! `{"ok":false,"error":"…"}`.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use dispatch2::DispatchQueue;
use focal_core::remote::{self, Request};
use focal_core::{Source, Status};
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::{MainThreadMarker, NSAppleEventDescriptor, NSAppleEventManager, NSObject};
use serde_json::{Value, json};

/// How long a client may take to send its request.
const READ_TIMEOUT: Duration = Duration::from_secs(2);

/// Apple event codes for "open this URL" ('GURL', 'GURL') and its
/// direct parameter ('----').
const INTERNET_EVENT_CLASS: u32 = u32::from_be_bytes(*b"GURL");
const GET_URL: u32 = u32::from_be_bytes(*b"GURL");
const DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");

/// Carry out a parsed request, on the main thread. The controller provides
/// this; `None` means it was busy.
pub type Runner = fn(Request, Source) -> Option<Result<Value, String>>;

define_class!(
    /// Receives `focal://` URLs from LaunchServices.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FocalUrlHandler"]
    #[ivars = Runner]
    struct UrlHandler;

    impl UrlHandler {
        #[unsafe(method(handleGetURL:withReply:))]
        fn handle_get_url(&self, event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            // Sent directly: the typed binding needs all of CoreServices.
            let param: Option<Retained<NSAppleEventDescriptor>> =
                unsafe { msg_send![event, paramDescriptorForKeyword: DIRECT_OBJECT] };
            let Some(url) = param.and_then(|d| d.stringValue()) else {
                return;
            };
            let url = url.to_string();
            match remote::parse(&url) {
                Ok(request) => {
                    log::info!("url: {url}");
                    run_later(*self.ivars(), request, Source::Url);
                }
                // ADR-016 asks for a brief notice; the log is it for now.
                Err(e) => log::warn!("url {url}: {e}"),
            }
        }
    }
);

/// Run `request` now, or on the next main-queue turn if the controller is
/// busy, logging any error (a URL has no one to answer).
fn run_later(runner: Runner, request: Request, source: Source) {
    match runner(request.clone(), source) {
        Some(Ok(_)) => {}
        Some(Err(e)) => log::warn!("{source:?}: {e}"),
        None => DispatchQueue::main().exec_async(move || run_later(runner, request, source)),
    }
}

/// Start taking `focal://` URLs. Call before the app runs, so a URL that
/// launched Focal is not missed. Keep the handler alive for the app's life.
pub fn handle_urls(mtm: MainThreadMarker, runner: Runner) -> Retained<NSObject> {
    let handler = UrlHandler::alloc(mtm).set_ivars(runner);
    let handler: Retained<UrlHandler> = unsafe { msg_send![super(handler), init] };
    let manager = NSAppleEventManager::sharedAppleEventManager();
    unsafe {
        let _: () = msg_send![
            &manager,
            setEventHandler: &*handler,
            andSelector: sel!(handleGetURL:withReply:),
            forEventClass: INTERNET_EVENT_CLASS,
            andEventID: GET_URL
        ];
    }
    Retained::into_super(handler)
}

/// Listen for the command line on `path`, on a thread of its own. Only one
/// Focal runs per user (main.rs holds a lock), so a socket file already
/// there is a leftover and is replaced.
pub fn listen(path: PathBuf, runner: Runner) {
    let listener = match bind(&path) {
        Ok(l) => l,
        Err(e) => {
            log::error!("command line unavailable: {} ({e})", path.display());
            return;
        }
    };
    log::info!("listening for the command line on {}", path.display());
    let spawned = std::thread::Builder::new().name("focal-remote".into()).spawn(move || {
        for stream in listener.incoming() {
            match stream {
                Ok(stream) => serve(stream, runner),
                Err(e) => log::warn!("command line: {e}"),
            }
        }
    });
    if let Err(e) = spawned {
        log::error!("command line unavailable: {e}");
    }
}

fn bind(path: &Path) -> std::io::Result<UnixListener> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let listener = UnixListener::bind(path)?;
    // Only this user may send commands.
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

/// Answer one client: read its request, run it on the main thread, reply.
fn serve(stream: UnixStream, runner: Runner) {
    let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
    let mut line = String::new();
    let reply = match BufReader::new(&stream).read_line(&mut line) {
        Ok(0) => return,
        Ok(_) => answer(&line, runner),
        Err(e) => json!({ "ok": false, "error": format!("could not read the request: {e}") }),
    };
    let mut out = &stream;
    let _ = writeln!(out, "{reply}");
}

fn answer(line: &str, runner: Runner) -> Value {
    let command = match serde_json::from_str::<Value>(line) {
        Ok(v) => v.get("command").and_then(Value::as_str).map(str::to_string),
        Err(_) => None,
    };
    let Some(command) = command else {
        return json!({ "ok": false, "error": "expected {\"command\": \"…\"}" });
    };
    let request = match remote::parse(&command) {
        Ok(r) => r,
        Err(e) => return json!({ "ok": false, "error": e }),
    };
    if request != Request::Status {
        log::info!("command line: {command}");
    }
    let (tx, rx) = mpsc::channel();
    DispatchQueue::main().exec_sync(move || {
        let _ = tx.send(runner(request, Source::Cli));
    });
    match rx.recv() {
        Ok(Some(Ok(status))) => json!({ "ok": true, "status": status }),
        Ok(Some(Err(e))) => json!({ "ok": false, "error": e }),
        _ => json!({ "ok": false, "error": "Focal is busy; try again" }),
    }
}

/// The state as the command line reports it.
pub fn status_json(status: &Status, description: &str, settings: &focal_core::Settings) -> Value {
    let state = if !status.enabled {
        "off"
    } else if status.suspended.iter().any(|s| matches!(s, focal_core::Suspension::Peek | focal_core::Suspension::CornerPeek)) {
        "peeking"
    } else if !status.suspended.is_empty() || status.bypass.is_some() {
        "paused"
    } else {
        "on"
    };
    let bypass = status.bypass.as_ref().map(|b| match b {
        focal_core::Bypass::IgnoredApp(_) => "ignored-app",
        focal_core::Bypass::NoFocusedWindow => "no-focused-window",
        focal_core::Bypass::NoFrontmostApp => "no-frontmost-app",
        focal_core::Bypass::Desktop => "desktop",
    });
    let suspended: Vec<&str> = status
        .suspended
        .iter()
        .map(|s| match s {
            focal_core::Suspension::DisplayRebuild => "display-rebuild",
            focal_core::Suspension::Sleep => "sleep",
            focal_core::Suspension::SessionInactive => "session-inactive",
            focal_core::Suspension::Peek => "peek",
            focal_core::Suspension::FileDrag => "file-drag",
            focal_core::Suspension::CornerPeek => "corner-peek",
        })
        .collect();
    let frontmost = status.frontmost.as_ref().map(|a| {
        json!({
            "name": a.name,
            "id": a.id,
            "pid": a.pid,
            "ignored": a.id.as_deref().is_some_and(|id| settings.is_ignored(id)),
        })
    });
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "state": state,
        "enabled": status.enabled,
        "description": description,
        "suspended": suspended,
        "bypass": bypass,
        "blur_unavailable": status.blur_unavailable,
        "frontmost": frontmost,
        "effect": settings.effect,
        "gradient": settings.gradient,
        "ignored_apps": settings.rules.ignored_apps,
        "app_wide": settings.rules.app_wide,
        "groups": settings.rules.groups,
        "pinned_windows": status.pins,
        "focused_pinned": status.focused_pinned,
        "corner_peek": focal_core::settings::corner_name(settings.gestures.corner_peek),
        "dark_look": settings.general.dark_look,
        "reveal": focal_core::settings::reveal_name(settings.general.reveal),
    })
}
