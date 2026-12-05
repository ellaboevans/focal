//! Spike S8 (docs/09-roadmap.md): tune a cursor-shake detector against
//! recorded pointer traces.
//!
//! Usage:
//!   s8-shake-detector record [device]      guided recording (about 3 minutes) into traces/
//!   s8-shake-detector eval [trace.csv...]  score sensitivities 1-10 on recorded traces
//!   s8-shake-detector live [sensitivity] [seconds]  print detections as you move
//!
//! Recording reads only the pointer position, whether a button is held and
//! whether Shift is held, about 120 times a second. No permissions needed.

mod detector;

use detector::{Config, Sample, detect};
use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("record") => record(args.get(1).map(String::as_str).unwrap_or("pointer")),
        Some("live") => live(
            args.get(1).and_then(|s| s.parse().ok()).unwrap_or(5),
            args.get(2).and_then(|s| s.parse().ok()).unwrap_or(30.0),
        ),
        Some("eval") => eval(&args[1..]),
        _ => eprintln!("usage: s8-shake-detector record [device] | eval [traces...] | live [sensitivity] [seconds]"),
    }
}

// ---------------------------------------------------------------- pointer

#[cfg(target_os = "macos")]
fn read_pointer() -> (f64, f64, bool, bool) {
    use objc2_app_kit::{NSEvent, NSEventModifierFlags};
    let p = NSEvent::mouseLocation();
    let buttons = NSEvent::pressedMouseButtons() != 0;
    let shift = NSEvent::modifierFlags_class().contains(NSEventModifierFlags::Shift);
    (p.x, p.y, buttons, shift)
}

#[cfg(not(target_os = "macos"))]
fn read_pointer() -> (f64, f64, bool, bool) {
    unimplemented!("S8 records on macOS only")
}

/// Sample the pointer at about 120 Hz for `ms`, calling `f` with each sample.
fn sample_for(ms: f64, start: std::time::Instant, mut f: impl FnMut(Sample)) {
    let until = start.elapsed().as_secs_f64() * 1000.0 + ms;
    loop {
        let t = start.elapsed().as_secs_f64() * 1000.0;
        if t >= until {
            break;
        }
        let (x, y, buttons, shift) = read_pointer();
        f(Sample { t, x, y, buttons, shift });
        std::thread::sleep(std::time::Duration::from_micros(8333));
    }
}

// ---------------------------------------------------------------- record

fn say(s: &str) {
    print!("{s}");
    let _ = std::io::stdout().flush();
}

fn countdown(start: std::time::Instant, rows: &mut Vec<(Sample, String, usize)>) {
    for n in ["3", "2", "1"] {
        say(&format!("{n}… "));
        sample_for(700.0, start, |s| rows.push((s, "rest".into(), 0)));
    }
}

fn record(device: &str) {
    let start = std::time::Instant::now();
    let mut rows: Vec<(Sample, String, usize)> = Vec::new();
    let segment = |label: &str, trial: usize, ms: f64, cue: &str, rows: &mut Vec<(Sample, String, usize)>| {
        say(&format!("\n{cue}\n   "));
        countdown(start, rows);
        say("GO ▶ ");
        sample_for(ms, start, |s| rows.push((s, label.into(), trial)));
        say("■ stop\n");
        sample_for(1200.0, start, |s| rows.push((s, "rest".into(), 0)));
    };
    println!("S8 recording ({device}). About 3 minutes. Follow each prompt when it says GO.");
    println!("Only the pointer position, button and Shift state are recorded.\n");
    for i in 1..=8 {
        segment("shake", i, 2500.0, &format!("[{i}/8] SHAKE the pointer side to side, the way you would to find it on screen."), &mut rows);
    }
    for i in 1..=4 {
        segment("shake-shift", i, 2500.0, &format!("[{i}/4] Hold SHIFT and SHAKE."), &mut rows);
    }
    segment("normal", 1, 45000.0, "[normal, 45 s] Use your Mac normally: move between windows, click, select text, scroll. Don't shake.", &mut rows);
    segment("fast", 1, 25000.0, "[fast, 25 s] Make big FAST moves: fling the pointer to corners and across displays. Don't shake.", &mut rows);
    segment("back-and-forth", 1, 15000.0, "[back-and-forth, 15 s] Move back and forth between two spots a hand-width apart, at a calm pace, like switching between two buttons. Not a shake.", &mut rows);
    segment("drag", 1, 15000.0, "[drag, 15 s] Drag something with the button held: a window, or select text by dragging.", &mut rows);

    let stamp = std::process::Command::new("date").arg("+%Y%m%d-%H%M%S").output().ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_else(|| "trace".into());
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("traces");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("{stamp}-{device}.csv"));
    let mut out = String::from("t_ms,x,y,buttons,shift,label,trial\n");
    for (s, label, trial) in &rows {
        out.push_str(&format!("{:.1},{:.1},{:.1},{},{},{label},{trial}\n", s.t, s.x, s.y, s.buttons as u8, s.shift as u8));
    }
    std::fs::write(&path, out).expect("write trace");
    println!("\nDone. Saved {} samples to {}", rows.len(), path.display());
}

// ---------------------------------------------------------------- live

fn live(sensitivity: u8, seconds: f64) {
    let cfg = Config::for_sensitivity(sensitivity);
    let mut d = detector::Detector::new(cfg);
    println!("live at sensitivity {sensitivity} for {seconds} s ({cfg:?}). Shake away; Shift+shake = peek.");
    let start = std::time::Instant::now();
    sample_for(seconds * 1000.0, start, |s| {
        if let Some(hit) = d.push(s) {
            println!("{:7.2}s  {}", hit.t / 1000.0, if hit.shift { "PEEK (Shift+shake)" } else { "SHAKE → toggle" });
        }
    });
    println!("done");
}

// ---------------------------------------------------------------- eval

fn load(path: &str) -> Vec<(Sample, String, usize)> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    text.lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split(',').collect();
            Some((
                Sample {
                    t: f.first()?.parse().ok()?,
                    x: f.get(1)?.parse().ok()?,
                    y: f.get(2)?.parse().ok()?,
                    buttons: *f.get(3)? == "1",
                    shift: *f.get(4)? == "1",
                },
                f.get(5)?.to_string(),
                f.get(6)?.parse().ok()?,
            ))
        })
        .collect()
}

fn eval(paths: &[String]) {
    let paths: Vec<String> = if paths.is_empty() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("traces");
        let mut v: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten()
            .map(|e| e.path().display().to_string()).filter(|p| p.ends_with(".csv")).collect();
        v.sort();
        v
    } else {
        paths.to_vec()
    };
    if paths.is_empty() {
        println!("no traces; run `record` first");
        return;
    }
    for path in &paths {
        let rows = load(path);
        let samples: Vec<Sample> = rows.iter().map(|r| r.0).collect();
        // Time span of each labelled trial.
        let mut trials: Vec<(String, usize, f64, f64)> = Vec::new();
        for (s, label, trial) in &rows {
            if label == "rest" {
                continue;
            }
            match trials.last_mut() {
                Some(last) if last.0 == *label && last.1 == *trial => last.3 = s.t,
                _ => trials.push((label.clone(), *trial, s.t, s.t)),
            }
        }
        println!("\n{path}: {} samples, {:.0} s", rows.len(), samples.last().map(|s| s.t / 1000.0).unwrap_or(0.0));
        println!("sens | shakes caught | shift reported | median latency | false triggers: normal  fast  back&forth  drag | rest");
        for sens in 1..=10u8 {
            let hits = detect(Config::for_sensitivity(sens), &samples);
            let in_trial = |label: &str| -> Vec<(usize, Vec<f64>)> {
                trials.iter().filter(|t| t.0 == label).map(|t| {
                    let first_move = rows.iter().zip(rows.iter().skip(1))
                        .find(|(a, b)| b.0.t >= t.2 && b.0.t <= t.3 && ((b.0.x - a.0.x).hypot(b.0.y - a.0.y) / (b.0.t - a.0.t).max(1e-3) * 1000.0) > 300.0)
                        .map(|(_, b)| b.0.t).unwrap_or(t.2);
                    let lat: Vec<f64> = hits.iter().filter(|h| h.t >= t.2 && h.t <= t.3 + 300.0).map(|h| h.t - first_move).collect();
                    (t.1, lat)
                }).collect()
            };
            let shakes = in_trial("shake");
            let shifts = in_trial("shake-shift");
            let caught = shakes.iter().filter(|(_, l)| !l.is_empty()).count();
            let caught_shift = shifts.iter().filter(|(_, l)| !l.is_empty()).count();
            let shift_ok = trials.iter().filter(|t| t.0 == "shake-shift").filter(|t| {
                hits.iter().any(|h| h.t >= t.2 && h.t <= t.3 + 300.0 && h.shift)
            }).count();
            let mut lats: Vec<f64> = shakes.iter().chain(shifts.iter()).filter_map(|(_, l)| l.first().copied()).collect();
            lats.sort_by(f64::total_cmp);
            let median = lats.get(lats.len() / 2).copied().unwrap_or(f64::NAN);
            let count = |label: &str| -> usize {
                trials.iter().filter(|t| t.0 == label).map(|t| hits.iter().filter(|h| h.t >= t.2 && h.t <= t.3).count()).sum()
            };
            let in_any_trial = |h: &detector::Detection| trials.iter().any(|t| h.t >= t.2 && h.t <= t.3 + 300.0);
            let rest = hits.iter().filter(|h| !in_any_trial(h)).count();
            println!(
                " {sens:>2}  |   {caught}/{} + {caught_shift}/{}   |     {shift_ok}/{}      |   {median:>5.0} ms     |              {:>3}     {:>3}       {:>3}     {:>3}  | {rest:>3}",
                shakes.len(), shifts.len(), shifts.len(),
                count("normal"), count("fast"), count("back-and-forth"), count("drag")
            );
        }
    }
}
