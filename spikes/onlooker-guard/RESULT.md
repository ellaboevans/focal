# Spike S13: the onlooker guard: result

**Passed for cost and for one person at the desk (2026-12-20, MacBook Air M3, macOS 27.2.1).** The second-person cases (over the shoulder, walking past, a poster, a dark room, glasses) are the owner's test with the test build. The full write-up, with tables, is [docs/onlooker-guard-research.md](../../docs/onlooker-guard-research.md); the decision is ADR-044.

- **The built-in camera can't run below 15 fps** at any size. A capture connection can deliver fewer frames on macOS: 3.00 fps exactly, over 10 minutes.
- **Cost:**
  - At 640×480 and 3 fps over 10 minutes: 6.5% of one core and an energy impact of 6.8 in the program, plus 4.2% and 4.2 in the camera daemon, which uses nothing at rest.
  - At 2 fps: 4.7% plus 3.7%.
  - 352×288 cost no less: the sensor still runs at its native size.
  - 155–163 MB of memory, steady over 10 minutes.
  - Vision took 11 ms a frame on median.
- **No false second face** in 3,311 frames with one person.
- **Yaw comes free** with face rectangles revision 3. The owner's |yaw| was 3–10° on median, up to 60° when looking away.
- **Darkening frames** in memory by 1–3 stops lost no faces. That's not a real dark room, which brings noise instead.
- **Stillness:** a seated face stayed under 0.006 of the frame between frames for up to 9.1 s, and under 0.003 for up to 4.5 s. A face still under 0.003 for 8 s is therefore taken for a picture, and the largest face (the owner) never is.

Run it:

```
cargo build --release
target/release/onlooker-guard formats
target/release/onlooker-guard watch --seconds 60 [--fps 3] [--size 640|352|320] [--dark] [--quiet]
./measure.zsh 600 3 640 <out-dir>
```

Nothing is written about the frames themselves; `measure.zsh` writes only `top` and `footprint` samples and the summary.
