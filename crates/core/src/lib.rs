//! Focal's platform-neutral core: the state machine, rules engine, render
//! planner, gesture detection, settings and command bus. Nothing in here
//! touches an OS API; the platform adapters feed it events and draw what it
//! plans. See docs/08-architecture.md and docs/adr/ADR-001.
