//! Compile the UI with the platform's look: Cupertino on macOS, Fluent on
//! Windows (ADR-019, spike S9).
fn main() {
    let style = match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => "cupertino",
        _ => "fluent",
    };
    let config = slint_build::CompilerConfiguration::new().with_style(style.into());
    slint_build::compile_with_config("ui/settings.slint", config).expect("compile ui/settings.slint");
}
