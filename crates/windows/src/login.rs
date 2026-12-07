//! Launch at login: a value under the user's `Run` key, pointing at this
//! program.

use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW};
use windows::core::w;

const RUN: windows::core::PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: windows::core::PCWSTR = w!("Focal");

pub fn set(on: bool) {
    let mut key = HKEY::default();
    if let Err(e) = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN, None, KEY_SET_VALUE, &mut key) }.ok() {
        log::error!("launch at login: cannot open the Run key: {e}");
        return;
    }
    let result: Result<(), String> = if on {
        match std::env::current_exe() {
            Ok(exe) => {
                let command = format!("\"{}\"", exe.display());
                let wide: Vec<u16> = command.encode_utf16().chain([0]).collect();
                let bytes = unsafe { std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * 2) };
                unsafe { RegSetValueExW(key, NAME, None, REG_SZ, Some(bytes)) }.ok().map_err(|e| e.to_string())
            }
            Err(e) => Err(e.to_string()),
        }
    } else {
        match unsafe { RegDeleteValueW(key, NAME) }.ok() {
            // Already off.
            Err(e) if e.code() == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND.to_hresult() => Ok(()),
            other => other.map_err(|e| e.to_string()),
        }
    };
    unsafe {
        let _ = RegCloseKey(key);
    }
    match result {
        Ok(()) => log::info!("launch at login {}", if on { "on" } else { "off" }),
        Err(e) => log::error!("launch at login: {e}"),
    }
}
