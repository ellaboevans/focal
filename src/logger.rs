//! Local-only logging (ADR-031): stderr plus one file that is restarted
//! when it passes 1 MB. Level from `FOCAL_LOG` (error, warn, info, debug,
//! trace; default info).

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_BYTES: u64 = 1024 * 1024;

struct Logger {
    level: log::LevelFilter,
    file: Option<Mutex<File>>,
}

impl log::Log for Logger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= self.level && metadata.target().starts_with("focal")
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        let line = format!("{secs:.3} {:5} {}: {}\n", record.level(), record.target(), record.args());
        eprint!("{line}");
        if let Some(f) = &self.file
            && let Ok(mut f) = f.lock()
        {
            let _ = f.write_all(line.as_bytes());
        }
    }

    fn flush(&self) {}
}

/// `~/Library/Logs/Focal` on macOS, `%LOCALAPPDATA%\Focal` on Windows
/// (where HOME is usually unset), `$XDG_STATE_HOME/focal`
/// (`~/.local/state/focal`) on Linux: the XDG spec's place for logs.
pub fn log_path() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
    if cfg!(windows) {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or(home);
        local.join("Focal").join("focal.log")
    } else if cfg!(target_os = "macos") {
        home.join("Library/Logs/Focal/focal.log")
    } else {
        focal_core::platform::xdg_dir("XDG_STATE_HOME", ".local/state").join("focal/focal.log")
    }
}

fn open(path: &Path) -> Option<File> {
    std::fs::create_dir_all(path.parent()?).ok()?;
    let restart = std::fs::metadata(path).is_ok_and(|m| m.len() > MAX_BYTES);
    OpenOptions::new().create(true).append(!restart).write(true).truncate(restart).open(path).ok()
}

pub fn init() {
    let level = std::env::var("FOCAL_LOG").ok().and_then(|v| v.parse().ok()).unwrap_or(log::LevelFilter::Info);
    let file = open(&log_path()).map(Mutex::new);
    let _ = log::set_logger(Box::leak(Box::new(Logger { level, file })));
    log::set_max_level(level);
}
