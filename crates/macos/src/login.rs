//! Launch at login through `SMAppService.mainAppService` (macOS 13+). It
//! only works when Focal runs from its app bundle (scripts/build-app.sh).

use objc2_foundation::NSBundle;
use objc2_service_management::{SMAppService, SMAppServiceStatus};

fn bundled() -> bool {
    NSBundle::mainBundle().bundlePath().to_string().ends_with(".app")
}

pub fn set(enabled: bool) {
    if !bundled() {
        if enabled {
            log::warn!("launch at login needs the app bundle: run scripts/build-app.sh and start Focal.app");
        }
        return;
    }
    let service = unsafe { SMAppService::mainAppService() };
    let status = unsafe { service.status() };
    let registered = status == SMAppServiceStatus::Enabled || status == SMAppServiceStatus::RequiresApproval;
    let result = match (enabled, registered) {
        (true, true) | (false, false) => return,
        (true, false) => unsafe { service.registerAndReturnError() },
        (false, true) => unsafe { service.unregisterAndReturnError() },
    };
    match result {
        Ok(()) => log::info!("launch at login {}", if enabled { "on" } else { "off" }),
        Err(e) => log::warn!("launch at login could not be changed: {}", e.localizedDescription()),
    }
    if enabled && unsafe { service.status() } == SMAppServiceStatus::RequiresApproval {
        log::warn!("launch at login needs approval in System Settings → General → Login Items");
    }
}
