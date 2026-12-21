//! The notification-area (tray) icon and its menu: the Windows form of the
//! macOS menu-bar item (ADR-018). Left click toggles the blur or opens the
//! menu, per `general.menu_bar_click`; right click always opens the menu.

use focal_core::Status;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, HGDIOBJ, ReleaseDC, SetDIBits,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_NONE, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFYICON_VERSION_4,
    NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

/// The message the icon sends to the main window.
pub const WM_TRAY: u32 = WM_APP + 1;
const ICON_ID: u32 = 1;

/// Menu item IDs.
pub const ID_TOGGLE: u32 = 10;
pub const ID_IGNORE: u32 = 11;
pub const ID_LOGIN: u32 = 12;
pub const ID_SETTINGS: u32 = 13;
pub const ID_UPDATES: u32 = 14;
pub const ID_QUIT: u32 = 15;
pub const ID_PIN: u32 = 16;
pub const ID_UNPIN_ALL: u32 = 17;
pub const ID_LOCK: u32 = 18;
pub const ID_CURTAIN: u32 = 19;
pub const ID_SAVE_LOOK: u32 = 20;
pub const ID_PRESENTER: u32 = 21;
pub const ID_HIDE_PART: u32 = 22;
/// Focus sessions (ADR-043): End Session, Custom…, and the first of the
/// "Focus for" lengths (`focus::PRESETS`, one ID each from here).
pub const ID_FOCUS_END: u32 = 23;
pub const ID_FOCUS_CUSTOM: u32 = 24;
/// The onlooker guard's state, while it is on; choosing it turns it off.
pub const ID_GUARD: u32 = 25;
pub const ID_FOCUS_PRESETS: u32 = 30;
/// The first item of the Looks menu; the next look's is one more, and so on.
pub const ID_LOOKS: u32 = 1000;

/// The macOS menu-bar glyphs (36 px, black on transparent).
const GLYPHS: [&[u8]; 3] = [
    include_bytes!("../../macos/assets/menubar-on.png"),
    include_bytes!("../../macos/assets/menubar-off.png"),
    include_bytes!("../../macos/assets/menubar-paused.png"),
];

/// Where a glyph is in `Tray::icons`, with its marks: the three plain
/// ones, then with the dot, then with the screen, then with both.
fn index(glyph: usize, dot: bool, presenting: bool) -> usize {
    glyph + GLYPHS.len() * (usize::from(dot) + 2 * usize::from(presenting))
}

/// Which glyph: on, off, paused.
pub fn glyph(status: &Status) -> usize {
    // Under the privacy curtain everything is blurred: the icon says so.
    if status.curtain {
        return 0;
    }
    match (status.enabled, status.suspended.is_empty() && status.bypass.is_none()) {
        (false, _) => 1,
        (true, true) => 0,
        (true, false) => 2,
    }
}

/// Whether the taskbar is light (then the glyphs stay black).
fn light_taskbar() -> bool {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut _ as *mut _),
            Some(&mut size),
        )
    };
    ok.is_ok() && value == 1
}

/// The digits 0–9 in a 3×5 pixel font, a row of three bits (left first)
/// for each line: the minutes left on the tray icon.
const DIGITS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b001, 0b001, 0b001],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

/// The minutes left in a focus session (ADR-043), in a solid tag along
/// the icon's bottom right with the digits cut out of it, in the pixel
/// font scaled to whole pixels (sharp at any size), and a clear margin
/// round the tag so it stands apart from the glyph.
fn draw_minutes(pixels: &mut [[u8; 4]], size: usize, ink: u8, minutes: u32) {
    let digits: Vec<usize> = minutes.to_string().bytes().map(|b| usize::from(b - b'0')).collect();
    let k = (size / 16).max(1);
    let (w, h) = ((digits.len() * 4 - 1) * k + 2 * k, 5 * k + 2 * k);
    let (left, top) = (size.saturating_sub(w), size.saturating_sub(h));
    for (i, px) in pixels.iter_mut().enumerate() {
        let (x, y) = (i % size, i / size);
        if x >= left && y >= top {
            let (cx, cy) = ((x - left) as isize / k as isize - 1, (y - top) as isize / k as isize - 1);
            let lit = cx >= 0 && (0..5).contains(&cy) && {
                let (n, col) = (cx as usize / 4, cx as usize % 4);
                col < 3 && digits.get(n).is_some_and(|&d| DIGITS[d][cy as usize] & (0b100 >> col) != 0)
            };
            *px = if lit { [0, 0, 0, 0] } else { [ink, ink, ink, 255] };
        } else if x + k >= left && y + k >= top {
            *px = [0, 0, 0, 0];
        }
    }
}

/// An icon from a PNG, scaled to the tray's size, white on a dark taskbar,
/// with a dot at its top right when `dot` (an update is waiting) and a
/// small screen at its bottom right when `screen` (Presenter Mode is on):
/// a different shape in a different corner, so both can show. With
/// `minutes`, a focus session's minutes left take the bottom right.
fn icon(png: &[u8], white: bool, dot: bool, screen: bool, minutes: Option<u32>) -> Option<HICON> {
    let dpi = unsafe { GetDpiForSystem() };
    let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi) };
    let icon = unsafe { CreateIconFromResourceEx(png, true, 0x0003_0000, size, size, LR_DEFAULTCOLOR) }.ok()?;
    if !white && !dot && !screen && minutes.is_none() {
        return Some(icon);
    }
    // Recolour (every pixel white, keeping its alpha) and draw the marks.
    let mut info = ICONINFO::default();
    unsafe { GetIconInfo(icon, &mut info) }.ok()?;
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    let white_icon = unsafe {
        let dc = GetDC(None);
        let read = GetDIBits(dc, info.hbmColor, 0, size as u32, Some(pixels.as_mut_ptr().cast()), &mut bmi, DIB_RGB_COLORS);
        if read > 0 {
            let ink = if white { 255 } else { 0 };
            if white {
                for px in pixels.as_chunks_mut::<4>().0 {
                    px[0] = 255;
                    px[1] = 255;
                    px[2] = 255;
                }
            }
            if dot {
                // A dot of 40% of the icon in its top-right corner, with a
                // clear ring round it so it stands apart from the glyph.
                let s = size as f64;
                let r = s * 0.2;
                let (cx, cy) = (s - r, r);
                for (i, px) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let (x, y) = ((i % size as usize) as f64 + 0.5, (i / size as usize) as f64 + 0.5);
                    let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
                    if d <= r {
                        *px = [ink, ink, ink, 255];
                    } else if d <= r + s * 0.08 {
                        *px = [0, 0, 0, 0];
                    }
                }
            }
            if screen {
                // A screen, half the icon wide and a third tall, in its
                // bottom-right corner, with a clear margin round it.
                let s = size as f64;
                let (left, top, margin) = (s * 0.5, s * 0.64, s * 0.08);
                for (i, px) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let (x, y) = ((i % size as usize) as f64 + 0.5, (i / size as usize) as f64 + 0.5);
                    if x >= left && y >= top {
                        *px = [ink, ink, ink, 255];
                    } else if x >= left - margin && y >= top - margin {
                        *px = [0, 0, 0, 0];
                    }
                }
            }
            if let Some(m) = minutes {
                draw_minutes(pixels.as_chunks_mut::<4>().0, size as usize, ink, m);
            }
            SetDIBits(Some(dc), info.hbmColor, 0, size as u32, pixels.as_ptr().cast(), &bmi, DIB_RGB_COLORS);
        }
        ReleaseDC(None, dc);
        let made = (read > 0).then(|| CreateIconIndirect(&info).ok()).flatten();
        let _ = DeleteObject(HGDIOBJ(info.hbmColor.0));
        let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));
        made
    };
    match white_icon {
        Some(w) => {
            unsafe {
                let _ = DestroyIcon(icon);
            }
            Some(w)
        }
        None => Some(icon),
    }
}

fn copy_into(dst: &mut [u16], text: &str) {
    let wide: Vec<u16> = text.encode_utf16().take(dst.len() - 1).collect();
    dst[..wide.len()].copy_from_slice(&wide);
    dst[wide.len()] = 0;
}

pub struct Tray {
    hwnd: HWND,
    icons: Vec<HICON>,
    /// The icon with a focus session's minutes on it, made as they change:
    /// for which icon in `icons`, and how many minutes.
    with_minutes: Option<(usize, u32, HICON)>,
    white: bool,
    shown: Option<(usize, Option<u32>, String)>,
    added: bool,
}

impl Tray {
    pub fn new(hwnd: HWND) -> Self {
        let mut tray = Self { hwnd, icons: Vec::new(), with_minutes: None, white: false, shown: None, added: false };
        tray.load_icons();
        tray
    }

    fn load_icons(&mut self) {
        for i in self.icons.drain(..).chain(self.with_minutes.take().map(|(_, _, i)| i)) {
            unsafe {
                let _ = DestroyIcon(i);
            }
        }
        let white = !light_taskbar();
        self.white = white;
        // The glyphs, then the same with each mix of the two marks (see
        // `index`): the update dot, Presenter Mode's screen, both.
        self.icons = [(false, false), (true, false), (false, true), (true, true)]
            .iter()
            .flat_map(|&(dot, screen)| GLYPHS.iter().filter_map(move |png| icon(png, white, dot, screen, None)))
            .collect();
        if self.icons.len() != 4 * GLYPHS.len() {
            log::warn!("tray icons could not be loaded");
        }
    }

    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.hwnd, uID: ICON_ID, ..Default::default() }
    }

    /// Show `glyph` with `tip`, adding the icon if it isn't there yet;
    /// with the update dot when `dot`, Presenter Mode's screen when
    /// `presenting`, and a focus session's `minutes` left.
    pub fn update(&mut self, glyph: usize, dot: bool, presenting: bool, minutes: Option<u32>, tip: &str) {
        self.show(index(glyph, dot, presenting), minutes, tip);
    }

    /// The icon at `glyph` in `icons`, with `minutes` on it: made once
    /// for each new number.
    fn with_minutes(&mut self, glyph: usize, minutes: u32) -> Option<HICON> {
        if let Some((g, m, icon)) = self.with_minutes
            && g == glyph
            && m == minutes
        {
            return Some(icon);
        }
        let n = GLYPHS.len();
        let (dot, screen) = ((glyph / n) & 1 == 1, (glyph / n) & 2 == 2);
        let made = icon(GLYPHS[glyph % n], self.white, dot, screen, Some(minutes))?;
        if let Some((_, _, old)) = self.with_minutes.replace((glyph, minutes, made)) {
            unsafe {
                let _ = DestroyIcon(old);
            }
        }
        Some(made)
    }

    /// Show the icon at `glyph` (a place in `icons`, marks counted), with
    /// `minutes` on it if any, and `tip`.
    fn show(&mut self, glyph: usize, minutes: Option<u32>, tip: &str) {
        if self.added && self.shown.as_ref().is_some_and(|(g, m, t)| *g == glyph && *m == minutes && t == tip) {
            return;
        }
        let mut nid = self.data();
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        nid.uCallbackMessage = WM_TRAY;
        let plain = self.icons.get(glyph).copied();
        nid.hIcon = minutes.and_then(|m| self.with_minutes(glyph, m)).or(plain).unwrap_or_default();
        copy_into(&mut nid.szTip, tip);
        unsafe {
            if self.added {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
            } else if Shell_NotifyIconW(NIM_ADD, &nid).as_bool()
                // Windows also announces a new taskbar when the old one is
                // still there, with our icon on it: then adding fails, and
                // the icon only needs updating.
                || Shell_NotifyIconW(NIM_MODIFY, &nid).as_bool()
            {
                nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                let _ = Shell_NotifyIconW(NIM_SETVERSION, &nid);
                self.added = true;
            } else {
                log::warn!("could not add the tray icon");
            }
        }
        self.shown = Some((glyph, minutes, tip.to_string()));
    }

    /// A short notification from the icon (Guest Lock's "Locked" and
    /// "Unlocked"). Windows decides how long it shows, and may leave it in
    /// the notification centre.
    pub fn notify(&self, title: &str, text: &str) {
        if !self.added {
            return;
        }
        let mut nid = self.data();
        nid.uFlags = NIF_INFO;
        nid.dwInfoFlags = NIIF_NONE;
        copy_into(&mut nid.szInfoTitle, title);
        copy_into(&mut nid.szInfo, text);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    /// Explorer restarted (the taskbar is new), or the theme changed: add
    /// the icon again, with glyphs for the taskbar's colour.
    pub fn recreate(&mut self) {
        self.added = false;
        self.load_icons();
        if let Some((g, m, t)) = self.shown.take() {
            self.show(g, m, &t);
        }
    }

    /// The taskbar may have changed colour: reload the glyphs and show
    /// the current one again.
    pub fn refresh(&mut self) {
        self.load_icons();
        if let Some((g, m, t)) = self.shown.take() {
            self.show(g, m, &t);
        }
    }

    pub fn remove(&mut self) {
        if self.added {
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &self.data());
            }
            self.added = false;
        }
    }
}

/// One item of the tray menu.
pub enum Item {
    Text(String),
    Action { id: u32, label: String, enabled: bool, checked: bool },
    /// A menu of its own that opens beside this item.
    Menu { label: String, items: Vec<Item>, enabled: bool },
    Separator,
}

/// Add `items` to `menu`. A submenu belongs to its parent, which destroys
/// it with itself.
unsafe fn fill(menu: HMENU, items: &[Item]) {
    for item in items {
        let _ = unsafe {
            match item {
                Item::Text(text) => AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, &HSTRING::from(text.as_str())),
                Item::Separator => AppendMenuW(menu, MF_SEPARATOR, 0, None),
                Item::Action { id, label, enabled, checked } => {
                    let mut flags = MF_STRING;
                    if !enabled {
                        flags |= MF_GRAYED;
                    }
                    if *checked {
                        flags |= MF_CHECKED;
                    }
                    AppendMenuW(menu, flags, *id as usize, &HSTRING::from(label.as_str()))
                }
                Item::Menu { label, items, enabled } => {
                    let Ok(sub) = CreatePopupMenu() else { continue };
                    fill(sub, items);
                    let flags = if *enabled { MF_POPUP } else { MF_POPUP | MF_GRAYED };
                    AppendMenuW(menu, flags, sub.0 as usize, &HSTRING::from(label.as_str()))
                }
            }
        };
    }
}

/// Show `items` at the pointer and return the chosen item's ID. Call it
/// without holding the controller: the menu runs a message loop.
pub fn pop_menu(hwnd: HWND, items: &[Item]) -> Option<u32> {
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        fill(menu, items);
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        // The menu closes on a click elsewhere only if its window is in
        // front (a documented quirk of notification-area menus).
        let _ = SetForegroundWindow(hwnd);
        let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, at.x, at.y, None, hwnd, None);
        let _ = PostMessageW(Some(hwnd), WM_NULL, Default::default(), Default::default());
        let _ = DestroyMenu(menu);
        (chosen.0 != 0).then_some(chosen.0 as u32)
    }
}
