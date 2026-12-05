# Spikes

Phase 0 prototypes from docs/09-roadmap.md. Each spike answers one question, lives in its own folder as a standalone crate (with an empty `[workspace]` table, so it never joins the app workspace), and ends with a `RESULT.md` recording what we learned and which ADRs it confirms or changes. Spike code is never promoted into the app as-is.

| # | Spike | Status |
|---|---|---|
| S1 | macOS material overlay | Passed (automated); manual checks pending, see [RESULT](s1-material-overlay/RESULT.md) |
| S2 | macOS cut-out mask | Passed at 60 Hz (about 1 frame lag, 1.8% CPU dragging, 1.0% idle); found focus stealing, see ADR-033; manual drag check pending, see [RESULT](s2-cutout-mask/RESULT.md) |
| S3 | macOS blur radius and saturation | Not started |
| S4 | macOS order-relative alternative | Not started |
| S5 | Windows z-order insertion | Not started |
| S6 | Windows Acrylic backdrop | Not started |
| S7 | Windows Tier B capture | Not started |
| S8 | Shake detector | Not started |
| S9 | Rust UI/shell feasibility | Not started |
