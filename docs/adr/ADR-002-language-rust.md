# ADR-002: Rust for the core and both platform adapters

- **Status**: Accepted (Rust + objc2 proven on macOS in Phase 0; windows-rs to be confirmed in S5–S7)
- **Date**: 2026-12-05

## Context
ADR-001 needs a shared core. The developer's current repository is a Rust workspace (core and widgets crates), so Rust is already familiar. macOS APIs are reachable through maintained Objective-C bindings (the objc2 family, including AppKit, QuartzCore and CoreGraphics crates). Windows APIs are reachable through Microsoft's official windows-rs projections (Win32, DWM, DirectComposition, Direct3D, Windows.Graphics.Capture).

## Options considered
1. **Rust everywhere.** Pros: one language; the core needs no FFI; strong typing for state machines; small binaries; no GC pauses; good cross-compilation story. Cons: AppKit through objc2 is more verbose than Swift; some private-API tweaks (ADR-004) are easier to prototype in Swift or Objective-C.
2. **Swift (Mac) + C# (Windows), core duplicated.** Pros: idiomatic UI. Cons: duplication (rejected in ADR-001).
3. **Rust core + Swift shell (Mac) + C#/C++ shell (Win) over FFI.** Pros: idiomatic shells. Cons: three languages, FFI boundary, two build systems, more effort for a personal project.
4. **C++ everywhere.** Pros: direct API access on both. Cons: more memory-safety risk in long-running hook and callback code; less pleasant to work in.

## Decision
Option 1: Rust for everything, organised as a workspace: core, macOS adapter, Windows adapter, CLI, settings UI. **Escape hatch**: if a specific macOS private-material tweak is impractical through objc2, allow one small Objective-C source file compiled through the build script, kept behind the advanced-effects feature flag.

## Consequences
- AppKit and Win32 code needs careful main-thread discipline. All UI and window calls go to the main thread; the core runs on its own thread and sends render plans over a channel.
- Unsafe FFI blocks are concentrated in the adapters, so the core can be written in safe Rust only.

## Revisit when
- objc2 coverage blocks a P0 feature, or Swift interop becomes trivially easy (for example, official Swift–Rust bridging in the toolchain).

## Phase 0 outcome (2026-12-05)
All six macOS spikes are Rust 2024 on objc2 0.6 / objc2-app-kit 0.3, with no Swift or Objective-C. Gaps found and worked around:
- `define_class!` for menu targets
- `CFArray`→`NSArray` casts for the window list
- `msg_send!` with key-value coding for undocumented properties

Build times are fine: objc2 spikes compile in seconds, and Slint takes about 18 min cold and about 24 s incremental.
