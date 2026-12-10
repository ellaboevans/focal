//! What the Mac and Windows updaters share (ADR-036): where the feeds are,
//! the key updates are signed with, and reading a feed's newest version
//! (Windows checks the feed itself, so it can show a reminder instead of a
//! window; the Mac leaves that to Sparkle).

/// The Mac's feed, read by Sparkle.
pub const MAC_FEED: &str = "https://tryfocal.elabo.me/appcast/macos.xml";
/// Windows' feed, read by Focal's daily check and by WinSparkle.
pub const WINDOWS_FEED: &str = "https://tryfocal.elabo.me/appcast/windows.xml";

/// The Ed25519 public key every update is signed with, base64.
pub fn public_key() -> &'static str {
    include_str!("../../../packaging/sparkle-public-key.txt").trim()
}

/// How often the daily check runs, in seconds.
pub const CHECK_INTERVAL: u64 = 24 * 60 * 60;

/// The newest version a feed offers: the greatest of its items'
/// `sparkle:shortVersionString`s, or `sparkle:version`s where an item has
/// none. Elements and enclosure attributes both count, as in Sparkle.
pub fn newest(feed: &str) -> Option<String> {
    feed.split("<item")
        .skip(1)
        .filter_map(|item| {
            let item = item.split("</item>").next().unwrap_or(item);
            field(item, "sparkle:shortVersionString").or_else(|| field(item, "sparkle:version"))
        })
        .filter(|v| parse(v).is_some())
        .max_by(|a, b| compare(a, b))
}

/// `name` as an element (`<name>v</name>`) or an attribute (`name="v"`).
fn field(item: &str, name: &str) -> Option<String> {
    let element = item
        .split(&format!("<{name}>"))
        .nth(1)
        .and_then(|rest| rest.split(&format!("</{name}>")).next());
    let attribute = || item.split(&format!("{name}=\"")).nth(1).and_then(|rest| rest.split('"').next());
    element.or_else(attribute).map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// A dotted version's numbers: `1.10.2` is `[1, 10, 2]`.
fn parse(version: &str) -> Option<Vec<u64>> {
    version.split('.').map(|part| part.parse().ok()).collect()
}

fn compare(a: &str, b: &str) -> std::cmp::Ordering {
    let (a, b) = (parse(a).unwrap_or_default(), parse(b).unwrap_or_default());
    let len = a.len().max(b.len());
    let pad = |v: &[u64]| v.iter().copied().chain(std::iter::repeat(0)).take(len).collect::<Vec<_>>();
    pad(&a).cmp(&pad(&b))
}

/// `candidate` is a later version than `running`.
pub fn is_newer(candidate: &str, running: &str) -> bool {
    parse(candidate).is_some() && parse(running).is_some() && compare(candidate, running).is_gt()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = r#"<rss><channel><title>Focal</title>
        <item><title>Focal 1.5.0</title><sparkle:version>1.5.0</sparkle:version>
          <sparkle:shortVersionString>1.5.0</sparkle:shortVersionString><enclosure url="a" /></item>
        <item><title>Focal 1.10.0</title><enclosure url="b" sparkle:version="1.10.0" /></item>
        <item><title>Bad</title><sparkle:shortVersionString>next</sparkle:shortVersionString></item>
    </channel></rss>"#;

    #[test]
    fn finds_the_newest_item() {
        assert_eq!(newest(FEED).as_deref(), Some("1.10.0"));
    }

    #[test]
    fn an_empty_feed_offers_nothing() {
        assert_eq!(newest("<rss><channel><title>Focal</title></channel></rss>"), None);
        assert_eq!(newest("not a feed"), None);
    }

    #[test]
    fn compares_numbers_not_text() {
        assert!(is_newer("1.10.0", "1.9.3"));
        assert!(is_newer("1.5", "1.4.9"));
        assert!(!is_newer("1.5.0", "1.5"));
        assert!(!is_newer("1.4.0", "1.5.0"));
        assert!(!is_newer("1.5.0-beta", "1.4.0"));
    }

    #[test]
    fn the_key_is_32_bytes_of_base64() {
        let key = public_key();
        assert_eq!(key.len(), 44);
        assert!(key.ends_with('='));
    }
}
