// GET /api/contributors: the people who have helped build Focal, as
// { "contributors": [{ "login", "id", "url", "prs", "since" }] }, in the order
// they first contributed ("since" is their first merged pull request; people
// found only through commits have none and come last).
// People are found from merged pull requests as well as GitHub's contributor
// list. A commit counts in that list only when its email is linked to a GitHub
// account, so it can miss someone whose pull request was merged. The maintainer
// is left out because the page shows them already, under either of their
// GitHub accounts. Cached like /api/stars:
// GitHub is asked about once an hour per region (GITHUB_TOKEN lifts the limit).
const REPO = "ellaboevans/focal";
const MAINTAINERS = new Set(["ellaboevans", "evans-elabo"]);

module.exports = async (req, res) => {
  const headers = { Accept: "application/vnd.github+json", "User-Agent": "focal-site" };
  if (process.env.GITHUB_TOKEN) headers.Authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
  const gh = async (path) => {
    const r = await fetch(`https://api.github.com/repos/${REPO}${path}`, { headers });
    if (!r.ok) throw new Error(`GitHub answered ${r.status} for ${path}`);
    return r.json();
  };
  try {
    // The 100 most recently updated closed pull requests are plenty for now.
    const [pulls, committers] = await Promise.all([
      gh("/pulls?state=closed&sort=updated&direction=desc&per_page=100"),
      gh("/contributors?per_page=100"),
    ]);
    const people = new Map();
    const person = (user) => {
      if (!user || user.type !== "User" || MAINTAINERS.has(user.login.toLowerCase())) return null;
      if (!people.has(user.login)) {
        people.set(user.login, { login: user.login, id: user.id, url: user.html_url, prs: 0, since: null });
      }
      return people.get(user.login);
    };
    for (const pr of pulls) {
      const p = pr.merged_at && person(pr.user);
      if (!p) continue;
      p.prs += 1;
      if (!p.since || pr.merged_at < p.since) p.since = pr.merged_at;
    }
    for (const c of committers) person(c);
    const contributors = [...people.values()].sort((a, b) =>
      a.since && b.since ? a.since.localeCompare(b.since) : a.since ? -1 : b.since ? 1 : b.prs - a.prs);
    res.setHeader("Cache-Control", "public, s-maxage=3600, stale-while-revalidate=86400");
    res.status(200).json({ contributors });
  } catch (err) {
    // Try again in five minutes; the page keeps its last list meanwhile.
    res.setHeader("Cache-Control", "public, s-maxage=300");
    res.status(502).json({ contributors: null, error: String(err.message || err) });
  }
};
