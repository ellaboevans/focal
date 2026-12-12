//! The Phone page (ADR-037). The running Focal listens for phones and
//! keeps the paired ones, so this page asks it, over the command line's
//! pipe, what to show (`{"phone":"panel"}`), about once a second while the
//! page is open, and passes on its clicks. The firewall rule is added and
//! removed by `focal.exe --firewall add|remove`, run with Windows'
//! administrator prompt.

use std::cell::{Cell, RefCell};
use std::io::{BufRead, BufReader, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use slint::{ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED};
use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{HSTRING, PCWSTR, w};

use super::{PhoneDevice, SettingsWindow, shell_open};

/// How often the open page asks again: a phone's request to pair, a
/// pairing code running out and phones used show up this soon.
const REFRESH: Duration = Duration::from_secs(1);
/// How long to wait for the pipe while Focal answers someone else.
const PIPE_WAIT: Duration = Duration::from_secs(3);
const PAGE: i32 = 7;

thread_local! {
    static TIMER: slint::Timer = slint::Timer::default();
    /// The QR code on show, and the address it is for.
    static QR: RefCell<Option<(String, Image)>> = const { RefCell::new(None) };
    /// The code on show opens the PC's address, not its `.local` name.
    static BY_ADDRESS: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn connect(ui: &SettingsWindow) {
    let asking = Arc::new(AtomicBool::new(false));

    let weak = ui.as_weak();
    let busy = asking.clone();
    ui.on_phone_shown(move || ask(&weak, &busy, "panel", 0));

    let weak = ui.as_weak();
    let busy = asking.clone();
    ui.on_phone(move |op, index| ask(&weak, &busy, op.as_str(), index.max(0) as usize));

    let weak = ui.as_weak();
    let busy = asking.clone();
    ui.on_phone_firewall(move |what| {
        let Some(ui) = weak.upgrade() else { return };
        ui.set_phone_busy(true);
        let (weak, busy, what) = (weak.clone(), busy.clone(), what.to_string());
        std::thread::spawn(move || {
            match firewall(&what) {
                Ok(()) => log::info!("phone: the firewall rule was {}", if what == "add" { "added" } else { "removed" }),
                Err(e) => log::warn!("phone: firewall {what}: {e}"),
            }
            let weak2 = weak.clone();
            let _ = weak.upgrade_in_event_loop(move |ui| {
                ui.set_phone_busy(false);
                ask(&weak2, &busy, "panel", 0);
            });
        });
    });

    let weak = ui.as_weak();
    let busy = asking.clone();
    ui.on_phone_switch(move || {
        BY_ADDRESS.with(|b| b.set(!b.get()));
        ask(&weak, &busy, "panel", 0);
    });

    ui.on_open_network_settings(|| shell_open("ms-settings:network-status"));

    TIMER.with(|t| {
        let weak = ui.as_weak();
        t.start(slint::TimerMode::Repeated, REFRESH, move || {
            if let Some(ui) = weak.upgrade()
                && ui.get_page() == PAGE
            {
                ask(&weak, &asking, "panel", 0);
            }
        });
    });
}

/// Ask the running Focal on another thread, then show its answer. One
/// question at a time: a poll while one is out is skipped.
fn ask(weak: &slint::Weak<SettingsWindow>, busy: &Arc<AtomicBool>, op: &str, index: usize) {
    if op == "panel" && busy.swap(true, Ordering::AcqRel) {
        return;
    }
    busy.store(true, Ordering::Release);
    let (weak, busy, op) = (weak.clone(), busy.clone(), op.to_string());
    std::thread::spawn(move || {
        let answer = request(&op, index);
        busy.store(false, Ordering::Release);
        let _ = weak.upgrade_in_event_loop(move |ui| show(&ui, answer));
    });
}

/// One request over the pipe; the page's state, or why there is none.
fn request(op: &str, index: usize) -> Result<Value, String> {
    const ERROR_PIPE_BUSY: i32 = 231;
    let started = std::time::Instant::now();
    let pipe = loop {
        match std::fs::OpenOptions::new().read(true).write(true).open(focal_core::remote::pipe_name()) {
            Ok(pipe) => break pipe,
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && started.elapsed() < PIPE_WAIT => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => return Err("Focal isn't running, so a phone can't reach it. Start Focal, then come back here.".into()),
        }
    };
    let mut out = &pipe;
    writeln!(out, "{}", json!({ "phone": op, "index": index })).map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(&pipe).read_line(&mut line).map_err(|e| e.to_string())?;
    let reply: Value = serde_json::from_str(&line).map_err(|_| "The running Focal is a different version: quit it and start it again.".to_string())?;
    if reply["ok"] == Value::Bool(true) && reply["phone"].is_object() {
        Ok(reply["phone"].clone())
    } else {
        Err(reply["error"].as_str().unwrap_or("The running Focal is a different version: quit it and start it again.").to_string())
    }
}

/// Show the page's state, or why it can't be had.
fn show(ui: &SettingsWindow, answer: Result<Value, String>) {
    let p = match answer {
        Ok(p) => p,
        Err(e) => {
            ui.set_phone_listening(false);
            ui.set_phone_problem(e.into());
            ui.set_phone_fix("".into());
            ui.set_phone_rule_left(false);
            return;
        }
    };
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    ui.set_phone_listening(p["listening"].as_bool().unwrap_or(false));
    ui.set_phone_rule_left(p["rule"].as_bool().unwrap_or(false));
    let (problem, fix) = problem(&p);
    ui.set_phone_problem(problem.into());
    ui.set_phone_fix(fix.into());

    let pairing = &p["pairing"];
    if let Some(name_url) = pairing["url"].as_str() {
        // Some browsers can't look up `.local` names: the page can show
        // a code for the address instead.
        let address_url = pairing["address_url"].as_str();
        let by_address = address_url.is_some() && BY_ADDRESS.with(Cell::get);
        let url = if by_address { address_url.unwrap_or(name_url) } else { name_url };
        ui.set_phone_pairing(1);
        ui.set_phone_qr(qr(url));
        let place = url.trim_start_matches("http://").split('/').next().unwrap_or_default();
        let (more, other) = match (address_url.is_some(), by_address) {
            (true, false) => (" If the page doesn't open, choose Use Address.", "Use Address"),
            (true, true) => (" If this PC's address changes, the phone has to pair again.", "Use Name"),
            _ => ("", ""),
        };
        ui.set_phone_qr_text(format!("Scan this with your phone's camera. It works once, for 5 minutes, and opens {place}.{more}").into());
        ui.set_phone_other(other.into());
    } else if pairing["code"].is_string() {
        ui.set_phone_pairing(2);
        ui.set_phone_asking(format!("“{}” wants to control Focal", text(&pairing["name"])).into());
        let code = text(&pairing["code"]);
        ui.set_phone_code(code.chars().map(String::from).collect::<Vec<_>>().join(" ").into());
    } else {
        ui.set_phone_pairing(0);
    }
    // Each new code starts with the name.
    if pairing["url"].is_null() {
        BY_ADDRESS.with(|b| b.set(false));
    }

    let devices: Vec<PhoneDevice> = p["devices"]
        .as_array()
        .map(|list| list.iter().map(|d| PhoneDevice { name: text(&d["name"]).into(), used: text(&d["used"]).into() }).collect())
        .unwrap_or_default();
    ui.set_phone_devices(ModelRc::new(VecModel::from(devices)));
}

/// What stands between a phone and Focal, in words, and the button that
/// helps ("rule", "network" or none).
fn problem(p: &Value) -> (String, &'static str) {
    if !p["on"].as_bool().unwrap_or(false) {
        return (String::new(), "");
    }
    if let Some(e) = p["error"].as_str() {
        return (e.to_string(), "");
    }
    let network = p["problem"]["network"].as_str().filter(|n| !n.is_empty()).map_or("This network".into(), |n| format!("“{n}”"));
    match p["problem"]["kind"].as_str() {
        Some("rule") => (
            "Windows Firewall needs to let phones on this network reach Focal. Windows asks for an administrator's permission, once.".into(),
            "rule",
        ),
        Some("public") => (
            format!("{network} is a public network, where Windows keeps Focal closed to phones. If it's your home or office Wi-Fi, set it to Private in network settings."),
            "network",
        ),
        Some("domain") => (format!("{network} is a work network, where Windows keeps Focal closed to phones. Ask whoever looks after this PC."), ""),
        Some("policy") => (
            "Your organisation manages this PC's firewall, which may keep phones from reaching Focal. If yours can't connect, ask whoever looks after this PC.".into(),
            "",
        ),
        _ if !p["listening"].as_bool().unwrap_or(false) => ("Starting…".into(), ""),
        _ => (String::new(), ""),
    }
}

/// The QR code for `url`, black on white with its quiet zone, kept while
/// the same code is on show.
fn qr(url: &str) -> Image {
    QR.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some((shown, image)) = cache.as_ref()
            && shown == url
        {
            return image.clone();
        }
        let image = draw_qr(url);
        *cache = Some((url.to_string(), image.clone()));
        image
    })
}

fn draw_qr(url: &str) -> Image {
    const QUIET: usize = 4;
    const SCALE: usize = 8;
    let Some((width, dark)) = focal_core::phone::qr_modules(url) else { return Image::default() };
    let side = (width + 2 * QUIET) * SCALE;
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(side as u32, side as u32);
    let pixels = buffer.make_mut_slice();
    for y in 0..side {
        for x in 0..side {
            let (mx, my) = ((x / SCALE).wrapping_sub(QUIET), (y / SCALE).wrapping_sub(QUIET));
            let on = mx < width && my < width && dark[my * width + mx];
            let v = if on { 0 } else { 255 };
            pixels[y * side + x] = Rgba8Pixel { r: v, g: v, b: v, a: 255 };
        }
    }
    Image::from_rgba8(buffer)
}

/// Run `focal.exe --firewall add|remove` with Windows' administrator
/// prompt and wait for it.
fn firewall(what: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let file = HSTRING::from(exe.as_os_str());
    let args = HSTRING::from(format!("--firewall {what}"));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    if let Err(e) = unsafe { ShellExecuteExW(&mut info) } {
        return Err(if e.code() == ERROR_CANCELLED.to_hresult() { "cancelled at the prompt".into() } else { e.to_string() });
    }
    if info.hProcess.is_invalid() {
        return Err("no process".into());
    }
    let mut code = 1u32;
    unsafe {
        WaitForSingleObject(info.hProcess, INFINITE);
        let _ = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
    }
    if code == 0 { Ok(()) } else { Err(format!("exited with {code}")) }
}
