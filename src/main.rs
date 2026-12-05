//! Focal: blur everything but the window in use. This binary picks the
//! platform adapter; all behaviour lives in `focal-core`.

mod logger;

use std::fs::{File, TryLockError};

fn main() {
    if std::env::args().any(|a| a == "--version") {
        println!("focal {}", env!("CARGO_PKG_VERSION"));
        return;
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

#[cfg(not(target_os = "macos"))]
fn run() {
    log::error!("the Windows adapter is not built yet (roadmap Phase 2)");
}
