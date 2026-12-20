//! Automation (ADR-016): the `focal://` URL scheme and the `focal` command
//! line share one grammar, parsed here into requests the adapter carries
//! out. Paths follow Monocle's (`toggle`, `blur/40`, `tint/color/red`…),
//! plus Focal's own (`blurfree/on`, `texture/frost`, `gradient/top`,
//! `peek/3`, `status`).

use std::path::PathBuf;

use crate::color::parse_tint;
use crate::command::Command;
use crate::looks::Op;
use crate::geometry::{Display, in_reading_order};
use crate::settings::{BlurOn, Edge, Reveal, ScreenCorner, Settings, Texture};

/// On, off, or the other one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    On,
    Off,
    Toggle,
}

impl Switch {
    /// The new value of a setting that is now `current`.
    pub fn resolve(self, current: bool) -> bool {
        match self {
            Switch::On => true,
            Switch::Off => false,
            Switch::Toggle => !current,
        }
    }
}

/// A change to the effect settings.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Blur(i64),
    BlurFree(Switch),
    /// Grain at this strength; 0 turns the texture off.
    Grain(i64),
    /// A texture, and optionally its strength.
    Texture(Texture, Option<i64>),
    Monochrome(Switch),
    MonochromeLevel(i64),
    TintColor(String),
    TintOpacity(i64),
    /// Monocle's modes: on = Ambient (the gradient), off = Deep (all over).
    Ambient(Switch),
    Gradient(Edge),
    /// App-wide focus: Monocle's "reveal all".
    AppWide(Switch),
    CornerPeek(ScreenCorner),
    /// Dark mode gets a look of its own.
    DarkLook(Switch),
    /// How the blur shows and hides: a fade, or a sweep from the pointer.
    Reveal(Reveal),
    /// The strip of apps behind the blur (ADR-035).
    AppStrip(Switch),
    CheckForUpdates(Switch),
    /// Take commands from paired phones (ADR-037).
    PhoneRemote(Switch),
    /// Which screens Focal blurs.
    BlurOn(BlurOn),
    /// Blur one screen or leave it alone: its number (from 1, left to
    /// right), its name or its key, as `focal status` lists them.
    Screen(String, Switch),
    /// Show the blur in screenshots, recordings and screen shares (on), or
    /// keep it out of them (ADR-027).
    ShowInCaptures(Switch),
    /// The onlooker guard (ADR-044, experimental): watch the camera and
    /// hide everything while a second face is in view. Never turned on by a
    /// link or a phone (`onlooker::refusal`).
    OnlookerGuard(Switch),
}

/// What the adapter remembers to turn a switch back on: the last gradient
/// edge and monochrome level in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Last {
    pub edge: Edge,
    pub monochrome: i64,
}

impl Edit {
    /// Apply to `s`; the adapter then validates, applies and saves it.
    /// `screens`: the connected screens, for `Screen`.
    pub fn apply(&self, s: &mut Settings, last: Last, screens: &[Display]) -> Result<(), String> {
        if let Edit::ShowInCaptures(sw) = self {
            if !crate::platform::CAPTURE_EXCLUSION {
                return Err(NO_CAPTURE_EXCLUSION.into());
            }
            s.displays.show_in_captures = sw.resolve(s.displays.show_in_captures);
            return Ok(());
        }
        if let Edit::OnlookerGuard(sw) = self {
            if !crate::platform::ONLOOKER_GUARD {
                return Err(crate::onlooker::NOT_HERE.into());
            }
            s.experimental.onlooker_guard = sw.resolve(s.experimental.onlooker_guard);
            return Ok(());
        }
        if let Edit::Screen(which, sw) = self {
            let screen = find_screen(screens, which)?;
            let connected: Vec<&str> = screens.iter().map(|d| d.key.as_str()).collect();
            let on = sw.resolve(s.displays.blurs(screen, None));
            s.displays.set_screen(&screen.key, on, &connected);
            return Ok(());
        }
        let e = &mut s.effect;
        match self {
            Edit::Blur(v) => e.blur = *v,
            Edit::BlurFree(sw) => e.blur_free = sw.resolve(e.blur_free),
            Edit::Grain(0) => e.texture = Texture::None,
            Edit::Grain(v) => {
                e.texture = Texture::Grain;
                e.texture_strength = *v;
            }
            Edit::Texture(t, v) => {
                e.texture = *t;
                if let Some(v) = v {
                    e.texture_strength = *v;
                }
            }
            Edit::Monochrome(sw) => {
                let on = sw.resolve(e.monochrome > 0);
                e.monochrome = if on { if e.monochrome > 0 { e.monochrome } else { last.monochrome.max(1) } } else { 0 };
            }
            Edit::MonochromeLevel(v) => e.monochrome = *v,
            Edit::TintColor(c) => e.tint = c.clone(),
            Edit::TintOpacity(v) => e.tint_opacity = *v,
            Edit::Ambient(sw) => {
                let on = sw.resolve(s.gradient.edge != Edge::None);
                s.gradient.edge = match (on, s.gradient.edge) {
                    (false, _) => Edge::None,
                    (true, Edge::None) => if last.edge == Edge::None { Edge::Bottom } else { last.edge },
                    (true, edge) => edge,
                };
            }
            Edit::Gradient(edge) => s.gradient.edge = *edge,
            Edit::AppWide(sw) => s.rules.app_wide = sw.resolve(s.rules.app_wide),
            Edit::CornerPeek(c) => s.gestures.corner_peek = *c,
            Edit::DarkLook(sw) => s.set_dark_look(sw.resolve(s.general.dark_look)),
            Edit::Reveal(r) => s.general.reveal = *r,
            Edit::AppStrip(sw) => s.general.app_strip = sw.resolve(s.general.app_strip),
            Edit::CheckForUpdates(sw) => s.general.check_for_updates = sw.resolve(s.general.check_for_updates),
            Edit::PhoneRemote(sw) => s.general.phone_remote = sw.resolve(s.general.phone_remote),
            Edit::BlurOn(b) => s.displays.blur_on = *b,
            Edit::Screen(..) | Edit::ShowInCaptures(_) | Edit::OnlookerGuard(_) => unreachable!("handled above"),
        }
        Ok(())
    }
}

/// Said where captures can't be told to leave the blur out.
pub const NO_CAPTURE_EXCLUSION: &str = "keeping the blur out of screenshots, recordings and screen shares isn't available on this platform yet";

/// The connected screen `which` names: its number from 1 in reading
/// order, its key, or (ignoring case) its name.
fn find_screen<'a>(screens: &'a [Display], which: &str) -> Result<&'a Display, String> {
    let ordered = in_reading_order(screens);
    let found = match which.parse::<usize>() {
        Ok(n) => ordered.get(n.wrapping_sub(1)).copied(),
        Err(_) => ordered.iter().copied().enumerate().find_map(|(i, d)| {
            let name = crate::status::screen_name(d, i);
            (d.key.eq_ignore_ascii_case(which) || name.eq_ignore_ascii_case(which)).then_some(d)
        }),
    };
    let screen = found.ok_or_else(|| match ordered.len() {
        0 => "no screens are connected".to_string(),
        1 => format!("there is no screen \"{which}\": only screen 1 is connected"),
        n => format!("there is no screen \"{which}\": use 1 to {n}, or a name from \"focal status\""),
    })?;
    if screen.key.is_empty() {
        return Err("this screen can't be told apart from the others, so it can't be chosen".into());
    }
    Ok(screen)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    Command(Command),
    /// Ignore the app in front, stop ignoring it, or switch.
    IgnoreFrontmost(Switch),
    Edit(Edit),
    /// Peek behind the blur for this many seconds.
    Peek(f64),
    /// Report the state; changes nothing.
    Status,
    /// List the looks, as JSON; changes nothing.
    Looks,
    /// Switch to a saved look, or save, update, rename or delete one.
    Look(crate::looks::Op),
    /// Turn Presenter Mode on or off (`presenter`).
    Present(Switch),
    /// List the hidden parts, as JSON, or remove them (`hidden`).
    Hidden(crate::hidden::Op),
    /// Start a focus session, or end it (ADR-043). Never an answer to the
    /// question: that is asked where the person is.
    Focus(crate::focus::Op),
}

/// The longest peek a command can ask for.
pub const MAX_PEEK_SECONDS: f64 = 60.0;

/// Parse a URL (`focal://blur/40`) or a path (`blur/40`). Case does not
/// matter, except in app IDs; a query string is ignored.
pub fn parse(input: &str) -> Result<Request, String> {
    let text = input.trim();
    let text = text.strip_prefix("focal://").or_else(|| text.strip_prefix("focal:")).unwrap_or(text);
    let text = text.split(['?', '#']).next().unwrap_or("");
    let parts: Vec<&str> = text.split('/').filter(|p| !p.is_empty()).collect();
    let lower: Vec<String> = parts.iter().map(|p| p.to_ascii_lowercase()).collect();
    let words: Vec<&str> = lower.iter().map(String::as_str).collect();
    let request = match words.as_slice() {
        [] => return Err("no command given; try \"focal help\"".into()),
        ["toggle"] => Request::Command(Command::Toggle),
        ["on"] => Request::Command(Command::On),
        ["off"] => Request::Command(Command::Off),
        ["status"] => Request::Status,
        ["settings"] => Request::Command(Command::OpenSettings),
        ["check-updates"] => Request::Command(Command::CheckForUpdates),
        ["auto-updates", s] => Request::Edit(Edit::CheckForUpdates(switch(s)?)),
        ["phone", s] => Request::Edit(Edit::PhoneRemote(switch(s)?)),
        ["screens", "all"] => Request::Edit(Edit::BlurOn(BlurOn::All)),
        ["screens", "active" | "in-use"] => Request::Edit(Edit::BlurOn(BlurOn::Active)),
        ["screens", "chosen" | "choose"] => Request::Edit(Edit::BlurOn(BlurOn::Chosen)),
        ["screens", b] => return Err(format!("\"{b}\" is not a choice: use all, active or chosen")),
        // Screenshots, recordings and screen shares (ADR-027).
        ["capture", "show" | "on"] => Request::Edit(Edit::ShowInCaptures(Switch::On)),
        ["capture", "hide" | "off"] => Request::Edit(Edit::ShowInCaptures(Switch::Off)),
        ["capture", "toggle"] => Request::Edit(Edit::ShowInCaptures(Switch::Toggle)),
        ["capture", ..] => return Err("use \"focal capture show\", \"hide\" or \"toggle\"".into()),
        // The onlooker guard (experimental): on its own, a switch.
        ["guard"] => Request::Edit(Edit::OnlookerGuard(Switch::Toggle)),
        ["guard", s] => Request::Edit(Edit::OnlookerGuard(switch(s)?)),
        // A screen's name keeps its case for the reply; matching ignores it.
        ["screen", _, s] => Request::Edit(Edit::Screen(parts[1].to_string(), switch(s)?)),
        ["quit"] => Request::Command(Command::Quit),
        ["ignore"] => Request::IgnoreFrontmost(Switch::On),
        ["unignore"] => Request::IgnoreFrontmost(Switch::Off),
        ["ignore", "toggle"] => Request::IgnoreFrontmost(Switch::Toggle),
        // App IDs keep their case: the list matches them as written.
        ["ignore", _] => Request::Command(Command::IgnoreApp(parts[1].to_string())),
        ["unignore", _] => Request::Command(Command::UnignoreApp(parts[1].to_string())),
        ["pin"] => Request::Command(Command::PinFocused(true)),
        ["unpin"] => Request::Command(Command::PinFocused(false)),
        ["pin", "toggle"] => Request::Command(Command::TogglePinFocused),
        ["unpin", "all"] => Request::Command(Command::UnpinAll),
        // Ending a lock is never a command: it needs the owner at the
        // system's own prompt (ADR-038).
        ["lock"] => Request::Command(Command::Lock),
        // Presenter Mode: on its own, the shortcut's toggle.
        ["present" | "presenter"] => Request::Present(Switch::Toggle),
        ["present" | "presenter", s] => Request::Present(switch(s)?),
        // Saved looks. A name keeps its case and may be URL-encoded
        // (`look/Movie%20night`); several words are one name.
        ["looks"] => Request::Looks,
        ["look"] => return Err("which look? Use \"focal look <name>\", or \"focal looks\" to list them".into()),
        ["look", "rename", ..] => match &parts[2..] {
            [from, to] => Request::Look(Op::Rename(decode(from), decode(to))),
            _ => return Err("use \"focal look rename <name> <new name>\", with quotes round a name of several words".into()),
        },
        ["look", "shortcut", .., spec] if parts.len() > 3 => Request::Look(Op::Shortcut(name(&parts[2..parts.len() - 1]), decode(spec))),
        ["look", "shortcut", ..] => return Err("use \"focal look shortcut <name> <shortcut>\", e.g. ctrl+alt+shift+1, or none".into()),
        ["look", verb @ ("apply" | "save" | "update" | "delete"), ..] => {
            if parts.len() < 3 {
                return Err(format!("which look? Use \"focal look {verb} <name>\""));
            }
            let name = name(&parts[2..]);
            Request::Look(match *verb {
                "apply" => Op::Apply(name),
                "save" => Op::Save(name),
                "update" => Op::Update(name),
                _ => Op::Delete(name),
            })
        }
        ["look", ..] => Request::Look(Op::Apply(name(&parts[1..]))),
        // Hidden parts: draw them over the window in front, list them,
        // remove them. An app ID keeps its case, as the ignore list's.
        ["hide-part"] => Request::Command(Command::HidePart),
        ["hidden"] | ["hidden", "list"] => Request::Hidden(crate::hidden::Op::List),
        ["hidden", "clear"] => Request::Hidden(crate::hidden::Op::Clear(None)),
        ["hidden", "clear", _] => Request::Hidden(crate::hidden::Op::Clear(Some(decode(parts[2])))),
        ["hidden", ..] => return Err("use \"focal hidden list\" or \"focal hidden clear\" (with an app's ID, for that app's only)".into()),
        // Focus sessions: on their own, the usual length.
        ["focus"] => Request::Focus(crate::focus::Op::Start(crate::focus::DEFAULT_MINUTES)),
        ["focus", "stop" | "end" | "off"] => Request::Focus(crate::focus::Op::Stop),
        ["focus", m] => Request::Focus(crate::focus::Op::Start(crate::focus::parse_minutes(m)?)),
        ["focus", ..] => return Err("use \"focal focus [minutes]\" or \"focal focus stop\"".into()),
        // The privacy curtain: on its own, the shortcut's toggle.
        ["curtain"] => Request::Command(Command::Curtain(Switch::Toggle)),
        ["curtain", s] => Request::Command(Command::Curtain(switch(s)?)),
        ["blur", v] => Request::Edit(Edit::Blur(percent(v)?)),
        ["blurfree" | "blur-free", s] => Request::Edit(Edit::BlurFree(switch(s)?)),
        ["grain", v] => Request::Edit(Edit::Grain(percent(v)?)),
        ["texture", t] => Request::Edit(Edit::Texture(texture(t)?, None)),
        ["texture", t, v] => Request::Edit(Edit::Texture(texture(t)?, Some(percent(v)?))),
        ["grayscale" | "greyscale" | "monochrome" | "mono", v] => match switch(v) {
            Ok(s) => Request::Edit(Edit::Monochrome(s)),
            Err(_) => Request::Edit(Edit::MonochromeLevel(percent(v)?)),
        },
        ["tint", "color" | "colour", c] => Request::Edit(Edit::TintColor(tint(c)?)),
        ["tint", "opacity", v] => Request::Edit(Edit::TintOpacity(percent(v)?)),
        ["mode", "ambient"] => Request::Edit(Edit::Ambient(Switch::On)),
        ["mode", "deep"] => Request::Edit(Edit::Ambient(Switch::Off)),
        ["mode", "toggle"] => Request::Edit(Edit::Ambient(Switch::Toggle)),
        ["gradient", e] => Request::Edit(Edit::Gradient(edge(e)?)),
        ["peek", s] => Request::Peek(seconds(s)?),
        ["reveal-all" | "app-wide", s] => Request::Edit(Edit::AppWide(switch(s)?)),
        ["corner", c] | ["corner-peek", c] => Request::Edit(Edit::CornerPeek(corner(c)?)),
        ["dark-look", s] => Request::Edit(Edit::DarkLook(switch(s)?)),
        ["app-strip" | "strip", s] => Request::Edit(Edit::AppStrip(switch(s)?)),
        ["reveal", "fade"] => Request::Edit(Edit::Reveal(Reveal::Fade)),
        ["reveal", "cursor" | "pointer"] => Request::Edit(Edit::Reveal(Reveal::Cursor)),
        ["reveal", r] => return Err(format!("\"{r}\" is not a reveal: use fade or cursor")),
        ["display", ..] => {
            return Err(format!("\"{}\" is a Monocle command Focal does not have", lower.join("/")));
        }
        _ => return Err(format!("unknown command \"{}\"; try \"focal help\"", parts.join("/"))),
    };
    Ok(request)
}

/// A look's name from the rest of a path: URL-decoded, several words
/// (`focal look save Movie night`) joined by spaces.
fn name(parts: &[&str]) -> String {
    parts.iter().map(|p| decode(p)).collect::<Vec<_>>().join(" ")
}

/// Undo URL encoding: `Movie%20night` is `Movie night`. A `%` that isn't
/// followed by two hex digits is kept as it is.
pub fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match (bytes[i], bytes.get(i + 1).copied().and_then(hex), bytes.get(i + 2).copied().and_then(hex)) {
            (b'%', Some(hi), Some(lo)) => {
                out.push(hi * 16 + lo);
                i += 3;
            }
            (b, _, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// URL-encode what a path can't hold as it is: `%`, `/`, `?`, `#` and
/// anything that isn't printable ASCII. Spaces stay: [`parse`] takes them.
pub fn encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_graphic() && !matches!(b, b'%' | b'/' | b'?' | b'#') || b == b' ' {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn percent(text: &str) -> Result<i64, String> {
    let digits = text.strip_suffix('%').unwrap_or(text);
    match digits.parse::<i64>() {
        Ok(v) if (0..=100).contains(&v) => Ok(v),
        _ => Err(format!("\"{text}\" is not a whole number from 0 to 100")),
    }
}

fn switch(text: &str) -> Result<Switch, String> {
    match text {
        "on" | "true" | "1" => Ok(Switch::On),
        "off" | "false" | "0" => Ok(Switch::Off),
        "toggle" => Ok(Switch::Toggle),
        _ => Err(format!("\"{text}\" is not on, off or toggle")),
    }
}

fn texture(text: &str) -> Result<Texture, String> {
    match text {
        "none" | "off" => Ok(Texture::None),
        "grain" => Ok(Texture::Grain),
        "frost" => Ok(Texture::Frost),
        "mist" => Ok(Texture::Mist),
        _ => Err(format!("\"{text}\" is not a texture: use none, grain, frost or mist")),
    }
}

fn corner(text: &str) -> Result<ScreenCorner, String> {
    match text {
        "off" | "none" => Ok(ScreenCorner::Off),
        "top-left" => Ok(ScreenCorner::TopLeft),
        "top-right" => Ok(ScreenCorner::TopRight),
        "bottom-left" => Ok(ScreenCorner::BottomLeft),
        "bottom-right" => Ok(ScreenCorner::BottomRight),
        _ => Err(format!("\"{text}\" is not a corner: use top-left, top-right, bottom-left, bottom-right or off")),
    }
}

fn edge(text: &str) -> Result<Edge, String> {
    match text {
        "off" | "none" => Ok(Edge::None),
        "bottom" => Ok(Edge::Bottom),
        "top" => Ok(Edge::Top),
        "left" => Ok(Edge::Left),
        "right" => Ok(Edge::Right),
        _ => Err(format!("\"{text}\" is not an edge: use top, bottom, left, right or off")),
    }
}

/// `accent` (Monocle's `system`), a preset, or a hex colour with or
/// without its `#`, as the settings file writes it.
fn tint(text: &str) -> Result<String, String> {
    let t = text.strip_prefix('#').unwrap_or(text);
    let candidate = match t {
        "system" | "accent" => "accent".to_string(),
        _ if t.len() == 6 && t.chars().all(|c| c.is_ascii_hexdigit()) => format!("#{t}"),
        _ => t.to_string(),
    };
    parse_tint(&candidate).map(|_| candidate)
}

fn seconds(text: &str) -> Result<f64, String> {
    let digits = text.strip_suffix('s').unwrap_or(text);
    match digits.parse::<f64>() {
        Ok(v) if v > 0.0 && v <= MAX_PEEK_SECONDS => Ok(v),
        _ => Err(format!("\"{text}\" is not a number of seconds from 0 to {MAX_PEEK_SECONDS}")),
    }
}

/// Where the running Focal listens for the command line: a socket beside
/// the settings file, readable only by its owner. On Linux it goes in
/// `$XDG_RUNTIME_DIR`, the XDG spec's place for sockets, or beside the
/// settings file when that is unset.
pub fn socket_path() -> PathBuf {
    #[cfg(not(any(target_os = "macos", windows)))]
    if let Some(dir) = crate::platform::xdg_runtime_dir() {
        return dir.join("focal.sock");
    }
    crate::settings::default_path().with_file_name("focal.sock")
}

/// Where the running Focal listens for the command line on Windows: a
/// named pipe per user (`\\.\pipe\focal-<user>`), which only that user
/// may open (the adapter sets its access list).
pub fn pipe_name() -> String {
    let user = std::env::var("USERNAME").unwrap_or_default();
    pipe_name_for(&user)
}

fn pipe_name_for(user: &str) -> String {
    // A pipe name may hold any character but a backslash; keep it plain.
    let user: String = user.chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' }).collect();
    format!(r"\\.\pipe\focal-{user}")
}

/// The help's text, with the lines that differ per platform filled in.
macro_rules! help {
    ($urls:literal, $ignore:literal, $phone:literal) => {
        concat!("\
Usage: focal [command]

With no command, Focal starts. With one, it is sent to the running Focal.
", $urls, "
  status                     the state, as JSON
  get <key>                  one value from status, e.g. get effect.blur
  toggle | on | off          turn the blur on or off
  ignore | unignore          ignore the app in front, or stop
  ignore toggle
", $ignore, "  pin | unpin | pin toggle   keep the window in front sharp, whatever app
                             is in use; or stop
  unpin all
  curtain on|off|toggle      hide everything at once: every screen, the
                             window in front and pinned ones too, whatever
                             the blur is doing; off shows it all again
  present on|off|toggle      Presenter Mode: make the screen safe to share,
                             with a strong blur over every screen and no
                             peeking; off goes back to the settings from
                             before
  focus [minutes]            a focus session: the blur on for 25 minutes,
                             or as long as you say (1 to 480, or 1h30),
                             then back to how it was, with a soft sound
  focus stop                 end the session now
  looks                      the saved looks, as JSON
  look <name>                switch to a saved look: its blur, tint,
                             texture, gradient, screens, app-wide and
                             app-strip settings (also: look apply <name>)
  look save <name>           save the settings in use as a new look
  look update <name>         save the settings in use into a look
  look rename <name> <new>   quote a name of several words
  look delete <name>
  look shortcut <name> <keys>
                             a shortcut that switches to the look, e.g.
                             ctrl+alt+shift+1; none takes it away
  blur <0-100>               blur strength
  blurfree on|off|toggle     tint and monochrome only, no blur
  tint color <name|rrggbb>   accent, blue, purple, pink, red, orange,
                             yellow, green, graphite, black, or hex
  tint opacity <0-100>
  texture none|grain|frost|mist [0-100]
  grain <0-100>              grain at this strength (0 turns it off)
  mono on|off|toggle|<0-100> monochrome (also: grayscale)
  mode ambient|deep|toggle   blur a band from one edge, or everywhere
  gradient top|bottom|left|right|off
  app-wide on|off|toggle     keep every window of the app in use sharp
                             (also: reveal-all)
  app-strip on|off|toggle    list the apps behind the blur in a strip on
                             it; click one to switch to it (also: strip)
  screens all|active|chosen  which screens to blur: all of them (the
                             default), the one in use, or the ones you
                             choose
  screen <n|name> on|off|toggle
                             blur a screen or leave it alone: its number
                             from the left, or its name in status
  peek <seconds>             see behind the blur for a moment
  corner <corner|off>        Corner Peek: top-left, top-right, bottom-left
                             or bottom-right
  dark-look on|off|toggle    a separate look for dark mode; the look
                             commands change the look in use
  reveal fade|cursor         turn on and off with a fade, or sweep from
                             the pointer
  settings                   open More settings
  check-updates              check for a new version of Focal now
  auto-updates on|off|toggle look for one once a day (on by default)
", $phone, "  quit                       quit Focal
  help | --version
")
    };
}

/// The command line's help.
#[cfg(target_os = "macos")]
pub const HELP: &str = help!(
    "The same commands work as URLs: open focal://blur/40
",
    "  ignore <bundle-id>         ignore an app by its bundle ID (unignore too)
",
    "  phone on|off|toggle        let a paired phone control Focal over this
                             network (pair it in More settings)
  lock                       lock the Mac to the window in front and the
                             pinned windows, until Touch ID or your
                             password unlocks it (a privacy lock for
                             guests you trust, not a security boundary)
  hide-part                  draw boxes over parts of the window in front;
                             they stay blurred whenever that app's windows
                             show, with the blur on or off (Escape, Done
                             or hide-part again finishes)
  capture show|hide|toggle   show the blur in screenshots, recordings and
                             screen shares (the default), or keep it out
                             of them; Presenter Mode, Hide Everything and
                             Guest Lock always show it
  hidden list                the hidden parts, as JSON: each one's app and
                             box, nothing else
  hidden clear [bundle-id]   remove every hidden part, or one app's
  guard on|off|toggle        experimental: watch the built-in camera and
                             hide everything while a second face is in
                             view (asks for camera access; frames are
                             never stored, sent or logged)
"
);

/// The command line's help.
#[cfg(windows)]
pub const HELP: &str = help!(
    "The same commands work as URLs: start focal://blur/40
",
    "  ignore <program.exe>       ignore an app by its program file name
                             (unignore too)
",
    "  phone on|off|toggle        let a paired phone control Focal over this
                             network (pair it in Settings › Phone)
"
);

/// The command line's help.
#[cfg(not(any(target_os = "macos", windows)))]
pub const HELP: &str = help!(
    "The same commands work as URLs: xdg-open focal://blur/40
",
    "  ignore <app-id>            ignore an app by its app ID (unignore too)
",
    ""
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipe_names_are_plain() {
        assert_eq!(pipe_name_for("Evans"), r"\\.\pipe\focal-Evans");
        assert_eq!(pipe_name_for(r"a b\c"), r"\\.\pipe\focal-a_b_c");
    }

    fn edit(path: &str) -> Edit {
        match parse(path) {
            Ok(Request::Edit(e)) => e,
            other => panic!("{path}: {other:?}"),
        }
    }

    #[test]
    fn parses_monocle_paths() {
        assert_eq!(parse("focal://toggle"), Ok(Request::Command(Command::Toggle)));
        assert_eq!(parse("ON"), Ok(Request::Command(Command::On)));
        assert_eq!(parse("/off/"), Ok(Request::Command(Command::Off)));
        assert_eq!(parse("ignore/toggle"), Ok(Request::IgnoreFrontmost(Switch::Toggle)));
        assert_eq!(parse("unignore"), Ok(Request::IgnoreFrontmost(Switch::Off)));
        assert_eq!(edit("blur/40"), Edit::Blur(40));
        assert_eq!(edit("grain/0"), Edit::Grain(0));
        assert_eq!(edit("grayscale/toggle"), Edit::Monochrome(Switch::Toggle));
        assert_eq!(edit("grayscale/60"), Edit::MonochromeLevel(60));
        assert_eq!(edit("tint/color/system"), Edit::TintColor("accent".into()));
        assert_eq!(edit("tint/color/RED"), Edit::TintColor("red".into()));
        assert_eq!(edit("tint/color/ff8800"), Edit::TintColor("#ff8800".into()));
        assert_eq!(edit("tint/opacity/25%"), Edit::TintOpacity(25));
        assert_eq!(edit("mode/deep"), Edit::Ambient(Switch::Off));
        assert_eq!(parse("settings"), Ok(Request::Command(Command::OpenSettings)));
        assert_eq!(parse("check-updates"), Ok(Request::Command(Command::CheckForUpdates)));
        assert_eq!(parse("focal://quit?from=raycast"), Ok(Request::Command(Command::Quit)));
    }

    #[test]
    fn parses_focal_paths() {
        assert_eq!(parse("status"), Ok(Request::Status));
        assert_eq!(parse("screens/all"), Ok(Request::Edit(Edit::BlurOn(BlurOn::All))));
        assert_eq!(parse("focal://screens/in-use"), Ok(Request::Edit(Edit::BlurOn(BlurOn::Active))));
        assert_eq!(parse("screens/chosen"), Ok(Request::Edit(Edit::BlurOn(BlurOn::Chosen))));
        assert!(parse("screens/some").is_err());
        assert_eq!(parse("screen/2/off"), Ok(Request::Edit(Edit::Screen("2".into(), Switch::Off))));
        assert_eq!(parse("screen/DELL U2720Q/toggle"), Ok(Request::Edit(Edit::Screen("DELL U2720Q".into(), Switch::Toggle))));
        assert_eq!(edit("blurfree/on"), Edit::BlurFree(Switch::On));
        assert_eq!(edit("texture/frost/70"), Edit::Texture(Texture::Frost, Some(70)));
        assert_eq!(edit("gradient/top"), Edit::Gradient(Edge::Top));
        assert_eq!(edit("reveal-all/toggle"), Edit::AppWide(Switch::Toggle));
        assert_eq!(edit("app-wide/on"), Edit::AppWide(Switch::On));
        assert_eq!(edit("corner/bottom-left"), Edit::CornerPeek(ScreenCorner::BottomLeft));
        assert_eq!(edit("dark-look/toggle"), Edit::DarkLook(Switch::Toggle));
        assert_eq!(edit("reveal/cursor"), Edit::Reveal(Reveal::Cursor));
        assert_eq!(edit("reveal/fade"), Edit::Reveal(Reveal::Fade));
        assert_eq!(edit("app-strip/on"), Edit::AppStrip(Switch::On));
        assert_eq!(edit("strip/toggle"), Edit::AppStrip(Switch::Toggle));
        assert_eq!(edit("auto-updates/off"), Edit::CheckForUpdates(Switch::Off));
        assert_eq!(edit("phone/on"), Edit::PhoneRemote(Switch::On));
        assert_eq!(parse("peek/2.5"), Ok(Request::Peek(2.5)));
        assert_eq!(parse("pin"), Ok(Request::Command(Command::PinFocused(true))));
        assert_eq!(parse("focal://unpin"), Ok(Request::Command(Command::PinFocused(false))));
        assert_eq!(parse("pin/toggle"), Ok(Request::Command(Command::TogglePinFocused)));
        assert_eq!(parse("unpin/all"), Ok(Request::Command(Command::UnpinAll)));
        assert_eq!(parse("focal://lock"), Ok(Request::Command(Command::Lock)));
        assert_eq!(parse("focal://curtain/toggle"), Ok(Request::Command(Command::Curtain(Switch::Toggle))));
        assert_eq!(parse("curtain/ON"), Ok(Request::Command(Command::Curtain(Switch::On))));
        assert_eq!(parse("curtain/off"), Ok(Request::Command(Command::Curtain(Switch::Off))));
        assert_eq!(parse("curtain"), Ok(Request::Command(Command::Curtain(Switch::Toggle))));
        assert!(parse("curtain/half").is_err());
        assert!(parse("unlock").is_err(), "no command ends a lock");
        use crate::hidden::Op as HiddenOp;
        assert_eq!(parse("focal://hide-part"), Ok(Request::Command(Command::HidePart)));
        assert_eq!(parse("hidden/list"), Ok(Request::Hidden(HiddenOp::List)));
        assert_eq!(parse("HIDDEN"), Ok(Request::Hidden(HiddenOp::List)));
        assert_eq!(parse("hidden/clear"), Ok(Request::Hidden(HiddenOp::Clear(None))));
        assert_eq!(parse("hidden/clear/com.Apple.Safari"), Ok(Request::Hidden(HiddenOp::Clear(Some("com.Apple.Safari".into())))), "the app ID keeps its case");
        for bad in ["hidden/show", "hidden/clear/a/b", "hidden/list/all"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert_eq!(parse("focal://present/toggle"), Ok(Request::Present(Switch::Toggle)));
        assert_eq!(parse("present/ON"), Ok(Request::Present(Switch::On)));
        assert_eq!(parse("present/off"), Ok(Request::Present(Switch::Off)));
        assert_eq!(parse("present"), Ok(Request::Present(Switch::Toggle)));
        use crate::focus::Op as F;
        assert_eq!(parse("focal://focus/"), Ok(Request::Focus(F::Start(crate::focus::DEFAULT_MINUTES))));
        assert_eq!(parse("focus"), Ok(Request::Focus(F::Start(25))));
        assert_eq!(parse("focal://focus/50"), Ok(Request::Focus(F::Start(50))));
        assert_eq!(parse("focus/1h30"), Ok(Request::Focus(F::Start(90))));
        assert_eq!(parse("focus/STOP"), Ok(Request::Focus(F::Stop)));
        assert_eq!(parse("focus/end"), Ok(Request::Focus(F::Stop)));
        for bad in ["focus/0", "focus/never", "focus/25/50", "focus/481"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(parse("present/maybe").is_err());
        assert_eq!(parse("looks"), Ok(Request::Looks));
        let look = |path: &str| match parse(path) {
            Ok(Request::Look(op)) => op,
            other => panic!("{path}: {other:?}"),
        };
        assert_eq!(look("focal://look/Movie%20night"), Op::Apply("Movie night".into()));
        assert_eq!(look("LOOK/Reading"), Op::Apply("Reading".into()), "the name keeps its case");
        assert_eq!(look("look/apply/save"), Op::Apply("save".into()), "a look named like a command");
        assert_eq!(look("look/save/Movie/night"), Op::Save("Movie night".into()), "focal look save Movie night");
        assert_eq!(look("focal://look/save/50%25%20grey%2Fblue%3F"), Op::Save("50% grey/blue?".into()));
        assert_eq!(look("look/update/Caf%C3%A9"), Op::Update("Café".into()));
        assert_eq!(look("look/delete/Reading"), Op::Delete("Reading".into()));
        assert_eq!(look("look/rename/Movie night/Film"), Op::Rename("Movie night".into(), "Film".into()));
        assert_eq!(look("look/shortcut/Movie/night/Ctrl+Alt+Cmd+1"), Op::Shortcut("Movie night".into(), "ctrl+alt+cmd+1".into()));
        assert_eq!(look("look/shortcut/Film/none"), Op::Shortcut("Film".into(), "none".into()));
        for bad in ["look", "look/save", "look/delete", "look/rename/a", "look/rename/a/b/c", "look/shortcut/Film"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        for name in ["Movie night", "50% grey/blue?", "Café #1", "a%20b"] {
            assert_eq!(look(&format!("look/apply/{}", encode(name))), Op::Apply(name.into()), "{name}");
        }
        assert_eq!(decode("100%"), "100%", "not an escape: kept");
        assert_eq!(parse("ignore/com.Apple.Safari"), Ok(Request::Command(Command::IgnoreApp("com.Apple.Safari".into()))));
    }

    #[test]
    fn rejects_bad_input() {
        for bad in ["", "blur/101", "blur/-1", "blur/lots", "tint/color/teal", "tint/color/12345", "peek/0", "peek/600", "texture/sand", "fly", "reveal/wipe"] {
            assert!(parse(bad).is_err(), "{bad:?} should be rejected");
        }
        assert!(parse("display/global").unwrap_err().contains("Monocle command"));
    }

    #[test]
    fn capture_commands_set_whether_captures_show_the_blur() {
        assert_eq!(edit("capture/hide"), Edit::ShowInCaptures(Switch::Off));
        assert_eq!(edit("focal://capture/SHOW"), Edit::ShowInCaptures(Switch::On));
        assert_eq!(edit("capture/toggle"), Edit::ShowInCaptures(Switch::Toggle));
        assert_eq!(edit("capture/off"), Edit::ShowInCaptures(Switch::Off));
        for bad in ["capture", "capture/maybe", "capture/hide/now"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        let last = Last { edge: Edge::Bottom, monochrome: 100 };
        let mut s = Settings::default();
        let hide = Edit::ShowInCaptures(Switch::Off).apply(&mut s, last, &[]);
        if crate::platform::CAPTURE_EXCLUSION {
            assert!(hide.is_ok() && !s.displays.show_in_captures);
            Edit::ShowInCaptures(Switch::Toggle).apply(&mut s, last, &[]).unwrap();
            assert!(s.displays.show_in_captures);
        } else {
            assert_eq!(hide, Err(NO_CAPTURE_EXCLUSION.to_string()), "said, not silently ignored");
            assert!(s.displays.show_in_captures);
        }
    }

    #[test]
    fn edits_apply_to_settings() {
        let last = Last { edge: Edge::Left, monochrome: 70 };
        let mut s = Settings::default();
        s.effect.monochrome = 0;
        s.gradient.edge = Edge::None;
        Edit::Monochrome(Switch::Toggle).apply(&mut s, last, &[]).unwrap();
        assert_eq!(s.effect.monochrome, 70, "back to the last level");
        Edit::Monochrome(Switch::On).apply(&mut s, last, &[]).unwrap();
        assert_eq!(s.effect.monochrome, 70, "on stays at its level");
        Edit::Monochrome(Switch::Off).apply(&mut s, last, &[]).unwrap();
        assert_eq!(s.effect.monochrome, 0);
        Edit::Ambient(Switch::Toggle).apply(&mut s, last, &[]).unwrap();
        assert_eq!(s.gradient.edge, Edge::Left);
        Edit::Ambient(Switch::Off).apply(&mut s, last, &[]).unwrap();
        assert_eq!(s.gradient.edge, Edge::None);
        Edit::Grain(30).apply(&mut s, last, &[]).unwrap();
        assert_eq!((s.effect.texture, s.effect.texture_strength), (Texture::Grain, 30));
        Edit::Grain(0).apply(&mut s, last, &[]).unwrap();
        assert_eq!(s.effect.texture, Texture::None);
        Edit::BlurFree(Switch::Toggle).apply(&mut s, last, &[]).unwrap();
        assert!(s.effect.blur_free);
    }

    #[test]
    fn choosing_a_screen() {
        use crate::geometry::Rect;
        let mut screens = vec![
            Display::new(7, Rect::new(1710.0, 0.0, 1920.0, 1080.0)),
            Display::new(3, Rect::new(0.0, 0.0, 1710.0, 1112.0)),
        ];
        screens[0].key = "10ac-a0c4-1".into();
        screens[0].name = "DELL U2720Q".into();
        screens[1].key = "builtin".into();
        let last = Last { edge: Edge::Bottom, monochrome: 100 };
        // Screen 1 is the left one (the built-in), whatever the system's order.
        let mut s = Settings::default();
        Edit::Screen("1".into(), Switch::Off).apply(&mut s, last, &screens).unwrap();
        assert_eq!(s.displays.blur_on, BlurOn::Chosen);
        assert_eq!(s.displays.chosen, ["10ac-a0c4-1"], "from all screens, only the one asked for changes");
        // By name, ignoring case; toggling turns it back on.
        Edit::Screen("Screen 1".into(), Switch::Toggle).apply(&mut s, last, &screens).unwrap();
        assert_eq!(s.displays.chosen, ["10ac-a0c4-1", "builtin"]);
        Edit::Screen("dell u2720q".into(), Switch::Off).apply(&mut s, last, &screens).unwrap();
        assert_eq!(s.displays.chosen, ["builtin"]);
        // Unknown, or one that can't be told apart.
        assert!(Edit::Screen("3".into(), Switch::On).apply(&mut s, last, &screens).unwrap_err().contains("use 1 to 2"));
        screens[1].key.clear();
        assert!(Edit::Screen("1".into(), Switch::On).apply(&mut s, last, &screens).is_err());
    }
}
