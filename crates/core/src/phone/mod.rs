//! Control Focal from a phone on the same network (ADR-037).
//!
//! Pairing: More settings shows a QR code holding Focal's address and a
//! one-time secret, in the URL's fragment (`#p=…`), which browsers never
//! send. The phone opens the page Focal serves (`http.rs`, `page.html`),
//! makes a random nonce and derives its key from the secret and the nonce.
//! It proves it has the key, and the panel asks "Allow?" with a four-digit
//! code that both screens show. Someone watching the network sees the nonce
//! and the proof, never the secret, so cannot work out the key.
//!
//! Commands: every request carries the device's ID, a counter that only
//! goes up, and a sealed box (`ops.rs`): what to do, encrypted and
//! authenticated under the device's key. The reply is sealed the same way,
//! so nothing about the Mac (the app in front, the ignore list) travels
//! readable over the network. A paired phone can do what the panel does
//! (`Op`), short of quitting Focal or turning the remote off.
//!
//! Everything here is pure: the adapter owns the listener and the clock.

pub mod http;
pub(crate) mod ops;

pub use ops::{Op, allowed, apply_set, state};

use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use hmac::{KeyInit, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The port Focal listens on while the phone remote is on.
pub const PORT: u16 = 7419;

/// The port in use: `PORT`, unless `FOCAL_PHONE_PORT` names another (for
/// development, or when something else has 7419).
pub fn port() -> u16 {
    std::env::var("FOCAL_PHONE_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .filter(|p| *p > 0)
        .unwrap_or(PORT)
}

/// How long a pairing code works, and how long an "Allow?" waits.
pub const PAIRING_TIME: Duration = Duration::from_secs(5 * 60);

/// How long an invite works (`Phone::invite`), in seconds.
const INVITE_SECS: u64 = 7 * 24 * 60 * 60;
/// An invite with less than this left is replaced, so one just put in an
/// address still has days to be used.
const INVITE_RENEW: u64 = 24 * 60 * 60;

/// How lately a paired place on a phone must have talked to Focal, from
/// the same network address, for another place on it to be linked without
/// a code (`Phone::link`).
pub const LINK_WINDOW: Duration = Duration::from_secs(10 * 60);

/// The most places kept for one phone (Safari, the Home Screen app, a
/// scanner's preview…). Past this the one unused longest is dropped: a
/// place whose storage iOS cleared never comes back to be removed.
const MAX_PLACES: usize = 6;

/// Wrong proofs a pairing code takes before it is withdrawn.
const MAX_FAILURES: u32 = 5;

/// How often, at most, the devices file is rewritten for counters and
/// "last used" alone. A crash loses at most this much of the counters, so
/// a command captured in that window could be replayed once after.
const SAVE_EVERY: Duration = Duration::from_secs(5);

/// Longest device name kept.
const MAX_NAME: usize = 40;

type HmacSha256 = hmac::Hmac<sha2::Sha256>;

/// A paired phone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    /// The shared key, as hex.
    key: String,
    /// Unix seconds.
    pub paired: u64,
    #[serde(default)]
    pub last_used: Option<u64>,
    /// The highest counter seen.
    #[serde(default)]
    counter: u64,
    /// The phone this belongs to, when it is another place on the same
    /// phone (Safari, the Home Screen app, a scanner's preview), paired
    /// with that phone's invite: the first device's ID. `None` for the
    /// first device itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    phone: Option<String>,
    /// A secret that pairs one more place on this phone (`Phone::invite`),
    /// as hex, and until when, in Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    invite: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    invite_until: Option<u64>,
    /// Where its last request came from, and when. Not saved.
    #[serde(skip)]
    seen: Option<(IpAddr, Instant)>,
}

impl Device {
    fn new(id: String, name: String, key: &[u8], paired: u64, phone: Option<String>) -> Self {
        Self {
            id,
            name,
            key: to_hex(key),
            paired,
            last_used: None,
            counter: 0,
            phone,
            invite: None,
            invite_until: None,
            seen: None,
        }
    }

    /// The phone this device is part of: its first device's ID.
    fn phone(&self) -> &str {
        self.phone.as_deref().unwrap_or(&self.id)
    }

    fn key(&self) -> Vec<u8> {
        from_hex(&self.key).unwrap_or_default()
    }
}

#[derive(Default, Serialize, Deserialize)]
struct DevicesFile {
    #[serde(default, rename = "device")]
    devices: Vec<Device>,
}

/// A phone that proved it scanned the code, waiting for Allow or Deny.
#[derive(Clone, Debug, PartialEq)]
pub struct Asking {
    pub id: String,
    pub name: String,
    pub code: String,
    key: Vec<u8>,
}

/// A pairing code on show.
struct Pairing {
    secret: [u8; 32],
    /// When it was shown, or when its request came in.
    since: Instant,
    failures: u32,
    request: Option<Asking>,
}

/// What the panel shows of the phone remote.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub pairing: Option<PairingView>,
    /// Name and when last used, as words.
    pub devices: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PairingView {
    /// The code is on show; its secret, as hex, for the QR code.
    Code(String),
    /// A phone asks to be allowed: its name and the check code.
    Asking { name: String, code: String },
}

/// Why a request from a phone was refused. The phone page shows these.
#[derive(Clone, Debug, PartialEq)]
pub enum Refusal {
    BadRequest(String),
    /// No pairing code is showing, or it ran out.
    NoPairing,
    /// No paired place on this phone has been in touch lately (`link`).
    NoPhone,
    /// Another phone is already waiting for Allow.
    Busy,
    /// The proof or MAC did not check out.
    BadProof,
    /// Paired, waiting for Allow on the Mac.
    Pending,
    Denied,
    /// Not (or no longer) a paired device.
    Unknown,
    /// The counter went backwards: a replay, or another tab's request.
    Replay,
    NotAllowed(String),
}

/// What the phone page calls this computer.
const COMPUTER: &str = if cfg!(windows) { "PC" } else { "Mac" };

impl Refusal {
    /// The HTTP status and the JSON body.
    pub fn reply(&self) -> (u16, Value) {
        let (code, kind, message) = match self {
            Refusal::BadRequest(m) => (400, "bad-request", m.clone()),
            // Not an error to the browser: an unpaired page asks this on every
            // load, and a failed request would fill its console.
            Refusal::NoPhone => (
                200,
                "no-phone",
                "This phone isn't paired with Focal yet.".into(),
            ),
            Refusal::NoPairing => (
                410,
                "no-pairing",
                format!("That pairing code has run out. Show a new one in Focal's settings on your {COMPUTER}."),
            ),
            Refusal::Busy => (
                409,
                "busy",
                format!("Another phone is pairing. Allow or deny it on your {COMPUTER} first."),
            ),
            Refusal::BadProof => (
                401,
                "bad-proof",
                format!("That didn't check out. Scan the code on your {COMPUTER} again."),
            ),
            Refusal::Pending => (
                202,
                "pending",
                format!("Waiting for you to click Allow on your {COMPUTER}."),
            ),
            Refusal::Denied => (403, "denied", format!("Pairing was denied on your {COMPUTER}.")),
            Refusal::Unknown => (
                401,
                "unknown",
                "This phone isn't paired with Focal any more. Pair it again from Focal's settings."
                    .into(),
            ),
            Refusal::Replay => (
                409,
                "replay",
                "That command was out of order; try again.".into(),
            ),
            Refusal::NotAllowed(why) => (403, "not-allowed", why.clone()),
        };
        (
            code,
            json!({ "ok": false, "error": kind, "message": message }),
        )
    }
}

/// A request that checked out: the device it came from and what it asks.
#[derive(Debug, PartialEq)]
pub struct Authorised {
    pub device: String,
    pub op: Op,
    n: u64,
    key: Vec<u8>,
}

impl Authorised {
    /// The answer, sealed for the phone: `body` is what it asked for or
    /// why not, with the state.
    pub fn reply(&self, body: &Value) -> (u16, Value) {
        let (sealed, mac) = ops::seal(
            &self.key,
            ops::TO_PHONE,
            &self.device,
            self.n,
            body.to_string().as_bytes(),
        );
        (200, json!({ "ok": true, "box": sealed, "mac": mac }))
    }
}

/// The paired devices and any pairing in progress.
pub struct Phone {
    path: PathBuf,
    devices: Vec<Device>,
    pairing: Option<Pairing>,
    /// IDs denied lately, so their phones can be told.
    denied: Vec<String>,
    dirty: bool,
    saved_at: Option<Instant>,
}

impl Phone {
    /// The devices in `path`; none if it is missing or unreadable.
    pub fn load(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let devices = match std::fs::read_to_string(&path) {
            Ok(text) => match toml::from_str::<DevicesFile>(&text) {
                Ok(f) => f
                    .devices
                    .into_iter()
                    .filter(|d| from_hex(&d.key).is_some_and(|k| k.len() == 32))
                    .collect(),
                Err(e) => {
                    log::warn!("phone: could not read {}: {e}", path.display());
                    Vec::new()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => {
                log::warn!("phone: could not read {}: {e}", path.display());
                Vec::new()
            }
        };
        Self {
            path,
            devices,
            pairing: None,
            denied: Vec::new(),
            dirty: false,
            saved_at: None,
        }
    }

    pub fn devices(&self) -> &[Device] {
        &self.devices
    }

    /// Show a new pairing code, replacing any other. Returns its secret.
    pub fn start_pairing(&mut self, now: Instant) -> Result<[u8; 32], String> {
        let mut secret = [0u8; 32];
        getrandom::fill(&mut secret).map_err(|e| format!("no random numbers: {e}"))?;
        self.pairing = Some(Pairing {
            secret,
            since: now,
            failures: 0,
            request: None,
        });
        Ok(secret)
    }

    pub fn cancel_pairing(&mut self) {
        self.pairing = None;
    }

    /// When the pairing on show runs out, if one is.
    pub fn pairing_ends(&self) -> Option<Instant> {
        self.pairing.as_ref().map(|p| p.since + PAIRING_TIME)
    }

    fn live_pairing(&mut self, now: Instant) -> Option<&mut Pairing> {
        if self
            .pairing
            .as_ref()
            .is_some_and(|p| now >= p.since + PAIRING_TIME)
        {
            self.pairing = None;
        }
        self.pairing.as_mut()
    }

    /// A secret that pairs another place on the phone of device `id`
    /// without "Allow?". On iOS the scanner's preview, Safari and each Home
    /// Screen app keep separate storage, so a key saved in one is unknown
    /// to the others; the page keeps this invite in its address (the part
    /// after `#`, which never leaves the phone), so wherever the address is
    /// opened next pairs itself. One per device, good once, for a week;
    /// asking again gives the same one until it is used or nearly expired.
    /// `wall` is the time in Unix seconds.
    pub fn invite(&mut self, id: &str, wall: u64) -> Result<String, String> {
        let d = self
            .devices
            .iter_mut()
            .find(|d| d.id == id)
            .ok_or("this phone isn't paired")?;
        if let (Some(secret), Some(until)) = (&d.invite, d.invite_until)
            && until > wall + INVITE_RENEW
        {
            return Ok(secret.clone());
        }
        let secret = random_hex(32)?;
        d.invite = Some(secret.clone());
        d.invite_until = Some(wall + INVITE_SECS);
        self.save();
        Ok(secret)
    }

    /// A phone scanned the code: `nonce` and `name` from the phone, and
    /// `proof`, the HMAC of `"pair\n" + name` under the key they give.
    /// Returns the new device's ID, and whether it is paired already (it
    /// came with an invite); otherwise it waits for `allow`.
    pub fn pair(
        &mut self,
        nonce: &str,
        name: &str,
        proof: &str,
        now: Instant,
        wall: u64,
    ) -> Result<(String, bool), Refusal> {
        let nonce_ok = from_hex(nonce).is_some_and(|n| (16..=64).contains(&n.len()));
        if !nonce_ok || name.len() > 200 {
            return Err(Refusal::BadRequest(
                "expected a hex nonce and a name".into(),
            ));
        }
        let proves =
            |secret: &[u8]| verify(&pairing_key(secret, nonce), &format!("pair\n{name}"), proof);
        let invited = self
            .devices
            .iter()
            .position(|d| match (&d.invite, d.invite_until) {
                (Some(secret), Some(until)) => {
                    wall < until && from_hex(secret).is_some_and(|s| proves(&s))
                }
                _ => false,
            });
        if let Some(i) = invited {
            let inviter = &mut self.devices[i];
            let secret = from_hex(&inviter.invite.take().unwrap_or_default()).unwrap_or_default();
            inviter.invite_until = None;
            let phone = inviter.phone().to_string();
            let id = self
                .add_place(&phone, name, &pairing_key(&secret, nonce), wall)
                .map_err(Refusal::BadRequest)?;
            log::info!(
                "phone: \"{}\" paired another place on the phone (its invite)",
                self.name(&id).unwrap_or("?")
            );
            return Ok((id, true));
        }
        let Some(p) = self.live_pairing(now) else {
            return Err(Refusal::NoPairing);
        };
        if p.request.is_some() {
            return Err(Refusal::Busy);
        }
        let key = pairing_key(&p.secret, nonce);
        if !verify(&key, &format!("pair\n{name}"), proof) {
            p.failures += 1;
            if p.failures >= MAX_FAILURES {
                log::warn!("phone: {MAX_FAILURES} wrong pairing proofs; the code is withdrawn");
                self.pairing = None;
            }
            return Err(Refusal::BadProof);
        }
        let id = random_hex(8).map_err(Refusal::BadRequest)?;
        let code = check_code(&key);
        let name = clean_name(name);
        log::info!("phone: \"{name}\" asks to pair");
        p.request = Some(Asking {
            id: id.clone(),
            name,
            code,
            key,
        });
        // The person now has the whole time to answer.
        p.since = now;
        Ok((id, false))
    }

    /// Add a place to `phone` (a device ID), under the phone's name, and
    /// save. Returns the new device's ID.
    fn add_place(
        &mut self,
        phone: &str,
        name: &str,
        key: &[u8],
        wall: u64,
    ) -> Result<String, String> {
        let name = self
            .devices
            .iter()
            .find(|d| d.phone() == phone)
            .map_or_else(|| clean_name(name), |d| d.name.clone());
        // Room for it: drop the place unused longest, never-used ones first.
        while self.devices.iter().filter(|d| d.phone() == phone).count() >= MAX_PLACES {
            let oldest = self
                .devices
                .iter()
                .enumerate()
                .filter(|(_, d)| d.phone() == phone)
                .min_by_key(|(_, d)| (d.last_used.is_some(), d.last_used.unwrap_or(d.paired)))
                .map(|(i, _)| i);
            match oldest {
                Some(i) => drop(self.devices.remove(i)),
                None => break,
            }
        }
        let id = random_hex(8)?;
        self.devices.push(Device::new(
            id.clone(),
            name,
            key,
            wall,
            Some(phone.to_string()),
        ));
        self.save();
        Ok(id)
    }

    /// Link another place on a phone that is paired already, with no code
    /// at all: for when iOS opens Focal somewhere new (Safari from the
    /// scanner's preview, the Home Screen app) and the address arrives
    /// without its invite. Allowed only if a paired place has talked to
    /// Focal from the same network address (`peer`) within `LINK_WINDOW`:
    /// the phone is here, in use, now. Trusting an address alone would be
    /// weak, so it only ever adds to a phone someone allowed at the Mac,
    /// and only while that phone is in use.
    ///
    /// The key is agreed by X25519 (`public_hex` is the page's public key;
    /// Focal's is returned with the new device's ID), so listening to the
    /// network doesn't give it away.
    pub fn link(
        &mut self,
        peer: IpAddr,
        public_hex: &str,
        name: &str,
        now: Instant,
        wall: u64,
    ) -> Result<(String, String), Refusal> {
        let theirs: [u8; 32] = from_hex(public_hex)
            .and_then(|b| b.try_into().ok())
            .ok_or_else(|| Refusal::BadRequest("expected a public key".into()))?;
        if name.len() > 200 {
            return Err(Refusal::BadRequest("that name is too long".into()));
        }
        let phone = self
            .devices
            .iter()
            .filter(|d| {
                d.seen.is_some_and(|(ip, at)| {
                    ip == peer && now.saturating_duration_since(at) <= LINK_WINDOW
                })
            })
            .max_by_key(|d| d.seen.map(|(_, at)| at))
            .map(|d| d.phone().to_string())
            .ok_or(Refusal::NoPhone)?;
        let mut secret = [0u8; 32];
        getrandom::fill(&mut secret)
            .map_err(|e| Refusal::BadRequest(format!("no random numbers: {e}")))?;
        let ours = x25519_dalek::x25519(secret, x25519_dalek::X25519_BASEPOINT_BYTES);
        let shared = x25519_dalek::x25519(secret, theirs);
        // A key of small order gives all zeros: no secret at all.
        if shared == [0u8; 32] {
            return Err(Refusal::BadRequest("that public key can't be used".into()));
        }
        let ours_hex = to_hex(&ours);
        let key = link_key(&shared, public_hex, &ours_hex);
        let id = self
            .add_place(&phone, name, &key, wall)
            .map_err(Refusal::BadRequest)?;
        log::info!(
            "phone: \"{}\" linked another place on the phone (same address, in use)",
            self.name(&id).unwrap_or("?")
        );
        Ok((id, ours_hex))
    }

    /// Allow the phone waiting; `wall` is the time in Unix seconds.
    /// Returns its name.
    pub fn allow(&mut self, wall: u64) -> Option<String> {
        let request = self.pairing.take()?.request?;
        log::info!("phone: paired \"{}\"", request.name);
        self.devices.push(Device::new(
            request.id,
            request.name.clone(),
            &request.key,
            wall,
            None,
        ));
        self.save();
        Some(request.name)
    }

    /// Deny the phone waiting, and withdraw the code.
    pub fn deny(&mut self) {
        if let Some(r) = self.pairing.take().and_then(|p| p.request) {
            log::info!("phone: denied \"{}\"", r.name);
            self.denied.push(r.id);
            if self.denied.len() > 8 {
                self.denied.remove(0);
            }
        }
    }

    /// The paired phones, as the panel lists them: each with every place
    /// on it (`invite`), its name, and when any of them was last used.
    fn phones(&self) -> Vec<(&str, &str, Option<u64>)> {
        let mut phones: Vec<(&str, &str, Option<u64>)> = Vec::new();
        for d in &self.devices {
            match phones.iter_mut().find(|p| p.0 == d.phone()) {
                Some(p) => p.2 = p.2.max(d.last_used),
                None => phones.push((d.phone(), &d.name, d.last_used)),
            }
        }
        phones
    }

    /// Forget phone `i` (in the panel's order), every place on it.
    pub fn remove(&mut self, i: usize) {
        let Some((phone, name, _)) = self
            .phones()
            .get(i)
            .map(|(p, n, u)| (p.to_string(), n.to_string(), *u))
        else {
            return;
        };
        self.devices.retain(|d| d.phone() != phone);
        log::info!("phone: removed \"{name}\"");
        self.save();
    }

    pub fn remove_all(&mut self) {
        if !self.devices.is_empty() {
            self.devices.clear();
            log::info!("phone: removed every paired phone");
            self.save();
        }
    }

    /// Forget the phone that device `id` is part of, every place on it.
    pub fn remove_id(&mut self, id: &str) {
        let Some(phone) = self
            .devices
            .iter()
            .find(|d| d.id == id)
            .map(|d| d.phone().to_string())
        else {
            return;
        };
        if let Some(i) = self.phones().iter().position(|p| p.0 == phone) {
            self.remove(i);
        }
    }

    /// Check a request from a phone: who sent it, that its box is whole
    /// and theirs, that it is newer than the last, and that a phone may
    /// ask for what is in it. Marks the device used.
    pub fn authorise(
        &mut self,
        request: &Sealed,
        peer: IpAddr,
        now: Instant,
        wall: u64,
    ) -> Result<Authorised, Refusal> {
        let (id, counter, sealed, mac) = (
            request.id.as_str(),
            request.n,
            request.sealed.as_str(),
            request.mac.as_str(),
        );
        let Some(device) = self.devices.iter_mut().find(|d| d.id == id) else {
            let waiting = self
                .pairing
                .as_ref()
                .filter(|p| now < p.since + PAIRING_TIME)
                .and_then(|p| p.request.as_ref())
                .filter(|r| r.id == id);
            return Err(match waiting {
                Some(r) if ops::open(&r.key, ops::TO_MAC, id, counter, sealed, mac).is_some() => {
                    Refusal::Pending
                }
                Some(_) => Refusal::BadProof,
                None if self.denied.iter().any(|d| d == id) => Refusal::Denied,
                None => Refusal::Unknown,
            });
        };
        let key = device.key();
        let Some(plain) = ops::open(&key, ops::TO_MAC, id, counter, sealed, mac) else {
            return Err(Refusal::BadProof);
        };
        if counter <= device.counter {
            return Err(Refusal::Replay);
        }
        device.counter = counter;
        device.last_used = Some(wall);
        device.seen = Some((peer, now));
        self.dirty = true;
        let op: Op = serde_json::from_slice(&plain)
            .map_err(|e| Refusal::BadRequest(format!("could not read the request: {e}")))?;
        op.check().map_err(Refusal::NotAllowed)?;
        let device = device.id.clone();
        self.save_if_due(now);
        Ok(Authorised {
            device,
            op,
            n: counter,
            key,
        })
    }

    /// The name of device `id`, for the log.
    pub fn name(&self, id: &str) -> Option<&str> {
        self.devices
            .iter()
            .find(|d| d.id == id)
            .map(|d| d.name.as_str())
    }

    fn save_if_due(&mut self, now: Instant) {
        if self.dirty
            && self
                .saved_at
                .is_none_or(|t| now.duration_since(t) >= SAVE_EVERY)
        {
            self.save();
            self.saved_at = Some(now);
        }
    }

    /// Write the devices file now if anything is unsaved, e.g. as the
    /// remote is turned off.
    pub fn flush(&mut self) {
        if self.dirty {
            self.save();
        }
    }

    fn save(&mut self) {
        self.dirty = false;
        if let Err(e) = write_private(&self.path, &devices_text(&self.devices)) {
            log::error!("phone: could not save {}: {e}", self.path.display());
        }
    }

    /// What the panel shows. `wall` is the time in Unix seconds.
    pub fn view(&self, now: Instant, wall: u64) -> View {
        let pairing = self
            .pairing
            .as_ref()
            .filter(|p| now < p.since + PAIRING_TIME)
            .map(|p| match &p.request {
                Some(r) => PairingView::Asking {
                    name: r.name.clone(),
                    code: r.code.clone(),
                },
                None => PairingView::Code(to_hex(&p.secret)),
            });
        let devices = self
            .phones()
            .into_iter()
            .map(|(_, name, used)| (name.to_string(), last_used(used, wall)))
            .collect();
        View { pairing, devices }
    }
}

/// The file's text: a comment, then each device.
fn devices_text(devices: &[Device]) -> String {
    let body = toml::to_string(&DevicesFile {
        devices: devices.to_vec(),
    })
    .unwrap_or_default();
    let place = if cfg!(windows) { "Settings › Phone" } else { "More settings › Phone" };
    format!(
        "# Phones paired with Focal ({place}). Each key lets that phone\n\
         # control Focal on your network: remove phones in Focal, not by hand.\n\n{body}"
    )
}

/// Write `text` to `path` (temp file, then rename), readable only by the
/// user: it holds keys.
fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("toml.tmp");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    std::io::Write::write_all(&mut options.open(&tmp)?, text.as_bytes())?;
    std::fs::rename(&tmp, path)
}

/// Where the paired devices are kept: beside the settings file, never in
/// it, so a synced settings file doesn't pair a phone with every machine.
pub fn devices_path() -> PathBuf {
    crate::settings::default_path().with_file_name("phone-devices.toml")
}

/// The address the QR code opens: the page, with the secret in the
/// fragment (`host` is a name like `macbook.local`, or an address).
pub fn pairing_url(host: &str, secret_hex: &str) -> String {
    format!("http://{host}:{}/#p={secret_hex}", port())
}

/// `text` as a QR code: its width in modules and whether each is dark,
/// row by row. Medium error correction, which a phone camera reads easily
/// off a screen.
pub fn qr_modules(text: &str) -> Option<(usize, Vec<bool>)> {
    let code = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::M).ok()?;
    let dark = code
        .to_colors()
        .into_iter()
        .map(|c| c == qrcode::Color::Dark)
        .collect();
    Some((code.width(), dark))
}

/// The key a phone gets from the pairing secret and its nonce (hex).
fn pairing_key(secret: &[u8], nonce: &str) -> Vec<u8> {
    hmac(secret, &format!("focal-pair-1\n{nonce}")).to_vec()
}

/// The key a linked place gets (`Phone::link`): from the X25519 shared
/// secret and both public keys, as hex, the page's first.
fn link_key(shared: &[u8], page_public: &str, focal_public: &str) -> Vec<u8> {
    hmac(
        shared,
        &format!("focal-link-1\n{page_public}\n{focal_public}"),
    )
    .to_vec()
}

/// Four digits both screens show, so the person can see it is their phone.
fn check_code(key: &[u8]) -> String {
    let h = hmac(key, "code");
    let n = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) % 10_000;
    format!("{n:04}")
}

fn hmac(key: &[u8], message: &str) -> [u8; 32] {
    let mut m = <HmacSha256 as KeyInit>::new_from_slice(key).expect("HMAC takes any key length");
    m.update(message.as_bytes());
    m.finalize().into_bytes().into()
}

/// Whether `mac_hex` is the HMAC of `message` under `key`, compared in
/// constant time.
fn verify(key: &[u8], message: &str, mac_hex: &str) -> bool {
    let Some(mac) = from_hex(mac_hex) else {
        return false;
    };
    let mut m = <HmacSha256 as KeyInit>::new_from_slice(key).expect("HMAC takes any key length");
    m.update(message.as_bytes());
    m.verify_slice(&mac).is_ok()
}

fn random_hex(bytes: usize) -> Result<String, String> {
    let mut b = vec![0u8; bytes];
    getrandom::fill(&mut b).map_err(|e| format!("no random numbers: {e}"))?;
    Ok(to_hex(&b))
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

/// A name fit to show: printable, trimmed, not too long.
fn clean_name(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect();
    let name = name.trim();
    if name.is_empty() {
        "Phone".into()
    } else {
        name.to_string()
    }
}

/// "Used 5 minutes ago", "Not used yet".
fn last_used(used: Option<u64>, wall: u64) -> String {
    let Some(t) = used else {
        return "Not used yet".into();
    };
    let s = wall.saturating_sub(t);
    let ago = match s {
        0..60 => return "Used just now".into(),
        60..3600 => plural(s / 60, "minute"),
        3600..86_400 => plural(s / 3600, "hour"),
        _ => plural(s / 86_400, "day"),
    };
    format!("Used {ago} ago")
}

fn plural(n: u64, unit: &str) -> String {
    if n == 1 {
        format!("1 {unit}")
    } else {
        format!("{n} {unit}s")
    }
}

/// A phone's API call, read from the body; see `page.html` for the sender.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PairBody {
    nonce: String,
    name: String,
    proof: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LinkBody {
    #[serde(rename = "pub")]
    public: String,
    name: String,
}

/// A request from a paired phone, as it arrives: the device, its counter,
/// and what it asks, sealed (`ops.rs`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sealed {
    pub id: String,
    pub n: u64,
    #[serde(rename = "box")]
    pub sealed: String,
    pub mac: String,
}

/// What to do with an API call.
pub enum Step {
    /// Answer with this now.
    Reply(u16, Value),
    /// Pairing was asked for: answer this, and show the panel's "Allow?".
    Paired(u16, Value),
    /// Do what this asks, then answer with its `reply`.
    Run(Authorised),
}

/// Read API call `path` with `body`, from network address `peer`. The adapter carries out a `Step::Run`
/// and answers with `Authorised::reply`.
pub fn api(
    phone: &mut Phone,
    path: &str,
    body: &[u8],
    peer: IpAddr,
    now: Instant,
    wall: u64,
) -> Step {
    let bad = |e: serde_json::Error| {
        Step::Reply(
            400,
            Refusal::BadRequest(format!("could not read the request: {e}"))
                .reply()
                .1,
        )
    };
    match path {
        "/api/pair" => {
            let b: PairBody = match serde_json::from_slice(body) {
                Ok(b) => b,
                Err(e) => return bad(e),
            };
            match phone.pair(&b.nonce, &b.name, &b.proof, now, wall) {
                Ok((id, true)) => Step::Reply(200, json!({ "ok": true, "id": id, "paired": true })),
                Ok((id, false)) => {
                    Step::Paired(200, json!({ "ok": true, "id": id, "paired": false }))
                }
                Err(r) => {
                    let (code, body) = r.reply();
                    Step::Reply(code, body)
                }
            }
        }
        "/api/link" => {
            let b: LinkBody = match serde_json::from_slice(body) {
                Ok(b) => b,
                Err(e) => return bad(e),
            };
            match phone.link(peer, &b.public, &b.name, now, wall) {
                Ok((id, public)) => {
                    Step::Reply(200, json!({ "ok": true, "id": id, "pub": public }))
                }
                Err(r) => {
                    let (code, body) = r.reply();
                    Step::Reply(code, body)
                }
            }
        }
        "/api/command" => {
            let b: Sealed = match serde_json::from_slice(body) {
                Ok(b) => b,
                Err(e) => return bad(e),
            };
            match phone.authorise(&b, peer, now, wall) {
                Ok(a) => Step::Run(a),
                Err(r) => {
                    let (code, body) = r.reply();
                    Step::Reply(code, body)
                }
            }
        }
        _ => Step::Reply(
            404,
            json!({ "ok": false, "error": "not-found", "message": "No such thing here." }),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The phone's address on the network, and someone else's.
    const PEER: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 1, 23));
    const OTHER: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 1, 99));

    fn temp_path(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("focal-phone-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("phone-devices.toml")
    }

    /// What the phone page does to pair, in Rust.
    fn phone_pairs(
        phone: &mut Phone,
        secret: &[u8],
        name: &str,
        now: Instant,
    ) -> (Result<String, Refusal>, Vec<u8>) {
        phone_pairs_at(phone, secret, name, now, 100)
    }

    /// The same, with the wall clock at `wall` (for invites, which last days).
    fn phone_pairs_at(
        phone: &mut Phone,
        secret: &[u8],
        name: &str,
        now: Instant,
        wall: u64,
    ) -> (Result<String, Refusal>, Vec<u8>) {
        let nonce = "00112233445566778899aabbccddeeff";
        let key = pairing_key(secret, nonce);
        let proof = to_hex(&hmac(&key, &format!("pair\n{name}")));
        (
            phone.pair(nonce, name, &proof, now, wall).map(|(id, _)| id),
            key,
        )
    }

    fn request(id: &str, n: u64, sealed: &str, mac: &str) -> Sealed {
        Sealed {
            id: id.into(),
            n,
            sealed: sealed.into(),
            mac: mac.into(),
        }
    }

    /// What the phone page does to send `op`, in Rust.
    fn send(
        phone: &mut Phone,
        key: &[u8],
        id: &str,
        n: u64,
        op: &str,
    ) -> Result<Authorised, Refusal> {
        let (sealed, mac) = ops::seal(key, ops::TO_MAC, id, n, op.as_bytes());
        phone.authorise(&request(id, n, &sealed, &mac), PEER, Instant::now(), 100)
    }

    fn cmd(command: &str) -> String {
        format!(r#"{{"op":"cmd","cmd":"{command}"}}"#)
    }

    /// Vectors the phone page's JavaScript must match. They come from
    /// Node's own `crypto` module, so they check both implementations.
    #[test]
    fn crypto_vectors() {
        let secret = from_hex(&"ab".repeat(32)).unwrap();
        let key = pairing_key(&secret, "00112233445566778899aabbccddeeff");
        assert_eq!(
            to_hex(&key),
            "c7dcddbf98c16d347bd90456cff3101d336abb16da92de3d08ad98aa5e361745"
        );
        assert_eq!(check_code(&key), "2506");
    }

    #[test]
    fn pair_allow_and_command() {
        let path = temp_path("pair");
        let mut phone = Phone::load(&path);
        let t = Instant::now();
        let secret = phone.start_pairing(t).unwrap();
        let (id, key) = phone_pairs(&mut phone, &secret, "My iPhone", t);
        let id = id.unwrap();
        // Waiting for Allow: a sealed status says so.
        assert_eq!(
            send(&mut phone, &key, &id, 1, r#"{"op":"status"}"#),
            Err(Refusal::Pending)
        );
        assert!(
            matches!(phone.view(t, 100).pairing, Some(PairingView::Asking { ref name, .. }) if name == "My iPhone")
        );
        assert_eq!(phone.allow(100).as_deref(), Some("My iPhone"));
        assert_eq!(phone.view(t, 100).pairing, None);
        let ok = send(&mut phone, &key, &id, 2, &cmd("blur/40")).unwrap();
        assert_eq!(
            ok.op,
            Op::Cmd {
                cmd: "blur/40".into()
            }
        );
        // The reply is sealed for the phone, under the same counter.
        let (code, reply) =
            ok.reply(&json!({ "ok": true, "state": { "secret": "Mail is in front" } }));
        assert_eq!(code, 200);
        assert!(!reply.to_string().contains("Mail"));
        let plain = ops::open(
            &key,
            ops::TO_PHONE,
            &id,
            2,
            reply["box"].as_str().unwrap(),
            reply["mac"].as_str().unwrap(),
        )
        .unwrap();
        assert!(
            String::from_utf8(plain)
                .unwrap()
                .contains("Mail is in front")
        );
        // Saved: a new Focal knows the phone.
        let mut again = Phone::load(&path);
        assert_eq!(again.devices().len(), 1);
        assert!(send(&mut again, &key, &id, 3, &cmd("toggle")).is_ok());
        // The phone can remove itself.
        again.remove_id(&id);
        assert_eq!(
            send(&mut again, &key, &id, 4, &cmd("toggle")),
            Err(Refusal::Unknown)
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// Another place on the same phone (Safari, the Home Screen app) pairs
    /// itself with the phone's invite, and the panel shows one phone.
    #[test]
    fn invites_pair_more_places_on_one_phone() {
        let path = temp_path("invite");
        let mut phone = Phone::load(&path);
        let t = Instant::now();
        let secret = phone.start_pairing(t).unwrap();
        let (preview, preview_key) = phone_pairs(&mut phone, &secret, "iPhone", t);
        let preview = preview.unwrap();
        phone.allow(100);
        // The same invite until it is used: the address can keep it.
        let invite = phone.invite(&preview, 100).unwrap();
        assert_eq!(phone.invite(&preview, 200).unwrap(), invite);
        assert!(phone.invite("nobody", 100).is_err());
        // It survives Focal restarting.
        let mut phone = Phone::load(&path);
        let (safari, safari_key) =
            phone_pairs_at(&mut phone, &from_hex(&invite).unwrap(), "iPhone", t, 300);
        let safari = safari.unwrap();
        assert!(send(&mut phone, &safari_key, &safari, 1, &cmd("off")).is_ok());
        assert!(send(&mut phone, &preview_key, &preview, 1, &cmd("on")).is_ok());
        // Used once only.
        assert_eq!(
            phone_pairs_at(&mut phone, &from_hex(&invite).unwrap(), "Thief", t, 300).0,
            Err(Refusal::NoPairing)
        );
        // Safari's own invite pairs the Home Screen app, as the same phone.
        let next = phone.invite(&safari, 400).unwrap();
        assert_ne!(next, invite);
        let (home, _) = phone_pairs_at(
            &mut phone,
            &from_hex(&next).unwrap(),
            "iPhone (Home Screen)",
            t,
            500,
        );
        let home = home.unwrap();
        assert_eq!(phone.devices().len(), 3);
        let view = phone.view(t, 600);
        assert_eq!(view.devices.len(), 1, "{view:?}");
        assert_eq!(view.devices[0].0, "iPhone");
        assert_eq!(phone.name(&home), Some("iPhone"));
        // A week later it no longer works; a nearly expired one is replaced.
        let late = phone.invite(&home, 1_000).unwrap();
        assert_eq!(
            phone_pairs_at(
                &mut phone,
                &from_hex(&late).unwrap(),
                "x",
                t,
                1_000 + INVITE_SECS
            )
            .0,
            Err(Refusal::NoPairing)
        );
        assert_ne!(
            phone
                .invite(&home, 1_000 + INVITE_SECS - INVITE_RENEW)
                .unwrap(),
            late
        );
        // Forgetting from any place unpairs the whole phone; others stay.
        let other = phone.start_pairing(t).unwrap();
        let (ipad, _) = phone_pairs(&mut phone, &other, "iPad", t);
        let ipad = ipad.unwrap();
        phone.allow(700);
        phone.remove_id(&home);
        assert_eq!(phone.devices().len(), 1);
        assert_eq!(phone.devices()[0].id, ipad);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// What the phone page does to link, in Rust: its key pair, the
    /// request, and the key it derives from Focal's answer.
    fn page_links(
        phone: &mut Phone,
        peer: IpAddr,
        now: Instant,
    ) -> Result<(String, Vec<u8>), Refusal> {
        let secret = [0x5a; 32];
        let public = to_hex(&x25519_dalek::x25519(
            secret,
            x25519_dalek::X25519_BASEPOINT_BYTES,
        ));
        let (id, focal_public) = phone.link(peer, &public, "iPhone", now, 100)?;
        let shared =
            x25519_dalek::x25519(secret, from_hex(&focal_public).unwrap().try_into().unwrap());
        Ok((id, link_key(&shared, &public, &focal_public)))
    }

    /// A place with no code at all (iOS dropped it from the address) is
    /// linked while the phone is in use from the same address, and only then.
    #[test]
    fn links_another_place_while_the_phone_is_in_use() {
        let path = temp_path("link");
        let mut phone = Phone::load(&path);
        let t = Instant::now();
        // Nobody paired: nothing to link to.
        assert_eq!(
            page_links(&mut phone, PEER, t).unwrap_err(),
            Refusal::NoPhone
        );
        let secret = phone.start_pairing(t).unwrap();
        let (first, first_key) = phone_pairs(&mut phone, &secret, "iPhone", t);
        let first = first.unwrap();
        phone.allow(100);
        // Paired, but not heard from yet.
        assert_eq!(
            page_links(&mut phone, PEER, t).unwrap_err(),
            Refusal::NoPhone
        );
        assert!(send(&mut phone, &first_key, &first, 1, &cmd("on")).is_ok());
        let seen = Instant::now();
        // From another address, or too long after: no.
        assert_eq!(
            page_links(&mut phone, OTHER, seen).unwrap_err(),
            Refusal::NoPhone
        );
        assert_eq!(
            page_links(
                &mut phone,
                PEER,
                seen + LINK_WINDOW + Duration::from_secs(1)
            )
            .unwrap_err(),
            Refusal::NoPhone
        );
        // From the phone's address, in time: linked, with a key that works
        // and that the request and reply alone don't give away.
        let (safari, safari_key) =
            page_links(&mut phone, PEER, seen + Duration::from_secs(30)).unwrap();
        assert_ne!(safari_key, first_key);
        assert!(send(&mut phone, &safari_key, &safari, 1, &cmd("off")).is_ok());
        assert_eq!(phone.view(t, 200).devices.len(), 1);
        assert_eq!(phone.name(&safari), Some("iPhone"));
        // A public key of small order (all zeros) is refused.
        assert!(matches!(
            phone.link(PEER, &"00".repeat(32), "x", seen, 100),
            Err(Refusal::BadRequest(_))
        ));
        assert!(matches!(
            phone.link(PEER, "nonsense", "x", seen, 100),
            Err(Refusal::BadRequest(_))
        ));
        // Places are capped: the one unused longest goes, never the ones in use.
        for _ in 0..(MAX_PLACES + 3) {
            page_links(&mut phone, PEER, Instant::now()).unwrap();
        }
        assert_eq!(phone.devices().len(), MAX_PLACES);
        assert!(send(&mut phone, &first_key, &first, 2, &cmd("on")).is_ok());
        assert!(send(&mut phone, &safari_key, &safari, 2, &cmd("on")).is_ok());
        // Removed at the Mac: nothing to link to again.
        phone.remove(0);
        assert_eq!(
            page_links(&mut phone, PEER, Instant::now()).unwrap_err(),
            Refusal::NoPhone
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// RFC 7748, section 6.1: the X25519 the page's JavaScript must match.
    #[test]
    fn x25519_vector() {
        let key = |hex: &str| -> [u8; 32] { from_hex(hex).unwrap().try_into().unwrap() };
        let alice = key("77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a");
        let bob_public = key("de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f");
        assert_eq!(
            to_hex(&x25519_dalek::x25519(
                alice,
                x25519_dalek::X25519_BASEPOINT_BYTES
            )),
            "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a"
        );
        let shared = x25519_dalek::x25519(alice, bob_public);
        assert_eq!(
            to_hex(&shared),
            "4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742"
        );
        // And the key a linked place gets from it, pinned for the page.
        let page = "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a";
        let focal = "de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f";
        assert_eq!(
            to_hex(&link_key(&shared, page, focal)),
            "751d88b816cbedd199d4797b56232b0af13baabf7e298c7fa392a8eec96fcc9c"
        );
    }

    #[test]
    fn refusals() {
        let path = temp_path("refuse");
        let mut phone = Phone::load(&path);
        let t = Instant::now();
        // No code on show.
        let (r, _) = phone_pairs(&mut phone, &[7; 32], "x", t);
        assert_eq!(r, Err(Refusal::NoPairing));
        // The wrong secret (a guess, or an old code).
        let secret = phone.start_pairing(t).unwrap();
        let (r, _) = phone_pairs(&mut phone, &[7; 32], "x", t);
        assert_eq!(r, Err(Refusal::BadProof));
        // The code runs out.
        let (r, _) = phone_pairs(&mut phone, &secret, "x", t + PAIRING_TIME);
        assert_eq!(r, Err(Refusal::NoPairing));
        // Five wrong proofs withdraw it.
        phone.start_pairing(t).unwrap();
        for _ in 0..MAX_FAILURES {
            let _ = phone_pairs(&mut phone, &[7; 32], "x", t);
        }
        assert_eq!(phone.view(t, 0).pairing, None);
        // One phone at a time; a second waits.
        let secret = phone.start_pairing(t).unwrap();
        let (id, key) = phone_pairs(&mut phone, &secret, "a", t);
        let id = id.unwrap();
        let (r, _) = phone_pairs(&mut phone, &secret, "b", t);
        assert_eq!(r, Err(Refusal::Busy));
        phone.deny();
        assert_eq!(
            send(&mut phone, &key, &id, 1, &cmd("on")),
            Err(Refusal::Denied)
        );
        assert_eq!(
            phone.authorise(&request("ffff", 1, "00", "00"), PEER, t, 0),
            Err(Refusal::Unknown)
        );
        // Paired: another key, a changed box, a replay.
        let secret = phone.start_pairing(t).unwrap();
        let (id, key) = phone_pairs(&mut phone, &secret, "c", t);
        let id = id.unwrap();
        phone.allow(0);
        assert_eq!(
            send(&mut phone, &[9; 32], &id, 5, &cmd("on")),
            Err(Refusal::BadProof)
        );
        let (sealed, mac) = ops::seal(&key, ops::TO_MAC, &id, 5, cmd("on").as_bytes());
        assert_eq!(
            phone.authorise(&request(&id, 6, &sealed, &mac), PEER, t, 0),
            Err(Refusal::BadProof)
        );
        assert!(
            phone
                .authorise(&request(&id, 5, &sealed, &mac), PEER, t, 0)
                .is_ok()
        );
        assert_eq!(
            phone.authorise(&request(&id, 5, &sealed, &mac), PEER, t, 0),
            Err(Refusal::Replay)
        );
        // Each is a whole, newer request: refused for what it asks.
        for (n, op) in (10..).zip([
            cmd("quit"),
            cmd("settings"),
            cmd("phone/off"),
            r#"{"op":"set","path":"general.phone_remote","value":false}"#.to_string(),
        ]) {
            let r = send(&mut phone, &key, &id, n, &op);
            assert!(matches!(r, Err(Refusal::NotAllowed(_))), "{op}: {r:?}");
        }
        assert!(matches!(
            send(&mut phone, &key, &id, 30, "not json"),
            Err(Refusal::BadRequest(_))
        ));
        phone.remove(0);
        assert_eq!(
            send(&mut phone, &key, &id, 40, &cmd("on")),
            Err(Refusal::Unknown)
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn names_and_times() {
        assert_eq!(clean_name("  \u{7}Pixel 9\n "), "Pixel 9");
        assert_eq!(clean_name(""), "Phone");
        assert_eq!(clean_name(&"x".repeat(100)).len(), MAX_NAME);
        assert_eq!(last_used(None, 10), "Not used yet");
        assert_eq!(last_used(Some(1000), 1030), "Used just now");
        assert_eq!(last_used(Some(1000), 1000 + 61), "Used 1 minute ago");
        assert_eq!(last_used(Some(1000), 1000 + 7200), "Used 2 hours ago");
        assert_eq!(from_hex("zz"), None);
        assert_eq!(
            pairing_url("mac.local", "ab"),
            "http://mac.local:7419/#p=ab"
        );
        // A long host name and the secret still make a code.
        let (w, dark) = qr_modules(&pairing_url(
            "Someones-MacBook-Pro-16-inch-2026.local",
            &"ab".repeat(32),
        ))
        .unwrap();
        assert_eq!(dark.len(), w * w);
        assert!(w <= 57, "{w} modules");
    }
}
