// GET /api/stars: Focal's GitHub star count, as { "stars": 123 }.
// Vercel's CDN keeps each answer for an hour, so GitHub is asked at most about
// once an hour per region, visitors' browsers never contact GitHub, and the
// unauthenticated API limit (60 an hour) is never reached. Set GITHUB_TOKEN in
// the Vercel project to lift that limit anyway.
module.exports = async (req, res) => {
  const headers = { Accept: "application/vnd.github+json", "User-Agent": "focal-site" };
  if (process.env.GITHUB_TOKEN) headers.Authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
  try {
    const r = await fetch("https://api.github.com/repos/ellaboevans/focal", { headers });
    if (!r.ok) throw new Error(`GitHub answered ${r.status}`);
    const { stargazers_count: stars } = await r.json();
    res.setHeader("Cache-Control", "public, s-maxage=3600, stale-while-revalidate=86400");
    res.status(200).json({ stars });
  } catch (err) {
    // Try again in five minutes; the page shows the button without a count meanwhile.
    res.setHeader("Cache-Control", "public, s-maxage=300");
    res.status(502).json({ stars: null, error: String(err.message || err) });
  }
};
