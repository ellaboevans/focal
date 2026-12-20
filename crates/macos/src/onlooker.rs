//! The onlooker guard on the Mac (ADR-044, experimental): the built-in
//! camera, Vision's face rectangles, and what decides whether the camera
//! may run (camera access, battery power, the lid). What to do with the
//! faces is `focal_core::onlooker` and the engine.
//!
//! Privacy, as the ADR promises:
//! - Only the Mac's own camera (`BuiltInWideAngleCamera`): never a
//!   Continuity Camera (an iPhone) or a plugged-in webcam.
//! - Each frame is looked at in memory, on the capture queue, and let go.
//!   Only each face's box, confidence and yaw leave the queue, and only to
//!   the engine: nothing about a frame is stored, sent or logged.
//! - Camera access is asked for only when the guard is turned on.
//!
//! Spike S13 (`spikes/onlooker-guard/RESULT.md`): the camera can't run
//! slower than 15 frames a second, so the connection delivers
//! `onlooker::FPS` of them, 640×480; Vision takes about 7 ms a frame.

use std::ffi::{c_char, c_void};
use std::sync::Mutex;
use std::time::Instant;

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::rc::Retained;
use objc2::runtime::{Bool, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_av_foundation::{
    AVAuthorizationStatus, AVCaptureConnection, AVCaptureDevice, AVCaptureDeviceInput, AVCaptureDevicePosition,
    AVCaptureDeviceTypeBuiltInWideAngleCamera, AVCaptureOutput, AVCaptureSession, AVCaptureSessionPreset640x480,
    AVCaptureVideoDataOutput, AVCaptureVideoDataOutputSampleBufferDelegate, AVMediaTypeVideo,
};
use objc2_core_foundation::CFString;
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSObject, NSObjectProtocol};
use objc2_vision::{VNDetectFaceRectanglesRequest, VNImageRequestHandler, VNRequest};

use focal_core::onlooker::{Access, Conditions, FPS, Face};

/// Camera access as macOS has it now. Asking is [`ask`].
pub fn access() -> Access {
    let Some(video) = (unsafe { AVMediaTypeVideo }) else { return Access::Denied };
    match unsafe { AVCaptureDevice::authorizationStatusForMediaType(video) } {
        AVAuthorizationStatus::Authorized => Access::Granted,
        AVAuthorizationStatus::NotDetermined => Access::NotAsked,
        _ => Access::Denied,
    }
}

/// Ask for camera access: macOS shows its prompt, with the
/// `NSCameraUsageDescription` from Info.plist. `done` runs on the main
/// queue with the answer.
pub fn ask(done: fn(bool)) {
    let Some(video) = (unsafe { AVMediaTypeVideo }) else { return done(false) };
    let block = RcBlock::new(move |granted: Bool| {
        let granted = granted.as_bool();
        DispatchQueue::main().exec_async(move || done(granted));
    });
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(video, &block) };
}

/// Camera access, the power source and the lid, read now. Cheap (a few
/// microseconds): read on Focal's regular `TICK` only while the guard is
/// on.
pub fn conditions() -> Conditions {
    Conditions { access: access(), on_battery: on_battery(), lid_open: lid_open() }
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPSCopyPowerSourcesInfo() -> *const c_void;
    fn IOPSGetProvidingPowerSourceType(snapshot: *const c_void) -> *const CFString;
    fn IOServiceMatching(name: *const c_char) -> *mut c_void;
    fn IOServiceGetMatchingService(main_port: u32, matching: *mut c_void) -> u32;
    fn IORegistryEntryCreateCFProperty(entry: u32, key: &CFString, allocator: *const c_void, options: u32) -> *const c_void;
    fn IOObjectRelease(object: u32) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(cf: *const c_void);
}

/// Whether the Mac runs on its battery. `None` if that can't be told.
fn on_battery() -> Option<bool> {
    unsafe {
        let info = IOPSCopyPowerSourcesInfo();
        if info.is_null() {
            return None;
        }
        let kind = IOPSGetProvidingPowerSourceType(info);
        let battery = (!kind.is_null()).then(|| (*kind).to_string() == "Battery Power");
        CFRelease(info);
        battery
    }
}

/// Whether the lid is open (or there is none). With the lid closed the
/// built-in camera is off, even with a display attached.
fn lid_open() -> bool {
    unsafe {
        let service = IOServiceGetMatchingService(0, IOServiceMatching(c"IOPMrootDomain".as_ptr()));
        if service == 0 {
            return true;
        }
        let key = CFString::from_str("AppleClamshellState");
        let value = IORegistryEntryCreateCFProperty(service, &key, std::ptr::null(), 0);
        IOObjectRelease(service);
        if value.is_null() {
            return true;
        }
        let closed = objc2_core_foundation::kCFBooleanTrue.is_some_and(|t| std::ptr::eq(value, (t as *const objc2_core_foundation::CFBoolean).cast()));
        CFRelease(value);
        !closed
    }
}

/// Frames closer together than this are skipped, should the connection
/// deliver more than asked (s).
const MIN_GAP: f64 = 0.9 / FPS;

struct Ivars {
    /// When the last frame was looked at.
    last: Mutex<Option<Instant>>,
    /// Where the faces go: on the main queue.
    deliver: fn(Vec<Face>),
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "FocalOnlookerDelegate"]
    #[ivars = Ivars]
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
    fn new(deliver: fn(Vec<Face>)) -> Retained<Self> {
        let this = Self::alloc().set_ivars(Ivars { last: Mutex::new(None), deliver });
        unsafe { msg_send![super(this), init] }
    }

    /// On the capture queue: the faces in this frame, to the main queue.
    /// The frame itself goes no further than this function.
    fn frame(&self, buffer: &CMSampleBuffer) {
        let now = Instant::now();
        {
            let mut last = self.ivars().last.lock().unwrap_or_else(|e| e.into_inner());
            if last.is_some_and(|t| now.duration_since(t).as_secs_f64() < MIN_GAP) {
                return;
            }
            *last = Some(now);
        }
        let Some(pixels) = (unsafe { buffer.image_buffer() }) else { return };
        let handler = unsafe { VNImageRequestHandler::initWithCVPixelBuffer_options(VNImageRequestHandler::alloc(), &pixels, &NSDictionary::new()) };
        let faces = faces(&handler);
        let deliver = self.ivars().deliver;
        DispatchQueue::main().exec_async(move || deliver(faces));
    }
}

/// Vision's face rectangles (revision 3: with yaw).
fn faces(handler: &VNImageRequestHandler) -> Vec<Face> {
    let request = unsafe { VNDetectFaceRectanglesRequest::new() };
    unsafe { request.setRevision(3) };
    let as_request: &VNRequest = &request;
    if handler.performRequests_error(&NSArray::from_slice(&[as_request])).is_err() {
        return Vec::new();
    }
    let degrees = |n: Option<Retained<NSNumber>>| n.map(|n| n.as_f64().to_degrees());
    unsafe { request.results() }
        .map(|r| {
            r.iter()
                .map(|f| unsafe {
                    let b = f.boundingBox();
                    Face { confidence: f.confidence(), yaw: degrees(f.yaw()), x: b.origin.x, y: b.origin.y, w: b.size.width, h: b.size.height }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The session, handed to the control queue to start and stop: AppKit's
/// documentation has `startRunning` and `stopRunning` off the main thread,
/// as they block.
struct Session(Retained<AVCaptureSession>);
// SAFETY: AVCaptureSession may be started and stopped from any thread; it
// is only touched on the control queue after it is built.
unsafe impl Send for Session {}

/// The guard's camera, running. Dropping it doesn't stop it: [`stop`] does.
pub struct Camera {
    session: Retained<AVCaptureSession>,
    _delegate: Retained<Delegate>,
    _frames: DispatchRetained<DispatchQueue>,
    control: DispatchRetained<DispatchQueue>,
}

impl Camera {
    /// Start the built-in camera at 640×480, [`FPS`] frames a second
    /// delivered. Each frame's faces go to `deliver`, on the main queue.
    pub fn start(deliver: fn(Vec<Face>)) -> Result<Camera, String> {
        unsafe {
            let video = AVMediaTypeVideo.ok_or("no video media type")?;
            let device = AVCaptureDevice::defaultDeviceWithDeviceType_mediaType_position(
                AVCaptureDeviceTypeBuiltInWideAngleCamera,
                Some(video),
                AVCaptureDevicePosition::Unspecified,
            )
            .ok_or("this Mac has no built-in camera")?;
            let session = AVCaptureSession::new();
            session.beginConfiguration();
            if session.canSetSessionPreset(AVCaptureSessionPreset640x480) {
                session.setSessionPreset(AVCaptureSessionPreset640x480);
            }
            let input = AVCaptureDeviceInput::deviceInputWithDevice_error(&device).map_err(|e| e.localizedDescription().to_string())?;
            if !session.canAddInput(&input) {
                return Err("the camera is in use and can't be shared".into());
            }
            session.addInput(&input);
            let output = AVCaptureVideoDataOutput::new();
            output.setAlwaysDiscardsLateVideoFrames(true);
            let delegate = Delegate::new(deliver);
            let frames = DispatchQueue::new("focal.onlooker.frames", None);
            output.setSampleBufferDelegate_queue(Some(ProtocolObject::from_ref(&*delegate)), Some(&frames));
            if !session.canAddOutput(&output) {
                return Err("the camera's frames can't be read".into());
            }
            session.addOutput(&output);
            session.commitConfiguration();
            // The camera runs at 15 fps at the least (S13); macOS lets a
            // connection deliver fewer.
            if let Some(c) = output.connectionWithMediaType(video) {
                #[allow(deprecated)]
                if c.isVideoMinFrameDurationSupported() {
                    #[allow(deprecated)]
                    c.setVideoMinFrameDuration(CMTime::new(1000, (FPS * 1000.0) as i32));
                }
            }
            let control = DispatchQueue::new("focal.onlooker.control", None);
            let running = Session(session.clone());
            control.exec_async(move || {
                let running = running;
                running.0.startRunning();
            });
            log::info!("onlooker guard: camera on ({}, 640×480, {FPS} frames a second looked at)", device.localizedName());
            Ok(Camera { session, _delegate: delegate, _frames: frames, control })
        }
    }

    /// Stop the camera; the light goes off. Frames already on their way to
    /// the main queue are ignored there (`Engine::onlooker_frame`).
    pub fn stop(self) {
        let running = Session(self.session);
        self.control.exec_async(move || {
            let running = running;
            unsafe { running.0.stopRunning() };
        });
        log::info!("onlooker guard: camera off");
    }
}
