# S9 (b): Settings as a separate Slint process

A mock Focal Settings window (Look and Gestures tabs) used by `spikes/menubar-shell` to measure option (b). The results are in [../menubar-shell/RESULT.md](../menubar-shell/RESULT.md).

    cargo build --release                           # default (Fluent-like) style
    SLINT_STYLE=cupertino cargo build --release     # macOS-like style (touch src/main.rs first)
    target/release/settings-slint [--close-after <seconds>]
    SLINT_BACKEND=winit-software target/release/settings-slint   # software renderer

It prints `ready <ms>` once the window is up and `values …` on exit.
