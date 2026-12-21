//! Spike S13: the onlooker guard. Can Focal count faces from the built-in
//! camera cheaply (low resolution, 2–4 frames a second) and accurately
//! enough to raise the privacy curtain when a second face appears?
//!
//!   onlooker-guard formats
//!       the cameras, and the built-in camera's formats and frame rates
//!   onlooker-guard watch [--size 640|352|320] [--fps N] [--seconds S]
//!                        [--quiet] [--dark]
//!       count faces; one line per frame (face count, and for each face its
//!       confidence, yaw, roll, pitch and box), a summary at the end.
//!       --dark also runs each frame darkened by 1, 2 and 3 stops (in memory).
//!
//! Frames are only ever in memory: nothing is written to disk or sent.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_av_foundation::{
    AVAuthorizationStatus, AVCaptureConnection, AVCaptureDevice, AVCaptureDeviceInput, AVCaptureDevicePosition,
    AVCaptureDeviceTypeBuiltInWideAngleCamera, AVCaptureOutput, AVCaptureSession, AVCaptureSessionPreset320x240,
    AVCaptureSessionPreset352x288, AVCaptureSessionPreset640x480, AVCaptureVideoDataOutput,
    AVCaptureVideoDataOutputSampleBufferDelegate, AVMediaTypeVideo,
};
use objc2_core_image::CIImage;
use objc2_core_media::{CMSampleBuffer, CMTime, CMVideoFormatDescriptionGetDimensions};
use objc2_core_video::{CVPixelBufferGetHeight, CVPixelBufferGetWidth};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSObject, NSObjectProtocol, NSString};
use objc2_vision::{VNDetectFaceRectanglesRequest, VNImageRequestHandler, VNRequest};

/// Movement thresholds (parts of the frame) for the stillness runs.
const STILL_AT: [f64; 4] = [0.002, 0.003, 0.004, 0.006];

/// One face, as Vision reports it. The box is in parts of the frame (0–1).
#[derive(Clone, Debug)]
struct Face {
    confidence: f32,
    yaw: Option<f64>,
    roll: Option<f64>,
    pitch: Option<f64>,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[derive(Default)]
struct Stats {
    started: Option<Instant>,
    frames: u64,
    /// Time Vision took per frame (ms).
    ms: Vec<f64>,
    /// Frames by face count: 0, 1, 2, 3+.
    by_count: [u64; 4],
    /// Time between frames delivered (s).
    gaps: Vec<f64>,
    last: Option<Instant>,
    /// Dark sweep: frames whose count matched the original's, per stop.
    dark_same: [u64; 3],
    dark_ms: Vec<f64>,
    /// Yaw of every face seen (degrees).
    yaws: Vec<f64>,
    /// Frame-to-frame movement of a lone face's centre (parts of the
    /// frame): how still a real, seated person is.
    still: Vec<f64>,
    last_lone: Option<(f64, f64)>,
    /// For each of STILL_AT: the current and the longest run of frames in
    /// which a lone face moved less than that (how long a real person can
    /// look like a picture).
    still_runs: [(u32, u32); 4],
    size: (usize, usize),
    /// Frames the camera delivered, analysed or not.
    delivered: u64,
    last_analysed: Option<Instant>,
}

struct Shared {
    stats: Mutex<Stats>,
    quiet: bool,
    dark: bool,
    /// Frames closer together than this are skipped (s).
    min_gap: f64,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "FocalOnlookerSpikeDelegate"]
    #[ivars = Arc<Shared>]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl AVCaptureVideoDataOutputSampleBufferDelegate for Delegate {
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        unsafe fn did_output(&self, _output: &AVCaptureOutput, buffer: &CMSampleBuffer, _connection: &AVCaptureConnection) {
            self.frame(buffer);
        }
    }
);

impl Delegate {
    fn new(shared: Arc<Shared>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(shared);
        unsafe { msg_send![super(this), init] }
    }

    fn frame(&self, buffer: &CMSampleBuffer) {
        let shared = self.ivars();
        let Some(pixels) = (unsafe { buffer.image_buffer() }) else { return };
        let now = Instant::now();
        {
            // The camera can't run slower than 15 fps: skip what comes
            // sooner than asked for.
            let mut s = shared.stats.lock().unwrap();
            s.delivered += 1;
            if s.last_analysed.is_some_and(|t| now.duration_since(t).as_secs_f64() < shared.min_gap * 0.9) {
                return;
            }
            s.last_analysed = Some(now);
        }
        let t0 = Instant::now();
        let handler = unsafe { VNImageRequestHandler::initWithCVPixelBuffer_options(VNImageRequestHandler::alloc(), &pixels, &NSDictionary::new()) };
        let faces = detect(&handler);
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        // Darkened copies, in memory: does a dim room lose faces?
        let mut dark = Vec::new();
        if shared.dark {
            let image = unsafe { CIImage::imageWithCVPixelBuffer(&pixels) };
            for ev in [-1.0, -2.0, -3.0] {
                let key = NSString::from_str("inputEV");
                let value = NSNumber::new_f64(ev);
                let params: Retained<NSDictionary<NSString, AnyObject>> = NSDictionary::from_slices(&[&*key], &[&*value as &AnyObject]);
                let darker = unsafe { image.imageByApplyingFilter_withInputParameters(&NSString::from_str("CIExposureAdjust"), &params) };
                let t1 = Instant::now();
                let h = unsafe { VNImageRequestHandler::initWithCIImage_options(VNImageRequestHandler::alloc(), &darker, &NSDictionary::new()) };
                let n = detect(&h).len();
                dark.push((n, t1.elapsed().as_secs_f64() * 1000.0));
            }
        }
        let mut s = shared.stats.lock().unwrap();
        let started = *s.started.get_or_insert(now);
        if let Some(last) = s.last {
            s.gaps.push(now.duration_since(last).as_secs_f64());
        }
        s.last = Some(now);
        s.frames += 1;
        s.ms.push(ms);
        s.size = (CVPixelBufferGetWidth(&pixels), CVPixelBufferGetHeight(&pixels));
        s.by_count[faces.len().min(3)] += 1;
        for f in &faces {
            if let Some(y) = f.yaw {
                s.yaws.push(y);
            }
        }
        if let [f] = faces.as_slice() {
            let c = (f.x + f.w / 2.0, f.y + f.h / 2.0);
            if let Some(p) = s.last_lone {
                let moved = ((c.0 - p.0).powi(2) + (c.1 - p.1).powi(2)).sqrt();
                s.still.push(moved);
                for (i, t) in STILL_AT.iter().enumerate() {
                    let (cur, best) = s.still_runs[i];
                    let cur = if moved < *t { cur + 1 } else { 0 };
                    s.still_runs[i] = (cur, best.max(cur));
                }
            }
            s.last_lone = Some(c);
        } else {
            s.last_lone = None;
            for r in &mut s.still_runs {
                r.0 = 0;
            }
        }
        for (i, (n, ms)) in dark.iter().enumerate() {
            if *n == faces.len() {
                s.dark_same[i] += 1;
            }
            s.dark_ms.push(*ms);
        }
        drop(s);
        if !shared.quiet {
            let mut line = format!("t={:7.2} faces={} vision={:5.1}ms", now.duration_since(started).as_secs_f64(), faces.len(), ms);
            for f in &faces {
                let deg = |v: Option<f64>| v.map_or("  -".to_string(), |v| format!("{v:4.0}"));
                line.push_str(&format!(
                    " | conf={:.2} yaw={} roll={} pitch={} box={:.2}x{:.2}@({:.2},{:.2})",
                    f.confidence,
                    deg(f.yaw),
                    deg(f.roll),
                    deg(f.pitch),
                    f.w,
                    f.h,
                    f.x,
                    f.y
                ));
            }
            if !dark.is_empty() {
                line.push_str(&format!(" | dark -1/-2/-3 EV: {}/{}/{}", dark[0].0, dark[1].0, dark[2].0));
            }
            println!("{line}");
        }
    }
}

/// Run Vision's face rectangles (revision 3: yaw, roll and pitch).
fn detect(handler: &VNImageRequestHandler) -> Vec<Face> {
    let request = unsafe { VNDetectFaceRectanglesRequest::new() };
    unsafe { request.setRevision(3) };
    let as_request: &VNRequest = &request;
    let requests = NSArray::from_slice(&[as_request]);
    if let Err(e) = handler.performRequests_error(&requests) {
        eprintln!("vision: {}", e.localizedDescription());
        return Vec::new();
    }
    let degrees = |n: Option<Retained<NSNumber>>| n.map(|n| n.as_f64().to_degrees());
    unsafe { request.results() }
        .map(|r| {
            r.iter()
                .map(|f| unsafe {
                    let b = f.boundingBox();
                    Face {
                        confidence: f.confidence(),
                        yaw: degrees(f.yaw()),
                        roll: degrees(f.roll()),
                        pitch: degrees(f.pitch()),
                        x: b.origin.x,
                        y: b.origin.y,
                        w: b.size.width,
                        h: b.size.height,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The Mac's own camera: never a Continuity Camera (an iPhone) or a
/// webcam, which would be a different privacy question.
fn built_in_camera() -> Option<Retained<AVCaptureDevice>> {
    unsafe {
        AVCaptureDevice::defaultDeviceWithDeviceType_mediaType_position(
            AVCaptureDeviceTypeBuiltInWideAngleCamera,
            AVMediaTypeVideo,
            AVCaptureDevicePosition::Unspecified,
        )
    }
}

fn formats() {
    unsafe {
        #[allow(deprecated)]
        for d in AVCaptureDevice::devices().iter() {
            println!("device: {} ({})", d.localizedName(), d.deviceType());
        }
        let Some(cam) = built_in_camera() else {
            println!("no built-in camera");
            return;
        };
        println!("\nbuilt-in: {}", cam.localizedName());
        for f in cam.formats().iter() {
            let dims = CMVideoFormatDescriptionGetDimensions(&f.formatDescription());
            let ranges: Vec<String> =
                f.videoSupportedFrameRateRanges().iter().map(|r| format!("{:.1}–{:.1} fps", r.minFrameRate(), r.maxFrameRate())).collect();
            println!("  {}x{}  {}", dims.width, dims.height, ranges.join(", "));
        }
    }
}

/// Camera access: ask if not decided yet, as Focal would when the guard
/// is turned on.
fn authorised() -> bool {
    let status = unsafe { AVCaptureDevice::authorizationStatusForMediaType(AVMediaTypeVideo.unwrap()) };
    match status {
        AVAuthorizationStatus::Authorized => true,
        AVAuthorizationStatus::NotDetermined => {
            let (tx, rx) = mpsc::channel();
            let block = RcBlock::new(move |granted: Bool| {
                let _ = tx.send(granted.as_bool());
            });
            unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(AVMediaTypeVideo.unwrap(), &block) };
            rx.recv_timeout(Duration::from_secs(120)).unwrap_or(false)
        }
        other => {
            eprintln!("camera access: {other:?} (denied or restricted)");
            false
        }
    }
}

fn arg<T: std::str::FromStr>(args: &[String], name: &str, default: T) -> T {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn percentile(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * p).round() as usize]
}

fn watch(args: &[String]) {
    let size: u32 = arg(args, "--size", 640);
    let fps: f64 = arg(args, "--fps", 3.0);
    let seconds: f64 = arg(args, "--seconds", 30.0);
    let shared = Arc::new(Shared {
        stats: Mutex::new(Stats::default()),
        quiet: args.iter().any(|a| a == "--quiet"),
        dark: args.iter().any(|a| a == "--dark"),
        min_gap: 1.0 / fps,
    });
    if !authorised() {
        eprintln!("no camera access; allow it in System Settings › Privacy & Security › Camera");
        std::process::exit(2);
    }
    let Some(cam) = built_in_camera() else {
        eprintln!("no built-in camera");
        std::process::exit(2);
    };
    let preset = match size {
        320 => unsafe { AVCaptureSessionPreset320x240 },
        352 => unsafe { AVCaptureSessionPreset352x288 },
        _ => unsafe { AVCaptureSessionPreset640x480 },
    };
    unsafe {
        let session = AVCaptureSession::new();
        session.beginConfiguration();
        if session.canSetSessionPreset(preset) {
            session.setSessionPreset(preset);
        } else {
            eprintln!("preset {} not available", preset);
        }
        let input = match AVCaptureDeviceInput::deviceInputWithDevice_error(&cam) {
            Ok(i) => i,
            Err(e) => {
                eprintln!("camera input: {}", e.localizedDescription());
                std::process::exit(2);
            }
        };
        session.addInput(&input);
        let output = AVCaptureVideoDataOutput::new();
        output.setAlwaysDiscardsLateVideoFrames(true);
        let delegate = Delegate::new(shared.clone());
        let queue = DispatchQueue::new("onlooker", None);
        output.setSampleBufferDelegate_queue(Some(ProtocolObject::from_ref(&*delegate)), Some(&queue));
        session.addOutput(&output);
        session.commitConfiguration();
        // The frame rate, if the format allows it this low.
        let ranges = cam.activeFormat().videoSupportedFrameRateRanges();
        let lowest = ranges.iter().map(|r| r.minFrameRate()).fold(f64::INFINITY, f64::min);
        let highest = ranges.iter().map(|r| r.maxFrameRate()).fold(0.0, f64::max);
        let d = CMTime::new(1000, (fps * 1000.0).round() as i32);
        let applied = if fps >= lowest && fps <= highest && cam.lockForConfiguration().is_ok() {
            cam.setActiveVideoMinFrameDuration(d);
            cam.setActiveVideoMaxFrameDuration(d);
            cam.unlockForConfiguration();
            "set on the device"
        } else {
            // Below the camera's lowest rate: the connection delivers fewer
            // (macOS supports a per-connection rate).
            match output.connectionWithMediaType(AVMediaTypeVideo.unwrap()) {
                #[allow(deprecated)]
                Some(c) if c.isVideoMinFrameDurationSupported() => {
                    #[allow(deprecated)]
                    c.setVideoMinFrameDuration(d);
                    "the camera runs at its own rate; the connection delivers fewer"
                }
                _ => "the camera runs at its own rate; frames are skipped as they arrive",
            }
        };
        eprintln!(
            "camera: {} preset {} · asked {fps} fps · format allows {lowest:.1}–{highest:.1} fps · {}",
            cam.localizedName(),
            preset,
            applied
        );
        let started = Instant::now();
        session.startRunning();
        let stop = Arc::new(AtomicBool::new(false));
        while started.elapsed().as_secs_f64() < seconds && !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(200));
        }
        session.stopRunning();
        drop(delegate);
    }
    let mut s = shared.stats.lock().unwrap();
    let frames = s.frames.max(1) as f64;
    let elapsed = s.started.map_or(0.0, |t| t.elapsed().as_secs_f64());
    let (p50, p95) = (percentile(&mut s.ms, 0.5), percentile(&mut s.ms, 0.95));
    let gap50 = percentile(&mut s.gaps, 0.5);
    let still50 = percentile(&mut s.still, 0.5);
    let still95 = percentile(&mut s.still, 0.95);
    println!("\n--- summary ---");
    println!(
        "frames analysed {} of {} delivered, {}x{}, over {:.0} s: {:.2} fps analysed, {:.2} fps delivered (median gap {:.3} s)",
        s.frames,
        s.delivered,
        s.size.0,
        s.size.1,
        elapsed,
        s.frames as f64 / elapsed.max(1e-9),
        s.delivered as f64 / elapsed.max(1e-9),
        gap50
    );
    println!("vision per frame: median {p50:.1} ms, p95 {p95:.1} ms");
    println!(
        "faces: 0 in {:.0}%, 1 in {:.0}%, 2 in {:.0}%, 3+ in {:.0}% of frames",
        100.0 * s.by_count[0] as f64 / frames,
        100.0 * s.by_count[1] as f64 / frames,
        100.0 * s.by_count[2] as f64 / frames,
        100.0 * s.by_count[3] as f64 / frames
    );
    if !s.yaws.is_empty() {
        let mut y: Vec<f64> = s.yaws.iter().map(|v| v.abs()).collect();
        println!("|yaw|: median {:.0}°, p95 {:.0}°, max {:.0}°", percentile(&mut y, 0.5), percentile(&mut y, 0.95), y.last().copied().unwrap_or(0.0));
    }
    if !s.still.is_empty() {
        let p10 = percentile(&mut s.still, 0.10);
        let p25 = percentile(&mut s.still, 0.25);
        println!("a lone face's centre moves {p10:.4} (p10), {p25:.4} (p25), {still50:.4} (median), {still95:.4} (p95) of the frame between frames");
        let runs: Vec<String> = STILL_AT.iter().zip(s.still_runs).map(|(t, (_, best))| format!("<{t}: {best} frames ({:.1} s)", best as f64 * elapsed / s.frames.max(1) as f64)).collect();
        println!("longest run of frames a lone face moved less than: {}", runs.join(", "));
    }
    if shared.dark {
        let d = percentile(&mut s.dark_ms, 0.5);
        println!(
            "darkened: same face count as the original at -1 EV {:.0}%, -2 EV {:.0}%, -3 EV {:.0}% (vision median {d:.1} ms)",
            100.0 * s.dark_same[0] as f64 / frames,
            100.0 * s.dark_same[1] as f64 / frames,
            100.0 * s.dark_same[2] as f64 / frames
        );
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("formats") => formats(),
        Some("watch") => watch(&args[1..]),
        _ => eprintln!("usage: onlooker-guard formats | watch [--size 640|352|320] [--fps N] [--seconds S] [--quiet] [--dark]"),
    }
}
