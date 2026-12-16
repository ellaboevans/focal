//! Running a shortcut from the Shortcuts app, by name, as Presenter Mode
//! starts and ends (`focal_core::presenter`): `/usr/bin/shortcuts run
//! <name>`, the system's own command line for it (macOS 12 and later).
//!
//! It runs on a thread of its own, so a slow shortcut never holds Focal
//! up, and it never fails loudly: a shortcut that isn't there, one that
//! fails, or a Mac without the command is a line in the log and nothing
//! else. Focal's own switch has already happened by then.

use std::process::{Command, Stdio};

/// The system's command line for the Shortcuts app.
const SHORTCUTS: &str = "/usr/bin/shortcuts";

/// How a run went, for the log.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Ran,
    /// The command ran and said no: its exit code and what it printed.
    Failed(Option<i32>, String),
    /// The command itself could not be started.
    NoCommand(String),
}

/// Run the shortcut called `name`; `when` says why, for the log
/// ("presenting started"). Returns at once.
pub fn run(name: &str, when: &'static str) {
    let name = name.to_string();
    let spawned = std::thread::Builder::new().name("shortcut".into()).spawn(move || report(&name, when, &run_with(SHORTCUTS, &name)));
    if let Err(e) = spawned {
        log::warn!("shortcut: could not start a thread to run it: {e}");
    }
}

/// Run `program run <name>` and wait for it. The name is one argument,
/// never part of a command line, so nothing in it is interpreted.
fn run_with(program: &str, name: &str) -> Outcome {
    let output = Command::new(program).arg("run").arg(name).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).output();
    match output {
        Ok(out) if out.status.success() => Outcome::Ran,
        Ok(out) => Outcome::Failed(out.status.code(), String::from_utf8_lossy(&out.stderr).trim().to_string()),
        Err(e) => Outcome::NoCommand(e.to_string()),
    }
}

fn report(name: &str, when: &str, outcome: &Outcome) {
    match outcome {
        Outcome::Ran => log::info!("shortcut \"{name}\" ran ({when})"),
        Outcome::Failed(code, said) => {
            let code = code.map_or("no exit code".to_string(), |c| format!("exit {c}"));
            let said = if said.is_empty() { "it said nothing" } else { said.as_str() };
            log::warn!("shortcut \"{name}\" did not run ({when}): {said} ({code}). Check its name in the Shortcuts app.");
        }
        Outcome::NoCommand(why) => log::warn!("shortcut \"{name}\" could not be run ({when}): {SHORTCUTS}: {why}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_command_is_an_outcome_not_a_crash() {
        let outcome = run_with("/nonexistent/focal-test/shortcuts", "Anything");
        assert!(matches!(outcome, Outcome::NoCommand(_)), "{outcome:?}");
        report("Anything", "presenting started", &outcome);
    }

    #[test]
    fn a_command_that_says_no_is_reported_with_what_it_said() {
        // `ls` on a file that isn't there: fails, and says why.
        let outcome = run_with("/bin/ls", "/nonexistent/focal-test");
        let Outcome::Failed(code, said) = &outcome else { panic!("{outcome:?}") };
        assert!(code.is_some_and(|c| c != 0) && !said.is_empty(), "{outcome:?}");
        report("Anything", "presenting ended", &outcome);
        // The name is one argument, whatever is in it.
        assert_eq!(run_with("/usr/bin/true", "a name; with $(things) && `more`"), Outcome::Ran);
    }

    /// On this Mac, a shortcut that isn't there: `cargo test -p focal-macos
    /// shortcuts -- --ignored --nocapture`. (It asks the Shortcuts app, so
    /// it isn't run with the others.)
    #[test]
    #[ignore]
    fn a_shortcut_that_isnt_there_fails_quietly() {
        let outcome = run_with(SHORTCUTS, "focal-test-no-such-shortcut-7f3a");
        println!("{outcome:?}");
        assert!(matches!(outcome, Outcome::Failed(..)), "{outcome:?}");
    }
}
