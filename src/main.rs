//! Focal: blur everything but the window in use. This binary picks the
//! platform adapter; all behaviour lives in `focal-core`.
// No console window on Windows: Focal lives in the tray.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod cli;
mod logger;

use std::fs::{File, TryLockError};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        println!("focal {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    // The helper that locks the Mac if Focal stops during a guest lock
    // (ADR-038). Focal starts it; it is not a command.
    #[cfg(target_os = "macos")]
    if args.len() == 1 && args[0] == focal_macos::LOCK_GUARD_ARG {
        focal_macos::lock_guard();
    }
    #[cfg(windows)]
    // `--settings looks` opens it on the Saved looks page.
    if (1..=2).contains(&args.len()) && args[0] == "--settings" {
        logger::init();
        focal_windows::settings(args.get(1).map(String::as_str));
        return;
    }
    // Run with administrator rights by the Phone page (ADR-037).
    #[cfg(windows)]
    if args.len() == 2 && args[0] == "--firewall" {
        logger::init();
        std::process::exit(focal_windows::firewall(&args[1]));
    }
    // A `focal://` URL that should start Focal: on Windows and Linux each
    // URL starts `focal` with it (Linux through xdg-open), and a running
    // Focal takes it over the pipe or socket instead (macOS hands URLs to
    // the running app itself).
    let mut url = None;
    // With a command, this is the command line talking to the running Focal.
    if !args.is_empty() {
        #[cfg(windows)]
        focal_windows::attach_console();
        let is_url = args.len() == 1 && args[0].to_ascii_lowercase().starts_with("focal:");
        let starts_focal = !cfg!(target_os = "macos") && is_url && !cli::is_running();
        if !starts_focal {
            std::process::exit(cli::run(&args));
        }
        url = args.into_iter().next();
    }
    logger::init();
    let _lock = match single_instance() {
        Ok(lock) => lock,
        Err(msg) => {
            log::error!("{msg}");
            std::process::exit(1);
        }
    };
    run(url);
}

/// One Focal per user: a second copy would stack a second set of overlays.
fn single_instance() -> Result<File, String> {
    let path = lock_path();
    let file = File::create(&path).map_err(|e| format!("cannot create {}: {e}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err("Focal is already running".into()),
        Err(TryLockError::Error(e)) => Err(format!("cannot lock {}: {e}", path.display())),
    }
}

/// The lock beside the log; on Linux in `$XDG_RUNTIME_DIR`, the XDG spec's
/// place for it, unless that is unset.
fn lock_path() -> std::path::PathBuf {
    #[cfg(not(any(target_os = "macos", windows)))]
    if let Some(dir) = focal_core::platform::xdg_runtime_dir() {
        return dir.join("focal.lock");
    }
    logger::log_path().with_file_name("focal.lock")
}

#[cfg(target_os = "macos")]
fn run(_url: Option<String>) {
    focal_macos::run();
}

#[cfg(windows)]
fn run(url: Option<String>) {
    focal_windows::run(url);
}

#[cfg(not(any(target_os = "macos", windows)))]
fn run(_url: Option<String>) {
    log::error!("Focal runs on macOS and Windows only");
}
