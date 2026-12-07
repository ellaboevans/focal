//! The command line as a console program, for Windows: `focal.exe` is a
//! windowed program, so a terminal neither waits for it nor gets its exit
//! code. The installer ships this as `focal.com`, which a terminal picks
//! over `focal.exe` for `focal …`. Elsewhere `focal` itself is the command
//! line, and this is the same thing.

#[path = "../cli.rs"]
mod cli;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("focal: no command; see focal help. To start Focal, run focal.exe");
        std::process::exit(2);
    }
    std::process::exit(cli::run(&args));
}
