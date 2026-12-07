//! Focal: blur everything but the window in use. This binary picks the
//! platform adapter; all behaviour lives in `focal-core`.
// No console window on Windows: Focal lives in the tray.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(unix)]
mod cli;
mod logger;

use std::fs::{File, TryLockError};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        println!("focal {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    // With a command, this is the command line talking to the running Focal.
    if !args.is_empty() {
        #[cfg(unix)]
        std::process::exit(cli::run(&args));
        #[cfg(not(unix))]
        {
            eprintln!("focal: the command line is not built for Windows yet (roadmap Phase 2)");
            std::process::exit(1);
        }
    }
    logger::init();
    let _lock = match single_instance() {
        Ok(lock) => lock,
        Err(msg) => {
            log::error!("{msg}");
            std::process::exit(1);
        }
    };
    run();
}

/// One Focal per user: a second copy would stack a second set of overlays.
fn single_instance() -> Result<File, String> {
    let path = logger::log_path().with_file_name("focal.lock");
    let file = File::create(&path).map_err(|e| format!("cannot create {}: {e}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err("Focal is already running".into()),
        Err(TryLockError::Error(e)) => Err(format!("cannot lock {}: {e}", path.display())),
    }
}

#[cfg(target_os = "macos")]
fn run() {
    focal_macos::run();
}

#[cfg(windows)]
fn run() {
    focal_windows::run();
}

#[cfg(not(any(target_os = "macos", windows)))]
fn run() {
    log::error!("Focal runs on macOS and Windows only");
}
