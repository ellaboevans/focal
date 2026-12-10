<!-- Thanks for contributing to Focal! The contributing guide covers the project's principles and how to test: https://github.com/ellaboevans/focal/blob/main/CONTRIBUTING.md -->

## What and why

<!-- What does this change, and why? Link the issue it closes, if there is one. -->

Closes #

## Platforms

- [ ] Mac
- [ ] Windows
- [ ] Shared core only (`crates/core`)
- [ ] Site or docs only

## How I tested it

<!-- Which manual scenarios you ran, and on what: macOS or Windows version, computer, displays. -->

## Screenshots or recording

<!-- For anything you can see: the blur, the panel, Settings, the menu or the site. Delete this section if nothing visible changed. -->

## Checklist

- [ ] `cargo clippy --workspace --all-targets -- -D warnings` is clean
- [ ] `cargo test --workspace` passes
- [ ] Behaviour lives in `crates/core` where it can; the platform crates only observe and draw
- [ ] No new permission, and no network use beyond the update check
- [ ] New options have a control in Settings, not only in `settings.toml`
- [ ] New UI works with VoiceOver or Narrator, and honours Reduce Motion and Reduce Transparency
- [ ] Docs, README or an ADR updated if behaviour or a decision changed
