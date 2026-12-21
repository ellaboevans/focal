//! The camera path: `MediaCapture`, a frame reader and `FaceDetector`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Devices::Enumeration::Panel;
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Capture::Frames::{MediaFrameReader, MediaFrameReaderAcquisitionMode, MediaFrameSource, MediaFrameSourceGroup, MediaFrameSourceKind};
use windows::Media::Capture::{MediaCapture, MediaCaptureInitializationSettings, MediaCaptureMemoryPreference, MediaCaptureSharingMode, StreamingCaptureMode};
use windows::Media::FaceAnalysis::FaceDetector;
use windows::Media::MediaProperties::MediaEncodingSubtypes;
use windows::core::Interface;

/// The colour source groups, front panel first.
fn groups() -> Vec<(MediaFrameSourceGroup, String, Option<Panel>)> {
    let all = MediaFrameSourceGroup::FindAllAsync().and_then(|op| op.join()).expect("source groups");
    let mut out = Vec::new();
    for g in all {
        let infos = g.SourceInfos().unwrap();
        let colour = infos.into_iter().find(|i| i.SourceKind().ok() == Some(MediaFrameSourceKind::Color));
        let Some(info) = colour else { continue };
        let panel = info.DeviceInformation().ok().and_then(|d| d.EnclosureLocation().ok()).and_then(|e| e.Panel().ok());
        out.push((g.clone(), g.DisplayName().unwrap().to_string(), panel));
    }
    out.sort_by_key(|(_, _, p)| *p != Some(Panel::Front));
    out
}

fn open(group: &MediaFrameSourceGroup, mode: MediaCaptureSharingMode) -> (MediaCapture, MediaFrameSource) {
    let settings = MediaCaptureInitializationSettings::new().unwrap();
    settings.SetSourceGroup(group).unwrap();
    // Exclusive: the format can be set. Shared read only: another app (a
    // call) can have the camera too, at the format it chose.
    settings.SetSharingMode(mode).unwrap();
    settings.SetMemoryPreference(MediaCaptureMemoryPreference::Cpu).unwrap();
    settings.SetStreamingCaptureMode(StreamingCaptureMode::Video).unwrap();
    let capture = MediaCapture::new().unwrap();
    capture.InitializeWithSettingsAsync(&settings).and_then(|op| op.join()).expect("camera access (Settings › Privacy & security › Camera)");
    let source = capture
        .FrameSources()
        .unwrap()
        .into_iter()
        .map(|kv| kv.Value().unwrap())
        .find(|s| s.Info().and_then(|i| i.SourceKind()).ok() == Some(MediaFrameSourceKind::Color))
        .expect("a colour source");
    (capture, source)
}

fn fps(num: u32, den: u32) -> f64 {
    if den == 0 { 0.0 } else { f64::from(num) / f64::from(den) }
}

pub fn formats() {
    for (g, name, panel) in groups() {
        println!("{name} (panel {panel:?})");
        let (capture, source) = open(&g, MediaCaptureSharingMode::SharedReadOnly);
        for f in source.SupportedFormats().unwrap() {
            let v = f.VideoFormat().unwrap();
            let r = f.FrameRate().unwrap();
            println!("  {}x{} {} {:.2} fps", v.Width().unwrap(), v.Height().unwrap(), f.Subtype().unwrap(), fps(r.Numerator().unwrap(), r.Denominator().unwrap()));
        }
        capture.Close().ok();
    }
}

#[derive(Default)]
struct Stats {
    delivered: u64,
    looked: u64,
    by_count: [u64; 3],
    detect_ms: Vec<f64>,
    largest: Vec<f64>,
}

pub fn watch(seconds: f64, max_fps: f64, min_width: u32, quiet: bool, shared: bool, which: Option<&str>) {
    let Some((group, name, panel)) = groups().into_iter().find(|(_, n, _)| which.is_none_or(|w| n.contains(w))) else {
        println!("no camera");
        return;
    };
    let mode = if shared { MediaCaptureSharingMode::SharedReadOnly } else { MediaCaptureSharingMode::ExclusiveControl };
    println!("sharing: {mode:?}");
    let (capture, source) = open(&group, mode);
    // The smallest format at least `min_width` wide, at its lowest rate.
    let mut formats: Vec<_> = source.SupportedFormats().unwrap().into_iter().collect();
    formats.retain(|f| f.VideoFormat().and_then(|v| v.Width()).unwrap_or(0) >= min_width);
    formats.sort_by(|a, b| {
        let key = |f: &windows::Media::Capture::Frames::MediaFrameFormat| {
            let v = f.VideoFormat().unwrap();
            let r = f.FrameRate().unwrap();
            (v.Width().unwrap() * v.Height().unwrap(), (fps(r.Numerator().unwrap(), r.Denominator().unwrap()) * 100.0) as u64)
        };
        key(a).cmp(&key(b))
    });
    let format = if shared { source.CurrentFormat().unwrap() } else { formats.first().expect("a format that wide").clone() };
    if !shared {
        source.SetFormatAsync(&format).and_then(|op| op.join()).expect("set format");
    }
    let v = format.VideoFormat().unwrap();
    let r = format.FrameRate().unwrap();
    println!(
        "camera: {name} (panel {panel:?}), {}x{} {} at {:.2} fps; looking at up to {max_fps} a second",
        v.Width().unwrap(),
        v.Height().unwrap(),
        format.Subtype().unwrap(),
        fps(r.Numerator().unwrap(), r.Denominator().unwrap())
    );
    let detector = FaceDetector::CreateAsync().and_then(|op| op.join()).expect("face detector");
    let wanted = if FaceDetector::IsBitmapPixelFormatSupported(BitmapPixelFormat::Gray8).unwrap_or(false) { BitmapPixelFormat::Gray8 } else { BitmapPixelFormat::Nv12 };
    let reader: MediaFrameReader = capture.CreateFrameReaderWithSubtypeAsync(&source, &MediaEncodingSubtypes::Nv12().unwrap()).and_then(|op| op.join()).expect("frame reader");
    // Only the newest frame: older ones are dropped, never queued.
    reader.SetAcquisitionMode(MediaFrameReaderAcquisitionMode::Realtime).unwrap();
    let stats = Arc::new(Mutex::new(Stats::default()));
    let busy = Arc::new(AtomicBool::new(false));
    let last = Arc::new(Mutex::new(Instant::now() - Duration::from_secs(10)));
    let gap = Duration::from_secs_f64(1.0 / max_fps);
    let started = Instant::now();
    {
        let stats = stats.clone();
        reader
            .FrameArrived(&TypedEventHandler::new(move |r: windows::core::Ref<MediaFrameReader>, _| {
                let Some(r) = r.as_ref() else { return Ok(()) };
                let Ok(frame) = r.TryAcquireLatestFrame() else { return Ok(()) };
                stats.lock().unwrap().delivered += 1;
                {
                    let mut l = last.lock().unwrap();
                    if l.elapsed() < gap || busy.swap(true, Ordering::AcqRel) {
                        return Ok(());
                    }
                    *l = Instant::now();
                }
                let bitmap = frame.VideoMediaFrame().and_then(|v| v.SoftwareBitmap());
                if let Ok(bitmap) = bitmap {
                    let t = Instant::now();
                    let input = if bitmap.BitmapPixelFormat()? == wanted { bitmap.clone() } else { SoftwareBitmap::Convert(&bitmap, wanted)? };
                    let faces = detector.DetectFacesAsync(&input).and_then(|op| op.join());
                    let ms = t.elapsed().as_secs_f64() * 1000.0;
                    let width = f64::from(input.PixelWidth()?);
                    input.Close().ok();
                    bitmap.Close().ok();
                    if let Ok(faces) = faces {
                        let sizes: Vec<f64> = faces.into_iter().map(|f| f64::from(f.FaceBox().unwrap().Width) / width).collect();
                        let mut s = stats.lock().unwrap();
                        s.looked += 1;
                        s.by_count[sizes.len().min(2)] += 1;
                        s.detect_ms.push(ms);
                        if let Some(m) = sizes.iter().cloned().reduce(f64::max) {
                            s.largest.push(m);
                        }
                        if !quiet {
                            let list: Vec<String> = sizes.iter().map(|w| format!("{:.3}", w)).collect();
                            println!("{:7.2}s  faces {}  widths [{}]  {:.1} ms", started.elapsed().as_secs_f64(), sizes.len(), list.join(", "), ms);
                        }
                    }
                }
                frame.Close().ok();
                busy.store(false, Ordering::Release);
                Ok(())
            }))
            .unwrap();
    }
    let status = reader.StartAsync().and_then(|op| op.join()).expect("start");
    println!("reader: {status:?}");
    std::thread::sleep(Duration::from_secs_f64(seconds));
    reader.StopAsync().and_then(|op| op.join()).ok();
    reader.Close().ok();
    capture.Close().ok();
    let s = stats.lock().unwrap();
    let mut ms = s.detect_ms.clone();
    ms.sort_by(f64::total_cmp);
    let median = ms.get(ms.len() / 2).copied().unwrap_or(0.0);
    let p95 = ms.get(ms.len() * 95 / 100).copied().unwrap_or(0.0);
    let mut largest = s.largest.clone();
    largest.sort_by(f64::total_cmp);
    println!(
        "summary: {:.0} s, {} frames delivered ({:.2}/s), {} looked at ({:.2}/s); faces 0: {}, 1: {}, 2+: {}; detection median {:.1} ms, p95 {:.1} ms; largest face width median {:.3}",
        seconds,
        s.delivered,
        s.delivered as f64 / seconds,
        s.looked,
        s.looked as f64 / seconds,
        s.by_count[0],
        s.by_count[1],
        s.by_count[2],
        median,
        p95,
        largest.get(largest.len() / 2).copied().unwrap_or(0.0)
    );
    let _ = Interface::as_raw(&capture);
}
