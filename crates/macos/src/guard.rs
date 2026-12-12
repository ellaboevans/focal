//! Failing closed (ADR-038): if Focal stops during a guest lock (a crash,
//! `kill -9`, Force Quit), the Mac goes to the system's lock screen, so
//! the guest ends up where the owner's password is needed.
//!
//! A helper does it: this same program, started with [`ARG`] when a lock
//! starts, holding the read end of a pipe. Focal writes a line per app
//! the watchdog hides (`h <pid>`), and `end` when the lock ends normally.
//! The pipe closing without `end` means Focal died: the helper locks the
//! Mac, then shows the hidden apps again, so they are there when the
//! owner signs back in. No polling, and no process ID to be reused
//! (spike S11: noticed in 30 to 80 ms).
//!
//! The call that locks at once, `SACLockScreenImmediate`, is private.
//! Sleeping the display is no substitute: it is a lock only when "require
//! password immediately" is on (S11). So the call is looked up by name
//! when the helper starts, never linked: if a macOS release drops it, the
//! helper says so and leaves, and a lock then simply ends if Focal stops.
//! Only the helper loads the private framework; Focal itself never does.

use std::ffi::CStr;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};

/// The argument that makes `focal` the helper. Not for people: it is not
/// in the help.
pub const ARG: &str = "--lock-guard";

/// The line Focal writes when a lock ends normally.
const CLEAN_END: &str = "end";
/// The start of the line Focal writes for each app it hides.
const HIDDEN: &str = "h ";
/// The helper's exit code when this macOS has no call to lock the screen.
const UNAVAILABLE: i32 = 3;

const FRAMEWORK: &CStr = c"/System/Library/PrivateFrameworks/login.framework/Versions/Current/login";
const SYMBOL: &CStr = c"SACLockScreenImmediate";

/// What the helper is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Watching,
    /// This macOS has no call to lock the screen: the helper left.
    Unavailable,
    /// The helper is gone for another reason (it was killed).
    Gone,
}

/// The helper, while a lock is on.
pub struct Guard {
    child: Child,
    pipe: Option<ChildStdin>,
}

impl Guard {
    pub fn start() -> std::io::Result<Self> {
        let exe = std::env::current_exe()?;
        let mut child = Command::new(exe).arg(ARG).stdin(Stdio::piped()).stdout(Stdio::null()).spawn()?;
        let pipe = child.stdin.take();
        Ok(Self { child, pipe })
    }

    pub fn state(&mut self) -> State {
        match self.child.try_wait() {
            Ok(None) => State::Watching,
            Ok(Some(status)) if status.code() == Some(UNAVAILABLE) => State::Unavailable,
            _ => State::Gone,
        }
    }

    /// The watchdog hid app `pid`: if Focal dies, the helper shows it
    /// again after locking the Mac.
    pub fn hid(&mut self, pid: i32) {
        if let Some(pipe) = &mut self.pipe {
            // A full pipe would block Focal; 4 KB of lines never fills.
            let _ = writeln!(pipe, "{HIDDEN}{pid}");
        }
    }

    /// The lock ended normally: tell the helper. It is reaped on another
    /// thread, so a helper that hangs (stopped in a debugger) can't hang
    /// Focal with it.
    pub fn end(mut self) {
        if let Some(mut pipe) = self.pipe.take() {
            // If this fails the helper is gone already, or it locks the
            // Mac: the safe side.
            let _ = writeln!(pipe, "{CLEAN_END}");
        }
        let mut child = self.child;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

/// Read Focal's lines until the pipe closes or the lock ends. `Some`:
/// Focal died during the lock, and these are the apps it had hidden.
fn focal_died(pipe: impl Read) -> Option<Vec<i32>> {
    let mut hidden = Vec::new();
    for line in BufReader::new(pipe).lines() {
        // An unreadable pipe: Focal is gone.
        let Ok(line) = line else { return Some(hidden) };
        let line = line.trim();
        if line == CLEAN_END {
            return None;
        }
        if let Some(pid) = line.strip_prefix(HIDDEN).and_then(|p| p.trim().parse::<i32>().ok())
            && pid > 0
            && !hidden.contains(&pid)
        {
            hidden.push(pid);
        }
    }
    // Closed with no clean end.
    Some(hidden)
}

/// Show the apps the watchdog hid. After the Mac is locked: they are
/// there when the owner signs back in.
fn unhide(pids: &[i32]) {
    for &pid in pids {
        if let Some(app) = objc2_app_kit::NSRunningApplication::runningApplicationWithProcessIdentifier(pid) {
            app.unhide();
        }
    }
}

/// The system's "lock the screen now", if this macOS still has it.
fn screen_lock() -> Option<unsafe extern "C" fn() -> i32> {
    unsafe {
        let framework = libc::dlopen(FRAMEWORK.as_ptr(), libc::RTLD_LAZY);
        if framework.is_null() {
            return None;
        }
        let symbol = libc::dlsym(framework, SYMBOL.as_ptr());
        (!symbol.is_null()).then(|| std::mem::transmute::<*mut libc::c_void, unsafe extern "C" fn() -> i32>(symbol))
    }
}

/// The helper's whole life. Never returns.
pub fn run() -> ! {
    // A session of its own: a Ctrl-C or a kill aimed at Focal's process
    // group must not take the helper with it. It has Focal's name, so
    // `pkill focal` reaches it too: it ignores the polite signals, and
    // ends only when the pipe says so or closes. (SIGKILL can't be
    // ignored; that is a stated limit.)
    unsafe {
        libc::setsid();
        for signal in [libc::SIGTERM, libc::SIGHUP, libc::SIGINT, libc::SIGQUIT] {
            libc::signal(signal, libc::SIG_IGN);
        }
    }
    // Looked up now, not when Focal dies: nothing slow or missing then.
    let Some(lock) = screen_lock() else {
        let _ = writeln!(std::io::stderr(), "focal: this macOS has no call to lock the screen; a guest lock will end if Focal stops");
        std::process::exit(UNAVAILABLE);
    };
    if let Some(hidden) = focal_died(std::io::stdin().lock()) {
        let status = unsafe { lock() };
        unhide(&hidden);
        // After the lock, and never a panic if nobody is listening.
        let _ = writeln!(std::io::stderr(), "focal: stopped during a guest lock; locked the Mac (status {status})");
    }
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pipe that fails in the given way, then is closed.
    struct Failing(Option<std::io::ErrorKind>);

    impl Read for Failing {
        fn read(&mut self, _buf: &mut [u8]) -> std::io::Result<usize> {
            match self.0.take() {
                Some(kind) => Err(kind.into()),
                None => Ok(0),
            }
        }
    }

    #[test]
    fn only_a_clean_end_stands_the_helper_down() {
        assert_eq!(focal_died(&b"end\n"[..]), None, "the lock ended normally");
        assert_eq!(focal_died(&b"h 12\nh 34\nend\n"[..]), None, "apps were hidden, then the lock ended");
        assert_eq!(focal_died(&b""[..]), Some(vec![]), "the pipe closed: Focal died");
        assert_eq!(focal_died(&b"h 12\nh 34\nh 12\n"[..]), Some(vec![12, 34]), "died: show these again, once each");
        assert_eq!(focal_died(&b"h 12\nen"[..]), Some(vec![12]), "died halfway through writing the end");
        assert_eq!(focal_died(&b"h -1\nh x\nhello\n"[..]), Some(vec![]), "nonsense is ignored");
        assert_eq!(focal_died(Failing(Some(std::io::ErrorKind::BrokenPipe))), Some(vec![]));
        assert_eq!(focal_died(Failing(None)), Some(vec![]));
    }

    /// Not part of the suite: it fails on the day a macOS release drops
    /// the call, and Focal is built for that day. Run it to see whether
    /// this Mac still has it: `cargo test -p focal-macos -- --ignored`.
    #[test]
    #[ignore]
    fn this_macos_can_lock_the_screen() {
        assert!(screen_lock().is_some());
    }
}
