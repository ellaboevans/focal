//! Spike S14: the onlooker guard on Windows.
//!
//! `sensor`: is there a human presence sensor, does it support onlooker
//! detection, is that turned on in Settings, and can this (unpackaged)
//! program read `OnlookerPresence`?
//!
//! `formats`: the cameras, and the formats of each one's colour stream.
//!
//! `watch --seconds N [--fps F] [--width W] [--quiet]`: the front camera
//! through `MediaCapture` and a frame reader, at the smallest colour format
//! at least `W` wide and its lowest frame rate; `FaceDetector` on at most
//! `F` frames a second. Prints the faces found (count and size, never a
//! picture) and, at the end, frames delivered and looked at, the time a
//! detection takes, and how many frames had 0, 1, 2+ faces. Nothing about
//! a frame is stored or sent: each bitmap is let go after detection.

#[cfg(windows)]
fn main() {
    use windows::Devices::Sensors::{HumanPresenceFeatures, HumanPresenceSensor, HumanPresenceSettings};
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("sensor") | None => {
            match HumanPresenceSettings::GetCurrentSettingsAsync().and_then(|op| op.join()) {
                Ok(s) => {
                    println!("settings: sensor id {:?}", s.SensorId().map(|h| h.to_string()));
                    println!("  presence sensing (wake on approach) on: {:?}", s.IsWakeOnApproachEnabled());
                    println!("  lock on leave on: {:?}", s.IsLockOnLeaveEnabled());
                    println!("  adaptive dimming on: {:?}", s.IsAdaptiveDimmingEnabled());
                    println!("  onlooker detection on: {:?}", s.IsOnlookerDetectionEnabled());
                    if let Ok(id) = s.SensorId()
                        && !id.is_empty()
                    {
                        match HumanPresenceSettings::GetSupportedFeaturesForSensorIdAsync(&id).and_then(|op| op.join()) {
                            Ok(f) => print_features(&f),
                            Err(e) => println!("  features: {e}"),
                        }
                    }
                }
                Err(e) => println!("settings: {e}"),
            }
            match HumanPresenceSensor::GetDefaultAsync().and_then(|op| op.join()) {
                Ok(sensor) => {
                    println!("sensor: {:?}", sensor.DeviceId().map(|h| h.to_string()));
                    match sensor.GetCurrentReading() {
                        Ok(r) => println!("  reading: presence {:?} engagement {:?} onlooker {:?} distance {:?}", r.Presence(), r.Engagement(), r.OnlookerPresence(), r.DistanceInMillimeters().and_then(|d| d.Value())),
                        Err(e) => println!("  reading: {e}"),
                    }
                }
                Err(e) => println!("sensor: none ({e})"),
            }
        }
        Some("formats") => camera::formats(),
        Some("watch") => {
            let num = |name: &str, default: f64| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(default);
            let which = args.iter().position(|a| a == "--camera").and_then(|i| args.get(i + 1)).map(String::as_str);
            camera::watch(num("--seconds", 60.0), num("--fps", 3.0), num("--width", 640.0) as u32, args.iter().any(|a| a == "--quiet"), args.iter().any(|a| a == "--shared"), which);
        }
        Some(other) => eprintln!("unknown command {other}"),
    }

    fn print_features(f: &HumanPresenceFeatures) {
        println!("  features: onlooker detection supported {:?}, wake on approach {:?}, lock on leave {:?}, attention aware dimming {:?}, adaptive dimming {:?}",
            f.IsOnlookerDetectionSupported(), f.IsWakeOnApproachSupported(), f.IsLockOnLeaveSupported(), f.IsAttentionAwareDimmingSupported(), f.IsAdaptiveDimmingSupported());
    }
}

#[cfg(windows)]
mod camera;

#[cfg(not(windows))]
fn main() {
    eprintln!("Windows only");
}
