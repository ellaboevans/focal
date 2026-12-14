//! The monitors, in physical pixels (the process is per-monitor DPI aware,
//! so window frames are in the same units).

use std::collections::{BTreeMap, HashMap};

use focal_core::{Display, Rect};
use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED,
    DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME, DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes,
    QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_BINARY, RegGetValueW};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::core::{BOOL, HSTRING, w};

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// Its place in the enumeration. Overlays are rebuilt whenever the
    /// monitors change, so this only has to be stable between changes.
    pub id: u32,
    pub rect: RECT,
    /// The part clear of the taskbar.
    pub work: RECT,
    /// Its scale: 1.0 at 96 DPI (100%), 1.5 at 150%.
    pub scale: f64,
    /// Stays the same for this monitor across unplugging and restarts
    /// (ADR-039; see `key`). Empty if Windows doesn't say which monitor
    /// it is.
    pub key: String,
    /// What Windows calls it, e.g. "DELL U2720Q", or "Built-in display"
    /// (may be empty).
    pub name: String,
}

pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let list = unsafe { &mut *(data.0 as *mut Vec<(RECT, RECT, f64, String)>) };
        let mut info = MONITORINFOEXW { monitorInfo: MONITORINFO { cbSize: size_of::<MONITORINFOEXW>() as u32, ..Default::default() }, ..Default::default() };
        if unsafe { GetMonitorInfoW(m, &mut info.monitorInfo) }.as_bool() {
            let (mut x, mut y) = (96u32, 96u32);
            let scale = if unsafe { GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y) }.is_ok() && x > 0 { f64::from(x) / 96.0 } else { 1.0 };
            list.push((info.monitorInfo.rcMonitor, info.monitorInfo.rcWork, scale, text(&info.szDevice)));
        }
        true.into()
    }
    let mut found: Vec<(RECT, RECT, f64, String)> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut found as *mut _ as isize));
    }
    let monitors = monitors();
    let mut screens: Vec<Screen> = found
        .into_iter()
        .enumerate()
        .map(|(i, (rect, work, scale, device))| {
            let (key, name) = monitors.get(&device).cloned().unwrap_or_default();
            Screen { id: i as u32, rect, work, scale, key, name }
        })
        .collect();
    tell_apart(&mut screens);
    screens
}

/// Give identical monitors (the same key) "#2", "#3"…, in reading order,
/// as on the Mac.
fn tell_apart(screens: &mut [Screen]) {
    let mut order: Vec<usize> = (0..screens.len()).collect();
    order.sort_by_key(|&i| (screens[i].rect.left, screens[i].rect.top));
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for i in order {
        if screens[i].key.is_empty() {
            continue;
        }
        let n = seen.entry(screens[i].key.clone()).or_insert(0);
        *n += 1;
        if *n > 1 {
            screens[i].key = format!("{}#{n}", screens[i].key);
        }
    }
}

/// Each active monitor's key and name, by the GDI device name of the
/// screen it shows (`\\.\DISPLAY1`, as `MONITORINFOEXW::szDevice` has it).
/// A screen mirrored to two monitors takes the first.
fn monitors() -> HashMap<String, (String, String)> {
    let mut out = HashMap::new();
    let (mut paths, mut modes) = (Vec::<DISPLAYCONFIG_PATH_INFO>::new(), Vec::<DISPLAYCONFIG_MODE_INFO>::new());
    // The monitors can change between asking for the sizes and the list.
    for _ in 0..3 {
        let (mut np, mut nm) = (0u32, 0u32);
        if unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) } != ERROR_SUCCESS {
            return out;
        }
        paths.resize(np as usize, Default::default());
        modes.resize(nm as usize, Default::default());
        let r = unsafe { QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None) };
        if r == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        if r != ERROR_SUCCESS {
            log::debug!("displays: Windows didn't list the monitors ({r:?})");
            return out;
        }
        paths.truncate(np as usize);
        break;
    }
    for p in &paths {
        let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
        source.header = header(DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, size_of_val(&source), p.sourceInfo.adapterId, p.sourceInfo.id);
        let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
        target.header = header(DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, size_of_val(&target), p.targetInfo.adapterId, p.targetInfo.id);
        unsafe {
            if DisplayConfigGetDeviceInfo(&mut source.header) != 0 || DisplayConfigGetDeviceInfo(&mut target.header) != 0 {
                continue;
            }
        }
        let device = text(&source.viewGdiDeviceName);
        if out.contains_key(&device) {
            continue;
        }
        let built_in = [DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED]
            .contains(&target.outputTechnology);
        let path = text(&target.monitorDevicePath);
        let edid = if built_in { None } else { edid(&path) };
        let key = if built_in {
            "builtin".to_string()
        } else if let Some(edid) = &edid {
            key_from_edid(edid)
        } else if target.edidManufactureId != 0 {
            // Windows gives the maker's id with its bytes swapped.
            format!("{:x}-{:x}-0", target.edidManufactureId.swap_bytes(), target.edidProductCodeId)
        } else {
            String::new()
        };
        // A built-in panel's own name is a part number ("MNG007DA8-1").
        // Some monitors give Windows no name; their EDID may still have one.
        let name = if built_in {
            "Built-in display".to_string()
        } else {
            Some(text(&target.monitorFriendlyDeviceName)).filter(|n| !n.is_empty()).or_else(|| edid.as_deref().and_then(name_from_edid)).unwrap_or_default()
        };
        out.insert(device, (key, name));
    }
    out
}

fn header(kind: windows::Win32::Devices::Display::DISPLAYCONFIG_DEVICE_INFO_TYPE, size: usize, adapter: windows::Win32::Foundation::LUID, id: u32) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: kind, size: size as u32, adapterId: adapter, id }
}

/// A monitor's EDID, which Windows keeps in the registry under the device
/// the path names (`\\?\DISPLAY#DEL40F4#5&2d3f2c&0&UID4352#{…}`).
fn edid(path: &str) -> Option<Vec<u8>> {
    let mut parts = path.split('#');
    let (_, model, instance) = (parts.next()?, parts.next()?, parts.next()?);
    if model.is_empty() || instance.is_empty() {
        return None;
    }
    let key = HSTRING::from(format!("SYSTEM\\CurrentControlSet\\Enum\\DISPLAY\\{model}\\{instance}\\Device Parameters"));
    let mut data = vec![0u8; 512];
    let mut size = data.len() as u32;
    let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, &key, w!("EDID"), RRF_RT_REG_BINARY, None, Some(data.as_mut_ptr().cast()), Some(&mut size)) };
    if r != ERROR_SUCCESS {
        return None;
    }
    data.truncate(size as usize);
    (data.len() >= 16).then_some(data)
}

/// The key from a monitor's EDID: its maker, model and serial number, in
/// hex, as the Mac makes it (`CGDisplayVendorNumber`, `…ModelNumber`,
/// `…SerialNumber` read the same three fields).
fn key_from_edid(edid: &[u8]) -> String {
    let maker = u16::from_be_bytes([edid[8], edid[9]]);
    let model = u16::from_le_bytes([edid[10], edid[11]]);
    let serial = u32::from_le_bytes([edid[12], edid[13], edid[14], edid[15]]);
    format!("{maker:x}-{model:x}-{serial:x}")
}

/// The model name in a monitor's EDID: the descriptor tagged 0xFC among
/// the four at bytes 54–125, up to 13 characters ended by a line feed.
fn name_from_edid(edid: &[u8]) -> Option<String> {
    edid.get(54..126)?.as_chunks::<18>().0.iter().find(|d| d[..3] == [0, 0, 0] && d[3] == 0xFC).map(|d| {
        let end = d[5..].iter().position(|b| *b == b'\n').unwrap_or(13);
        String::from_utf8_lossy(&d[5..5 + end]).trim().to_string()
    }).filter(|n| !n.is_empty())
}

fn text(chars: &[u16]) -> String {
    let end = chars.iter().position(|c| *c == 0).unwrap_or(chars.len());
    String::from_utf16_lossy(&chars[..end]).trim().to_string()
}

pub fn to_rect(r: RECT) -> Rect {
    Rect::new(f64::from(r.left), f64::from(r.top), f64::from(r.right - r.left), f64::from(r.bottom - r.top))
}

pub fn as_displays(screens: &[Screen]) -> Vec<Display> {
    screens.iter().map(|s| Display { id: s.id, frame: to_rect(s.rect), key: s.key.clone(), name: s.name.clone() }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(left: i32, top: i32, key: &str) -> Screen {
        Screen { id: 0, rect: RECT { left, top, right: left + 10, bottom: top + 10 }, work: RECT::default(), scale: 1.0, key: key.into(), name: String::new() }
    }

    #[test]
    fn identical_monitors_are_told_apart_in_reading_order() {
        let mut s = vec![screen(1920, 0, "10ac-a0c4-0"), screen(0, 0, "10ac-a0c4-0"), screen(-1920, 0, ""), screen(3840, 0, "builtin")];
        tell_apart(&mut s);
        let keys: Vec<&str> = s.iter().map(|s| s.key.as_str()).collect();
        assert_eq!(keys, ["10ac-a0c4-0#2", "10ac-a0c4-0", "", "builtin"]);
    }

    #[test]
    fn the_key_reads_maker_model_and_serial_as_the_mac_does() {
        // A Dell ("DEL" is 0x10ac), model 0xa0c4, serial 0x4c4b5a41.
        let mut edid = vec![0u8; 128];
        edid[..8].copy_from_slice(&[0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0]);
        edid[8..16].copy_from_slice(&[0x10, 0xac, 0xc4, 0xa0, 0x41, 0x5a, 0x4b, 0x4c]);
        assert_eq!(key_from_edid(&edid), "10ac-a0c4-4c4b5a41");
        assert_eq!(name_from_edid(&edid), None);
        // The second descriptor names it.
        edid[72..77].copy_from_slice(&[0, 0, 0, 0xFC, 0]);
        edid[77..90].copy_from_slice(b"DELL U2720Q\n ");
        assert_eq!(name_from_edid(&edid).as_deref(), Some("DELL U2720Q"));
    }
}
