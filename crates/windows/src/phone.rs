//! The phone remote on Windows (ADR-037): where a phone finds this PC, the
//! networks it is on, Windows Firewall, and the listener's hand-off to the
//! main thread. Pairing, keys, the page and the HTTP server are
//! `focal_core::phone`.
//!
//! Windows Firewall blocks a program that listens without a rule, and on
//! most PCs asks about it; a standard user's Cancel there leaves a block
//! rule for good. So Focal listens only once its own rule exists: one rule
//! for focal.exe, its port, the local subnet and Private networks, added by
//! `focal.exe --firewall add` with Windows' administrator prompt, after the
//! Phone page has said why. Public and domain networks are left closed:
//! the page says how to mark a home network Private.
//!
//! Windows answers for its own `<name>.local` (mDNS), so the QR code names
//! the PC as on the Mac, and Focal never advertises anything itself.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use focal_core::phone::http::{Handler, Networks, Server};
use windows::Win32::Foundation::{HWND, LPARAM, VARIANT_TRUE, WPARAM};
use windows::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses,
    IP_ADAPTER_ADDRESSES_LH,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::NetworkManagement::WindowsFirewall::{
    INetFwPolicy2, INetFwRule, NET_FW_ACTION_ALLOW, NET_FW_IP_PROTOCOL_TCP, NET_FW_MODIFY_STATE_OK, NET_FW_PROFILE2_PRIVATE,
    NET_FW_RULE_DIR_IN, NetFwPolicy2, NetFwRule,
};
use windows::Win32::Networking::NetworkListManager::{
    INetworkConnection, INetworkListManager, NLM_NETWORK_CATEGORY_DOMAIN_AUTHENTICATED, NLM_NETWORK_CATEGORY_PUBLIC,
    NetworkListManager,
};
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::SystemInformation::{ComputerNameDnsHostname, GetComputerNameExW};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use windows::core::{BSTR, PWSTR};

/// A call from a phone for the main thread; `lparam` is a `Box<Call>`.
pub const WM_PHONE: u32 = WM_APP + 6;

/// The name of Focal's rule in Windows Firewall.
pub const RULE: &str = "Focal phone remote";

/// How long the main thread may take to answer a phone.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(5);
const BUSY: &str = r#"{"ok":false,"error":"busy","message":"Focal is busy; try again."}"#;

/// One call from a phone on its way to the main thread.
pub struct Call {
    pub path: String,
    pub body: Vec<u8>,
    pub peer: IpAddr,
    pub reply: Sender<(u16, String)>,
}

fn post(main: isize, call: Box<Call>) {
    let ptr = Box::into_raw(call);
    if unsafe { PostMessageW(Some(HWND(main as *mut _)), WM_PHONE, WPARAM(0), LPARAM(ptr as isize)) }.is_err() {
        drop(unsafe { Box::from_raw(ptr) });
    }
}

/// The call a `WM_PHONE` message carries.
///
/// # Safety
/// `lparam` must come from a `WM_PHONE` message posted here, and be taken
/// only once.
pub unsafe fn take(lparam: LPARAM) -> Box<Call> {
    unsafe { Box::from_raw(lparam.0 as *mut Call) }
}

/// Post `call` again: the controller was busy.
pub fn retry(main: HWND, call: Box<Call>) {
    post(main.0 as isize, call);
}

/// Start listening, handing API calls to `main` as `WM_PHONE` messages.
pub fn start(main: HWND) -> std::io::Result<Server> {
    let main = main.0 as isize;
    let handler: Handler = Arc::new(move |path: &str, body: &[u8], peer: IpAddr| {
        let (tx, rx) = mpsc::channel();
        post(main, Box::new(Call { path: path.to_string(), body: body.to_vec(), peer, reply: tx }));
        rx.recv_timeout(ANSWER_TIMEOUT).unwrap_or_else(|_| (503, BUSY.into()))
    });
    let networks: Networks = Arc::new(networks);
    Server::start(focal_core::phone::port(), handler, networks)
}

/// The PC's name as Windows shows it (Settings › System › About), e.g.
/// `DESKTOP-4F2K9QD`.
pub fn computer_name() -> Option<String> {
    let mut buf = [0u16; 256];
    let mut len = buf.len() as u32;
    unsafe { GetComputerNameExW(ComputerNameDnsHostname, Some(PWSTR(buf.as_mut_ptr())), &mut len) }.ok()?;
    let name = String::from_utf16_lossy(&buf[..len as usize]);
    (!name.is_empty()).then_some(name)
}

/// The name a phone finds this PC by: Windows answers mDNS queries for
/// its own `<name>.local`.
pub fn host_name() -> Option<String> {
    computer_name().map(|n| format!("{}.local", n.to_ascii_lowercase()))
}

/// A network adapter that is up, with its addresses.
struct Adapter {
    /// Its GUID, as `{…}`, which the network list knows it by.
    guid: String,
    /// IANA interface type: 71 is Wi-Fi, 6 Ethernet, 24 loopback.
    kind: u32,
    /// Has a default gateway: a real network, not a virtual switch.
    gateway: bool,
    addresses: Vec<(IpAddr, u8)>,
}

const IF_TYPE_ETHERNET: u32 = 6;
const IF_TYPE_LOOPBACK: u32 = 24;
const IF_TYPE_WIFI: u32 = 71;

fn adapters() -> Vec<Adapter> {
    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    // u64s, for the structures' alignment.
    let mut buf: Vec<u64> = vec![0; 2048];
    for _ in 0..4 {
        let mut size = (buf.len() * 8) as u32;
        let first = buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        match unsafe { GetAdaptersAddresses(u32::from(AF_UNSPEC.0), flags, None, Some(first), &mut size) } {
            0 => return unsafe { read_adapters(first) },
            // ERROR_BUFFER_OVERFLOW: try again with the size it asked for.
            111 => buf = vec![0; (size as usize).div_ceil(8) + 64],
            e => {
                log::debug!("phone: GetAdaptersAddresses failed ({e})");
                return Vec::new();
            }
        }
    }
    Vec::new()
}

/// # Safety
/// `first` is the list GetAdaptersAddresses filled in.
unsafe fn read_adapters(first: *const IP_ADAPTER_ADDRESSES_LH) -> Vec<Adapter> {
    let mut out = Vec::new();
    let mut at = first;
    while !at.is_null() {
        let a = unsafe { &*at };
        at = a.Next;
        if a.OperStatus != IfOperStatusUp || a.IfType == IF_TYPE_LOOPBACK {
            continue;
        }
        let guid = unsafe { a.AdapterName.to_string() }.unwrap_or_default();
        let mut addresses = Vec::new();
        let mut u = a.FirstUnicastAddress;
        while !u.is_null() {
            let unicast = unsafe { &*u };
            u = unicast.Next;
            if let Some(ip) = unsafe { socket_ip(unicast.Address.lpSockaddr.cast(), unicast.Address.iSockaddrLength) } {
                addresses.push((ip, unicast.OnLinkPrefixLength));
            }
        }
        out.push(Adapter { guid, kind: a.IfType, gateway: !a.FirstGatewayAddress.is_null(), addresses });
    }
    out
}

/// The address in a `SOCKADDR_IN` or `SOCKADDR_IN6`, read as bytes: the
/// family (2 bytes), the port (2), then IPv4's 4 bytes, or IPv6's flow
/// info (4) and 16 bytes.
///
/// # Safety
/// `p` points at `len` readable bytes.
unsafe fn socket_ip(p: *const u8, len: i32) -> Option<IpAddr> {
    if p.is_null() || len < 8 {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(p, len as usize) };
    let family = u16::from_ne_bytes([bytes[0], bytes[1]]);
    if family == AF_INET.0 {
        Some(IpAddr::V4(Ipv4Addr::new(bytes[4], bytes[5], bytes[6], bytes[7])))
    } else if family == AF_INET6.0 && bytes.len() >= 24 {
        let octets: [u8; 16] = bytes[8..24].try_into().ok()?;
        Some(IpAddr::V6(Ipv6Addr::from(octets)))
    } else {
        None
    }
}

/// The networks this PC is on, as (its address, prefix length).
fn networks() -> Vec<(IpAddr, u8)> {
    adapters().into_iter().flat_map(|a| a.addresses).filter(|(ip, _)| !ip.is_loopback()).collect()
}

/// The adapter a phone most likely shares: one with a gateway, Wi-Fi
/// first, then Ethernet, then any (a virtual switch, such as WSL's, has
/// no gateway), with an IPv4 address that isn't link-local.
fn home_adapter() -> Option<(Adapter, Ipv4Addr)> {
    let v4 = |a: &Adapter| {
        a.addresses.iter().find_map(|(ip, _)| match ip {
            IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_link_local() => Some(*v4),
            _ => None,
        })
    };
    let all = adapters();
    let rank = |a: &Adapter| match (a.gateway, a.kind) {
        (true, IF_TYPE_WIFI) => 0,
        (true, IF_TYPE_ETHERNET) => 1,
        (true, _) => 2,
        _ => 3,
    };
    let best = all.into_iter().filter(|a| v4(a).is_some()).min_by_key(rank)?;
    let ip = v4(&best)?;
    Some((best, ip))
}

/// This PC's IPv4 address on its network, to show beside the QR code.
pub fn address() -> Option<String> {
    home_adapter().map(|(_, ip)| ip.to_string())
}

/// Why a phone on the network may not get through to Focal, as Windows
/// is set up now. Checked without administrator rights.
#[derive(Clone, Debug, PartialEq)]
pub enum Reach {
    /// Nothing in the way, as far as Windows says.
    Open,
    /// Windows Firewall is on and Focal has no rule yet.
    NeedsRule,
    /// The network is Public (named), where the rule doesn't apply.
    Public(String),
    /// A work (domain) network, where the rule doesn't apply either.
    Domain(String),
    /// A policy (Group Policy or the organisation's device management)
    /// makes Windows Firewall ignore rules made on this PC.
    Policy,
}

fn policy() -> windows::core::Result<INetFwPolicy2> {
    unsafe { CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER) }
}

/// Whether Windows Firewall is on for Private networks.
fn firewall_on() -> bool {
    policy().and_then(|p| unsafe { p.get_FirewallEnabled(NET_FW_PROFILE2_PRIVATE) }).map_or(true, |on| on == VARIANT_TRUE)
}

/// Whether Focal's rule is there, for this program and port, and on.
pub fn rule_ready() -> bool {
    let check = || -> windows::core::Result<bool> {
        let rule = unsafe { policy()?.Rules()?.Item(&BSTR::from(RULE))? };
        let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
        unsafe {
            Ok(rule.ApplicationName()?.to_string().eq_ignore_ascii_case(&exe)
                && rule.Enabled()? == VARIANT_TRUE
                && rule.Action()? == NET_FW_ACTION_ALLOW
                && rule.LocalPorts()? == focal_core::phone::port().to_string().as_str())
        }
    };
    check().unwrap_or(false)
}

/// Whether there is a rule named Focal's at all, for any program: what
/// turning the remote off offers to remove.
pub fn rule_exists() -> bool {
    policy().and_then(|p| unsafe { p.Rules()?.Item(&BSTR::from(RULE)) }).is_ok()
}

/// What stands between a phone and Focal. Without Windows Firewall (a
/// third-party one replaced it) Focal can't tell, and says nothing.
pub fn reach() -> Reach {
    if !firewall_on() {
        return Reach::Open;
    }
    if !rule_ready() {
        return Reach::NeedsRule;
    }
    match network_category() {
        Some((name, c)) if c == NLM_NETWORK_CATEGORY_PUBLIC => return Reach::Public(name),
        Some((name, c)) if c == NLM_NETWORK_CATEGORY_DOMAIN_AUTHENTICATED => return Reach::Domain(name),
        _ => {}
    }
    match policy().and_then(|p| unsafe { p.LocalPolicyModifyState() }) {
        Ok(state) if state != NET_FW_MODIFY_STATE_OK => Reach::Policy,
        _ => Reach::Open,
    }
}

/// Whether Focal may listen: its rule is there, or Windows Firewall is off
/// for Private networks. Listening without a rule would make Windows ask
/// about Focal, and a Cancel there blocks it for good.
pub fn may_listen() -> bool {
    !firewall_on() || rule_ready()
}

/// The name and category of the network the phone most likely shares.
fn network_category() -> Option<(String, windows::Win32::Networking::NetworkListManager::NLM_NETWORK_CATEGORY)> {
    let (adapter, _) = home_adapter()?;
    let list: INetworkListManager = unsafe { CoCreateInstance(&NetworkListManager, None, CLSCTX_INPROC_SERVER) }.ok()?;
    let connections = unsafe { list.GetNetworkConnections() }.ok()?;
    loop {
        let mut one: [Option<INetworkConnection>; 1] = [None];
        let mut fetched = 0u32;
        if unsafe { connections.Next(&mut one, Some(&mut fetched)) }.is_err() || fetched == 0 {
            return None;
        }
        let connection = one[0].take()?;
        let Ok(id) = (unsafe { connection.GetAdapterId() }) else { continue };
        if !format!("{{{id:?}}}").eq_ignore_ascii_case(&adapter.guid) {
            continue;
        }
        let network = unsafe { connection.GetNetwork() }.ok()?;
        let name = unsafe { network.GetName() }.map(|n| n.to_string()).unwrap_or_default();
        let category = unsafe { network.GetCategory() }.ok()?;
        return Some((name, category));
    }
}

/// `focal.exe --firewall add|remove`, run with administrator rights: add
/// Focal's rule (replacing an old one, e.g. for a program that moved), or
/// remove it. The exit code says whether it worked.
pub fn firewall(what: &str) -> i32 {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let done = match what {
        "add" => add_rule(),
        "remove" => remove_rule(),
        _ => {
            eprintln!("focal: --firewall takes add or remove");
            return 2;
        }
    };
    match done {
        Ok(()) => {
            log::info!("phone: firewall rule {}", if what == "add" { "added" } else { "removed" });
            0
        }
        Err(e) => {
            log::error!("phone: could not {what} the firewall rule: {e}");
            1
        }
    }
}

fn add_rule() -> windows::core::Result<()> {
    let rules = unsafe { policy()?.Rules()? };
    let name = BSTR::from(RULE);
    // Rules are found by name: drop any old one first.
    while unsafe { rules.Item(&name) }.is_ok() {
        unsafe { rules.Remove(&name)? };
    }
    let exe = std::env::current_exe().map_err(|e| windows::core::Error::new(windows::core::HRESULT(-1), e.to_string()))?;
    let rule: INetFwRule = unsafe { CoCreateInstance(&NetFwRule, None, CLSCTX_INPROC_SERVER)? };
    unsafe {
        rule.SetName(&name)?;
        rule.SetDescription(&BSTR::from("Lets a phone you paired in Focal's settings reach Focal, on private networks only."))?;
        rule.SetGrouping(&BSTR::from("Focal"))?;
        rule.SetApplicationName(&BSTR::from(exe.display().to_string()))?;
        rule.SetProtocol(NET_FW_IP_PROTOCOL_TCP.0)?;
        rule.SetLocalPorts(&BSTR::from(focal_core::phone::port().to_string()))?;
        rule.SetRemoteAddresses(&BSTR::from("LocalSubnet"))?;
        rule.SetDirection(NET_FW_RULE_DIR_IN)?;
        rule.SetProfiles(NET_FW_PROFILE2_PRIVATE.0)?;
        rule.SetAction(NET_FW_ACTION_ALLOW)?;
        rule.SetEnabled(VARIANT_TRUE)?;
        rules.Add(&rule)
    }
}

fn remove_rule() -> windows::core::Result<()> {
    let rules = unsafe { policy()?.Rules()? };
    let name = BSTR::from(RULE);
    while unsafe { rules.Item(&name) }.is_ok() {
        unsafe { rules.Remove(&name)? };
    }
    Ok(())
}
