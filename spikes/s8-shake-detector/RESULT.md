# S8 result: shake detector

**Question:** can a permission-free pointer-shake detector catch real shakes reliably (target ≥ 95%) with close to no false triggers (target ≤ 1 per hour), and what should its defaults be?

**Answer: a qualified yes.** On one 3-minute trackpad recording at the default sensitivity (5), it caught **effectively 11 of 12 shakes** (strict scoring: 9/12, explained below), produced **zero false triggers** across normal use, fast flings, calm back-and-forth and dragging, reported Shift correctly every time, and fired with a **median latency of about 0.5 s**. One session from one person on one device can't prove the "≤ 1 false trigger per hour" target. That needs a longer soak (see "Next").

Recorded and evaluated 2026-12-05 on macOS 27.2.1, trackpad. Trace: `traces/20261205-193348-trackpad.csv`, 18,178 samples, 183 s, pointer position and button/Shift state only.

## The detector (`src/detector.rs`, 12 unit tests)
A pure function over pointer samples (ADR-010):
- **Strokes** run between turning points, detected with 4 pt hysteresis so jitter doesn't count. Both axes are tracked: shakes can be horizontal or vertical (the recording contains a vertical one).
- A stroke is **valid** if it is long enough, fast enough (peak speed), short enough in time, and mostly along its axis (drift ≤ 0.6 of its length).
- **Fires** when consecutive valid strokes inside the time window give enough reversals:
  - normal rule: 3 reversals (4 strokes) at sensitivity 4–7
  - **crisp fast path** (new): **3 strokes**, each ≤ 200 ms and ≥ 150 pt, are enough
- **Re-arm after quiet** (new): after firing, the pointer must stop shaking for **0.8 s** before another shake can fire. This replaced a fixed 700 ms cooldown.
- Nothing fires while a mouse button is held. The Shift state at the moment of firing selects toggle or peek.

Sensitivity 1–10 interpolates the thresholds (minimum stroke 90 → 25 pt, minimum peak speed 2000 → 600 pt/s, maximum stroke duration 250 → 450 ms, window 600 → 1000 ms, reversals 4 / 3 / 2).

## What the recording showed

**1. Real shakes are big and fast.** Strokes ran 300–1,300 pt at 10,000–25,000 pt/s, each 70–175 ms (about 3–7 Hz). Thresholds sit far below that at every sensitivity, so misses aren't a threshold problem.

**2. The first version fired 3–4 times per shake.** You shake for 2–3 s, and with a fixed 700 ms cooldown each shake toggled on, off, on. Fixed with re-arm after quiet: a continuous 3 s shake now fires exactly once (unit test).

**3. Re-arm gap: 0.8 s, not 0.4 s.** Twice in 12 trials you hesitated for about 0.6 s mid-shake. At 0.4 s that re-arms and toggles the overlay straight back off, which is the worst failure for the user. At 0.8 s, a second shake starting within 0.8 s of the previous one is ignored; in real use you shake again seconds later. We chose 0.8 s.

**4. False triggers in normal use (only at sensitivity ≥ 8) came from big, fast but *irregular* strokes**, mixing 250–420 ms strokes with fast ones. Stroke size can't separate them from shakes, but **rhythm** can, which is what the crisp fast path uses.

**5. Latency.** With four strokes needed, your large shakes took about 650 ms. The crisp fast path cut the median to **about 490 ms** (max 822 ms) with no new false triggers.

## Final scores (strict scoring: a detection anywhere in the prompt's countdown + segment + rest)

| Sensitivity | Shakes caught | Extra fires | Shift right | Latency p50 / max | False triggers (normal / fast / back-and-forth / drag) |
|---|---|---|---|---|---|
| 1–4 | 9/12 | 1 | 9/9 | 493 / 527 ms | 0 / 0 / 0 / 0 |
| **5 (default)** – 7 | **9/12** | 1 | 9/9 | **493** / 822 ms | **0 / 0 / 0 / 0** |
| 8 | 9/12 | 1 | 9/9 | 493 / 660 ms | 1 / 0 / 0 / 0 |
| 9–10 | 9/12 | 1 | 9/9 | 493 / 660 ms | 2 / 0 / 0 / 0 |

Why "effectively 11/12": the three strict misses are
- **shake #2:** detected, but you started 2.4 s before GO, outside its scoring window
- **shake #6:** you shook continuously from #5 through the rest gap into #6, so it never re-armed (a recording artefact, and the intended behaviour, see 3)
- **shake #3:** a real miss. Three slow sweeps of about 0.7 s each (about 0.7 Hz) are a wave rather than a shake. Catching them would mean allowing strokes as slow as normal back-and-forth, so it is left out.

The one extra fire is shake #1: you shook again after a pause of about 0.7 s of slow movement.

## What this confirms or changes
- **ADR-010** confirmed (direction-reversal counting) with these amendments:
  - add the **crisp fast path**
  - replace the fixed cooldown with **re-arm after 0.8 s quiet**
  - track **both axes**
  - **default sensitivity 5**; settings should warn that 8+ can trigger in normal use
  - measured latency of about 0.5 s is the expected feel
- Polling the pointer at about 120 Hz needs no permission and costs nothing noticeable. In the product, sample only while the shake gesture is enabled, and slow down when the pointer is idle (ADR-024).

## Tools in this spike
- `record [device]`: guided 3-minute recording
- `eval [trace…]`: score every sensitivity
- `inspect <trace> [sens]`: strokes per shake prompt
- `false-triggers <trace> [sens]`: strokes behind each false trigger
- `live [sens] [seconds]`: try the detector

## Next (before calling ADR-010 accepted)
1. **Soak test:** run `live 5` for 30–60 min of normal work and note any unintended triggers. This is the real test of the "≤ 1 per hour" target.
2. **Record with a mouse** as well (`record mouse`). Mouse shakes are usually shorter and faster.
3. Feel test: `live 5 30`. Shake, Shift+shake, and work normally.
