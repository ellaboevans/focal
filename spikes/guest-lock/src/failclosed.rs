//! Q6: if Focal dies during a lock, does a small helper get the Mac to the
//! system lock screen?
//!
//! The parent holds the write end of a pipe; the helper reads the other
//! end. A clean end of the lock writes one byte first. The pipe closing
//! with no byte means the parent died (kill -9, a crash, Force Quit), and
//! the helper locks the Mac. No polling, no pid reuse to worry about.

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const CLEAN_END: u8 = b'k';

pub fn run(args: &[String]) {
    let action = args.first().map(String::as_str).unwrap_or("dry");
    if !["dry", "displaysleep", "sac"].contains(&action) {
        eprintln!("usage: guest-lock failclosed dry|displaysleep|sac [--self-kill|--clean]");
        std::process::exit(2);
    }
    let exe = std::env::current_exe().expect("own path");
    let mut helper = Command::new(exe).args(["helper", action]).stdin(Stdio::piped()).spawn().expect("start the helper");
    let mut pipe = helper.stdin.take().expect("pipe to the helper");
    let pid = std::process::id();
    println!("parent {pid}: the lock is \"on\"; helper {} is watching (action: {action})", helper.id());
    match args.get(1).map(String::as_str) {
        Some("--self-kill") => {
            std::thread::sleep(Duration::from_secs(2));
            println!("parent {pid}: killing myself with SIGKILL");
            unsafe { libc::kill(pid as i32, libc::SIGKILL) };
        }
        Some("--clean") => {
            std::thread::sleep(Duration::from_secs(2));
            pipe.write_all(&[CLEAN_END]).expect("tell the helper");
            drop(pipe);
            println!("parent {pid}: lock ended normally");
            let _ = helper.wait();
        }
        _ => {
            println!("parent {pid}: end me within 30s to test: kill -9 {pid}, or Force Quit from Activity Monitor");
            std::thread::sleep(Duration::from_secs(30));
            pipe.write_all(&[CLEAN_END]).expect("tell the helper");
            drop(pipe);
            println!("parent {pid}: nobody killed me; lock ended normally");
            let _ = helper.wait();
        }
    }
}

pub fn helper(args: &[String]) {
    // Our own session: a Ctrl-C or a kill aimed at the parent's process
    // group must not take the helper with it.
    unsafe { libc::setsid() };
    let action = args.first().map(String::as_str).unwrap_or("dry");
    let mut byte = [0u8; 1];
    let read = std::io::stdin().read(&mut byte).unwrap_or(0);
    let noticed = Instant::now();
    if read == 1 && byte[0] == CLEAN_END {
        println!("helper: the lock ended normally; nothing to do");
        return;
    }
    println!("helper: the parent died during a lock");
    println!("helper: {}", screen_lock_setting());
    let result = match action {
        "displaysleep" => Command::new("/usr/bin/pmset").arg("displaysleepnow").status().map(|s| format!("pmset displaysleepnow: {s}")).unwrap_or_else(|e| e.to_string()),
        "sac" => lock_screen_private(),
        _ => "dry run: would lock the Mac here".to_string(),
    };
    println!("helper: {result} ({} ms after the parent died)", noticed.elapsed().as_millis());
}

/// Whether sleeping the display would ask for the password: "require
/// password immediately" has to be on for `displaysleep` to be a lock.
fn screen_lock_setting() -> String {
    match Command::new("/usr/sbin/sysadminctl").args(["-screenLock", "status"]).output() {
        Ok(o) => {
            let text = [o.stdout, o.stderr].concat();
            let text = String::from_utf8_lossy(&text);
            // The line is prefixed with a date and the process name.
            text.lines().last().and_then(|l| l.split("] ").last()).unwrap_or("screen lock setting unknown").trim().to_string()
        }
        Err(e) => format!("screen lock setting unknown: {e}"),
    }
}

/// The private call that locks at once whatever the setting
/// (`SACLockScreenImmediate` in login.framework). Private: for the spike
/// to measure only; the ADR decides whether Focal may use it.
fn lock_screen_private() -> String {
    let path = c"/System/Library/PrivateFrameworks/login.framework/Versions/Current/login";
    unsafe {
        let lib = libc::dlopen(path.as_ptr(), libc::RTLD_LAZY);
        if lib.is_null() {
            return "sac: login.framework did not load".into();
        }
        let sym = libc::dlsym(lib, c"SACLockScreenImmediate".as_ptr());
        if sym.is_null() {
            return "sac: SACLockScreenImmediate not found".into();
        }
        let lock: unsafe extern "C" fn() -> i32 = std::mem::transmute(sym);
        format!("SACLockScreenImmediate returned {}", lock())
    }
}
