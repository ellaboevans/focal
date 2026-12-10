//! The phone remote on macOS (ADR-037): where a phone finds this Mac, the
//! networks it is on, the QR code, and the listener's lifecycle. Pairing,
//! keys, the page and the HTTP server are `focal_core::phone`.
//!
//! No Local Network prompt: accepting connections needs no permission
//! (TN3179). Focal neither browses nor advertises with Bonjour; the phone
//! learns the address from the QR code, and macOS already answers for the
//! Mac's own `.local` name.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Arc;

use dispatch2::DispatchQueue;
use objc2_core_foundation::CFRetained;
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGImage, CGImageAlphaInfo,
};
use objc2_system_configuration::SCDynamicStore;

use focal_core::phone::http::{Handler, Networks, Server};

/// Answers an API call on the main thread: its path, body and the address
/// it came from, to a status and JSON.
pub type Api = fn(&str, &[u8], IpAddr) -> Option<(u16, String)>;

/// Start listening, handing API calls to `api` on the main thread.
pub fn start(api: Api) -> std::io::Result<Server> {
    let handler: Handler = Arc::new(move |path: &str, body: &[u8], peer: IpAddr| {
        let (path, body) = (path.to_string(), body.to_vec());
        let (tx, rx) = std::sync::mpsc::channel();
        DispatchQueue::main().exec_sync(move || {
            let _ = tx.send(api(&path, &body, peer));
        });
        match rx.recv() {
            Ok(Some(reply)) => reply,
            _ => (
                503,
                r#"{"ok":false,"error":"busy","message":"Focal is busy; try again."}"#.into(),
            ),
        }
    });
    let networks: Networks = Arc::new(networks);
    Server::start(focal_core::phone::port(), handler, networks)
}

/// The Mac's Bonjour name with `.local` (System Settings › General ›
/// Sharing › Local hostname), e.g. `Evans-MacBook-Pro.local`.
pub fn host_name() -> Option<String> {
    let name = SCDynamicStore::local_host_name(None)?.to_string();
    (!name.is_empty()).then(|| format!("{name}.local"))
}

/// The Mac's name as the person set it (System Settings › General ›
/// About), e.g. "Evans's MacBook Pro".
pub fn computer_name() -> Option<String> {
    let name = unsafe { SCDynamicStore::computer_name(None, std::ptr::null_mut()) }?.to_string();
    (!name.is_empty()).then_some(name)
}

/// The networks this Mac is on, as (its address, prefix length), and its
/// first IPv4 address on Wi-Fi or Ethernet, to show beside the QR code.
fn interfaces() -> Vec<(String, IpAddr, u8)> {
    let mut out = Vec::new();
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut list) } != 0 {
        return out;
    }
    let mut at = list;
    while !at.is_null() {
        let ifa = unsafe { &*at };
        at = ifa.ifa_next;
        let up = ifa.ifa_flags & (libc::IFF_UP as u32) != 0;
        if !up || ifa.ifa_addr.is_null() || ifa.ifa_netmask.is_null() {
            continue;
        }
        let name = unsafe { std::ffi::CStr::from_ptr(ifa.ifa_name) }
            .to_string_lossy()
            .into_owned();
        match i32::from(unsafe { (*ifa.ifa_addr).sa_family }) {
            libc::AF_INET => {
                let a: libc::sockaddr_in = unsafe { copy_sockaddr(ifa.ifa_addr) };
                let m: libc::sockaddr_in = unsafe { copy_sockaddr(ifa.ifa_netmask) };
                let ip = Ipv4Addr::from(u32::from_be(a.sin_addr.s_addr));
                out.push((
                    name,
                    IpAddr::V4(ip),
                    u32::from_be(m.sin_addr.s_addr).count_ones() as u8,
                ));
            }
            libc::AF_INET6 => {
                let a: libc::sockaddr_in6 = unsafe { copy_sockaddr(ifa.ifa_addr) };
                let m: libc::sockaddr_in6 = unsafe { copy_sockaddr(ifa.ifa_netmask) };
                let len = m
                    .sin6_addr
                    .s6_addr
                    .iter()
                    .map(|b| b.count_ones())
                    .sum::<u32>() as u8;
                out.push((name, IpAddr::V6(Ipv6Addr::from(a.sin6_addr.s6_addr)), len));
            }
            _ => {}
        }
    }
    unsafe { libc::freeifaddrs(list) };
    out
}

/// A copy of the socket address at `p`, as a `T`. BSD may shorten a
/// netmask's address to its significant bytes (`sa_len`), so only those
/// are read and the rest are zero.
unsafe fn copy_sockaddr<T>(p: *const libc::sockaddr) -> T {
    let mut out = std::mem::MaybeUninit::<T>::zeroed();
    let len = usize::from(unsafe { (*p).sa_len }).min(size_of::<T>());
    unsafe {
        std::ptr::copy_nonoverlapping(p.cast::<u8>(), out.as_mut_ptr().cast::<u8>(), len);
        out.assume_init()
    }
}

fn networks() -> Vec<(IpAddr, u8)> {
    interfaces()
        .into_iter()
        .filter(|(_, ip, _)| !ip.is_loopback())
        .map(|(_, ip, len)| (ip, len))
        .collect()
}

/// This Mac's IPv4 address on its network, preferring Wi-Fi or Ethernet
/// (`en…`) over VPNs and bridges.
pub fn address() -> Option<String> {
    let all = interfaces();
    let v4 = |prefix: &str| {
        all.iter().find_map(|(name, ip, _)| match ip {
            IpAddr::V4(v4)
                if name.starts_with(prefix) && !v4.is_loopback() && !v4.is_link_local() =>
            {
                Some(v4.to_string())
            }
            _ => None,
        })
    };
    v4("en").or_else(|| v4(""))
}

/// `text` as a QR code: one pixel per module with a four-module margin,
/// black on white, to be scaled up without smoothing.
pub fn qr_image(text: &str) -> Option<CFRetained<CGImage>> {
    let (width, dark) = focal_core::phone::qr_modules(text)?;
    const MARGIN: usize = 4;
    let n = width + 2 * MARGIN;
    let mut px = vec![255u8; n * n * 4];
    for y in 0..width {
        for x in 0..width {
            if dark[y * width + x] {
                let i = ((y + MARGIN) * n + x + MARGIN) * 4;
                px[i..i + 3].fill(0);
            }
        }
    }
    let space = CGColorSpace::new_device_rgb()?;
    let ctx = unsafe {
        CGBitmapContextCreate(
            px.as_mut_ptr().cast(),
            n,
            n,
            8,
            n * 4,
            Some(&space),
            CGImageAlphaInfo::PremultipliedLast.0,
        )
    }?;
    CGBitmapContextCreateImage(Some(&ctx))
}
