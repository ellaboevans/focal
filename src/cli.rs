//! The `focal` command line (ADR-016): sends one command to the running
//! Focal over its socket and prints the answer. See `focal help`.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use focal_core::remote::{self, HELP};
use serde_json::{Value, json};

/// How long to wait for Focal to answer.
const TIMEOUT: Duration = Duration::from_secs(5);

/// Run the command in `args`; returns the exit code.
pub fn run(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("help" | "--help" | "-h") => {
            print!("{HELP}");
            return 0;
        }
        Some("get") => return get(&args[1..]),
        _ => {}
    }
    // `focal blur 40`, `focal blur/40` and `focal focal://blur/40` all work.
    let command = args.join("/");
    let quiet_ok = match remote::parse(&command) {
        Ok(request) => request != remote::Request::Status,
        Err(e) => return fail(&e, 2),
    };
    match send(&command) {
        Ok(status) => {
            if !quiet_ok {
                println!("{}", serde_json::to_string_pretty(&status).unwrap_or_default());
            }
            0
        }
        Err(e) => fail(&e, 1),
    }
}

/// `focal get effect.blur`: one value from the status, unquoted if text.
fn get(keys: &[String]) -> i32 {
    let [key] = keys else {
        return fail("usage: focal get <key>, e.g. focal get effect.blur", 2);
    };
    let status = match send("status") {
        Ok(s) => s,
        Err(e) => return fail(&e, 1),
    };
    let pointer = format!("/{}", key.replace('.', "/"));
    match status.pointer(&pointer) {
        Some(Value::String(s)) => println!("{s}"),
        Some(v) => println!("{v}"),
        None => return fail(&format!("no \"{key}\" in the status; see focal status"), 2),
    }
    0
}

/// Send `command` and return the state Focal reports afterwards.
fn send(command: &str) -> Result<Value, String> {
    let path = remote::socket_path();
    let stream = UnixStream::connect(&path).map_err(|_| format!("Focal is not running; start it with: {}", focal_core::platform::START_HINT))?;
    stream.set_read_timeout(Some(TIMEOUT)).map_err(|e| e.to_string())?;
    let mut out = &stream;
    writeln!(out, "{}", json!({ "command": command })).map_err(|e| format!("could not send the command: {e}"))?;
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line).map_err(|e| format!("no answer from Focal: {e}"))?;
    let reply: Value = serde_json::from_str(&line).map_err(|_| "Focal sent an answer this version cannot read".to_string())?;
    if reply["ok"] == Value::Bool(true) {
        Ok(reply["status"].clone())
    } else {
        Err(reply["error"].as_str().unwrap_or("Focal could not do that").to_string())
    }
}

fn fail(message: &str, code: i32) -> i32 {
    eprintln!("focal: {message}");
    code
}
