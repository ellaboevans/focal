//! Automation on Windows (ADR-016): the `focal` command line talks to the
//! running Focal over a named pipe, and `focal://` URLs start `focal.exe`
//! with the URL, which forwards it the same way (src/main.rs). Both are
//! parsed by `focal_core::remote` and carried out by the controller.
//!
//! The protocol is the macOS socket's: one JSON line each way. The request
//! is `{"command":"blur/40"}`; the reply is `{"ok":true,"status":{…}}` or
//! `{"ok":false,"error":"…"}`.
//!
//! The settings window, a process of its own, asks over the same pipe for
//! what its Phone page shows (ADR-037): `{"phone":"panel"}`, or `pair`,
//! `allow`, `deny`, `cancel` or `remove` (with `"index"`), each answered
//! with `{"ok":true,"phone":{…}}`.

use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use focal_core::Source;
use focal_core::remote::{self, Request};
use serde_json::{Value, json};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, HWND, LPARAM, LocalFree, WPARAM};
use windows::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::{GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
    PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW, RegSetValueExW};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

/// A request for the main thread; `lparam` is a `Box<Job>`.
pub const WM_REMOTE: u32 = WM_APP + 2;
/// Quit after the reply has gone; `wparam` is 1 for a URL, 0 for the
/// command line.
pub const WM_REMOTE_QUIT: u32 = WM_APP + 3;

/// How long the controller may take to answer.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(5);

/// What a client asks.
pub enum Ask {
    /// A command, from the command line or a URL.
    Request(Request),
    /// The settings window's Phone page: what to show, or a click there.
    Phone { op: String, index: Option<usize> },
}

/// One request on its way to the controller, and where its answer goes.
pub struct Job {
    pub ask: Ask,
    pub source: Source,
    pub reply: Sender<Result<Value, String>>,
}

/// Hand `job` to the main window. Dropped (so the client hears "busy") if
/// the window is gone.
fn post(main: isize, job: Box<Job>) {
    let ptr = Box::into_raw(job);
    if unsafe { PostMessageW(Some(HWND(main as *mut _)), WM_REMOTE, WPARAM(0), LPARAM(ptr as isize)) }.is_err() {
        drop(unsafe { Box::from_raw(ptr) });
    }
}

/// The job a `WM_REMOTE` message carries.
///
/// # Safety
/// `lparam` must come from a `WM_REMOTE` message posted by `post`, and be
/// taken only once.
pub unsafe fn take(lparam: LPARAM) -> Box<Job> {
    unsafe { Box::from_raw(lparam.0 as *mut Job) }
}

/// Post `job` again: the controller was busy.
pub fn retry(main: HWND, job: Box<Job>) {
    post(main.0 as isize, job);
}

/// Listen for the command line on a thread of its own. `main` receives
/// the requests.
pub fn listen(main: HWND) {
    let name = remote::pipe_name();
    let main = main.0 as isize;
    let spawned = std::thread::Builder::new().name("focal-remote".into()).spawn(move || {
        if let Err(e) = serve_forever(&name, main) {
            log::error!("command line unavailable: {name} ({e})");
        }
    });
    if let Err(e) = spawned {
        log::error!("command line unavailable: {e}");
    }
}

/// One pipe instance at a time, with the next made before the current one
/// is served, so there is no moment when a client finds no pipe.
fn serve_forever(name: &str, main: isize) -> windows::core::Result<()> {
    let access = Access::current_user()?;
    let mut next = create(name, &access, true)?;
    log::info!("listening for the command line on {name}");
    loop {
        // A client that connected before this call shows up as an
        // "already connected" error, which is fine.
        let _ = unsafe { ConnectNamedPipe(next, None) };
        let current = next;
        next = create(name, &access, false)?;
        serve(current, main);
        unsafe {
            let _ = DisconnectNamedPipe(current);
            let _ = CloseHandle(current);
        }
    }
}

fn create(name: &str, access: &Access, first: bool) -> windows::core::Result<HANDLE> {
    let mut mode = PIPE_ACCESS_DUPLEX;
    if first {
        // Fail if someone else already holds the name.
        mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    }
    let handle = unsafe {
        CreateNamedPipeW(
            &HSTRING::from(name),
            mode,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            4096,
            4096,
            0,
            Some(&access.attributes()),
        )
    };
    if handle.is_invalid() { Err(windows::core::Error::from_thread()) } else { Ok(handle) }
}

/// Answer one client: read its request, run it on the main thread, reply.
fn serve(pipe: HANDLE, main: isize) {
    // Borrowed: serve_forever closes the handle.
    let file = std::mem::ManuallyDrop::new(File::from(unsafe { OwnedHandle::from_raw_handle(pipe.0) }));
    let mut line = String::new();
    let reply = match BufReader::new(&*file).read_line(&mut line) {
        Ok(0) => return,
        Ok(_) => answer(&line, main),
        Err(e) => json!({ "ok": false, "error": format!("could not read the request: {e}") }),
    };
    let _ = writeln!(&*file, "{reply}");
    // Wait until the client has read the reply: DisconnectNamedPipe drops
    // what it hasn't read. (File::flush does nothing on Windows.)
    let _ = file.sync_all();
}

fn answer(line: &str, main: isize) -> Value {
    let parsed = serde_json::from_str::<Value>(line).unwrap_or(Value::Null);
    if let Some(op) = parsed.get("phone").and_then(Value::as_str) {
        let index = parsed.get("index").and_then(Value::as_u64).map(|i| i as usize);
        let (tx, rx) = mpsc::channel();
        post(main, Box::new(Job { ask: Ask::Phone { op: op.to_string(), index }, source: Source::Menu, reply: tx }));
        return match rx.recv_timeout(ANSWER_TIMEOUT) {
            Ok(Ok(phone)) => json!({ "ok": true, "phone": phone }),
            Ok(Err(e)) => json!({ "ok": false, "error": e }),
            Err(_) => json!({ "ok": false, "error": "Focal is busy; try again" }),
        };
    }
    let command = parsed.get("command").and_then(Value::as_str).map(str::to_string);
    let Some(command) = command else {
        return json!({ "ok": false, "error": "expected {\"command\": \"…\"}" });
    };
    let request = match remote::parse(&command) {
        Ok(r) => r,
        Err(e) => return json!({ "ok": false, "error": e }),
    };
    // A URL arrives as its own `focal.exe focal://…`, which forwards it here.
    let source = if command.trim_start().to_ascii_lowercase().starts_with("focal:") { Source::Url } else { Source::Cli };
    if request != Request::Status {
        log::info!("{}: {command}", if source == Source::Url { "url" } else { "command line" });
    }
    let (tx, rx) = mpsc::channel();
    post(main, Box::new(Job { ask: Ask::Request(request), source, reply: tx }));
    match rx.recv_timeout(ANSWER_TIMEOUT) {
        Ok(Ok(status)) => json!({ "ok": true, "status": status }),
        Ok(Err(e)) => json!({ "ok": false, "error": e }),
        Err(_) => json!({ "ok": false, "error": "Focal is busy; try again" }),
    }
}

/// The pipe's access list: the current user only (ADR-016).
struct Access {
    descriptor: PSECURITY_DESCRIPTOR,
}

impl Access {
    fn current_user() -> windows::core::Result<Self> {
        let sid = user_sid()?;
        // Protected DACL, full access for this user, nobody else.
        let sddl = HSTRING::from(format!("D:P(A;;GA;;;{sid})"));
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(&sddl, SDDL_REVISION_1, &mut descriptor, None)? };
        Ok(Self { descriptor })
    }

    fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: self.descriptor.0, bInheritHandle: false.into() }
    }
}

impl Drop for Access {
    fn drop(&mut self) {
        unsafe {
            let _ = LocalFree(Some(HLOCAL(self.descriptor.0)));
        }
    }
}

/// The current user's SID, as text (`S-1-5-21-…`).
fn user_sid() -> windows::core::Result<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let mut size = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut size);
        let mut buffer = vec![0u8; size as usize];
        let read = GetTokenInformation(token, TokenUser, Some(buffer.as_mut_ptr().cast()), size, &mut size);
        let _ = CloseHandle(token);
        read?;
        let user = &*(buffer.as_ptr() as *const TOKEN_USER);
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut text)?;
        let sid = text.to_string().map_err(|_| windows::core::Error::from_thread());
        let _ = LocalFree(Some(HLOCAL(text.0.cast())));
        sid
    }
}

/// Make `focal://` URLs open this program (per user, no admin rights).
/// Done at every start, so the path follows the program if it moves.
pub fn register_urls() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let command = format!("\"{}\" \"%1\"", exe.display());
    let set = || -> windows::core::Result<()> {
        set_value(w!("Software\\Classes\\focal"), PCWSTR::null(), "URL:Focal")?;
        set_value(w!("Software\\Classes\\focal"), w!("URL Protocol"), "")?;
        set_value(w!("Software\\Classes\\focal\\shell\\open\\command"), PCWSTR::null(), &command)
    };
    if let Err(e) = set() {
        log::warn!("focal:// URLs unavailable: {e}");
    }
}

fn set_value(path: PCWSTR, name: PCWSTR, value: &str) -> windows::core::Result<()> {
    let mut key = HKEY::default();
    unsafe {
        RegCreateKeyExW(HKEY_CURRENT_USER, path, None, None, REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, None, &mut key, None).ok()?;
        let wide: Vec<u16> = value.encode_utf16().chain([0]).collect();
        let bytes = std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * 2);
        let result = RegSetValueExW(key, name, None, REG_SZ, Some(bytes)).ok();
        let _ = RegCloseKey(key);
        result
    }
}
