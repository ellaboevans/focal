// GET /api/release: the latest Focal release, as
// { "version": "1.1.0", "size": 5897225, "downloads": 1234 }. "size" is
// Focal.dmg's size in bytes; "downloads" counts Focal.dmg across every release.
// Cached like /api/stars: GitHub is asked about once an hour per region, and
// GITHUB_TOKEN in the Vercel project lifts the rate limit.
const REPO = "ellaboevans/focal";
const ASSET = "Focal.dmg";

module.exports = async (req, res) => {
  const headers = { Accept: "application/vnd.github+json", "User-Agent": "focal-site" };
  if (process.env.GITHUB_TOKEN) headers.Authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
  const gh = async (path) => {
    const r = await fetch(`https://api.github.com/repos/${REPO}${path}`, { headers });
    if (!r.ok) throw new Error(`GitHub answered ${r.status} for ${path}`);
    return r.json();
  };
  try {
    const [latest, all] = await Promise.all([gh("/releases/latest"), gh("/releases?per_page=100")]);
    const dmg = (release) => (release.assets || []).find((a) => a.name === ASSET);
    const downloads = all.reduce((sum, release) => sum + (dmg(release)?.download_count || 0), 0);
    res.setHeader("Cache-Control", "public, s-maxage=3600, stale-while-revalidate=86400");
    res.status(200).json({ version: latest.tag_name.replace(/^v/, ""), size: dmg(latest)?.size ?? null, downloads });
  } catch (err) {
    // Try again in five minutes; the page keeps the version written into it meanwhile.
    res.setHeader("Cache-Control", "public, s-maxage=300");
    res.status(502).json({ version: null, error: String(err.message || err) });
  }
};
