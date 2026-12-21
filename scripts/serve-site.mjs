#!/usr/bin/env node
// Serves site/ on your computer the way Vercel serves it in production, so
// every page can be tried before it ships:
//
//   node scripts/serve-site.mjs            # http://localhost:8000
//   node scripts/serve-site.mjs --port 3000
//   node scripts/serve-site.mjs --no-api   # no requests to GitHub
//
// What it copies from Vercel, reading site/vercel.json:
// - Clean URLs: /changelog serves changelog.html, and /changelog.html
//   redirects to /changelog.
// - The "headers" rules (Content-Type for the Markdown pages and llms.txt,
//   nosniff, Referrer-Policy). Caching headers are replaced with no-store, so
//   a reload always shows your latest edit.
// - The "rewrites" to other sites (the contributors' avatars) become redirects.
// - The functions in site/api/ (/api/release, /api/stars, ...) run here, in
//   Node, asking GitHub like the real ones do. Answers are kept for 10 minutes
//   to stay well under GitHub's limit of 60 requests an hour without a token;
//   set GITHUB_TOKEN to lift it. With --no-api they answer 503 instead, and
//   the pages fall back to the version written into them.
//
// Node 18 or later, no packages. It only listens on 127.0.0.1.
import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { createRequire } from "node:module";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "site");
const args = process.argv.slice(2);
const flag = (name) => args.includes(name);
const value = (name, fallback) => {
  const i = args.indexOf(name);
  return i >= 0 && args[i + 1] ? args[i + 1] : fallback;
};
if (flag("--help") || flag("-h")) {
  console.log("Usage: node scripts/serve-site.mjs [--port 8000] [--no-api]");
  process.exit(0);
}
const PORT = Number(value("--port", process.env.PORT || 8000));
const API = !flag("--no-api");

const config = JSON.parse(fs.readFileSync(path.join(ROOT, "vercel.json"), "utf8"));

// Vercel's source patterns are path-to-regexp: "/fonts/(.*)", "/avatars/:id(\\d+)".
// The ones in vercel.json are plain enough to turn into regular expressions.
const toRegExp = (source) =>
  new RegExp(
    "^" +
      source
        .replace(/:(\w+)\(/g, "(?<$1>")
        .replace(/:(\w+)/g, "(?<$1>[^/]+)") +
      "$",
  );
const headerRules = (config.headers || []).map((h) => ({ re: toRegExp(h.source), headers: h.headers }));
const rewrites = (config.rewrites || []).map((r) => ({ re: toRegExp(r.source), destination: r.destination }));

const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".mjs": "text/javascript; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".xml": "application/xml; charset=utf-8",
  ".md": "text/markdown; charset=utf-8",
  ".txt": "text/plain; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".jpeg": "image/jpeg",
  ".webp": "image/webp",
  ".avif": "image/avif",
  ".ico": "image/x-icon",
  ".woff2": "font/woff2",
};

const applyHeaders = (res, pathname) => {
  for (const rule of headerRules) {
    if (!rule.re.test(pathname)) continue;
    for (const { key, value } of rule.headers) {
      if (key.toLowerCase() !== "cache-control") res.setHeader(key, value);
    }
  }
  res.setHeader("Cache-Control", "no-store");
};

// A file inside site/, or null. Never anything outside it.
const fileFor = (pathname) => {
  const full = path.resolve(ROOT, "." + pathname);
  if (full !== ROOT && !full.startsWith(ROOT + path.sep)) return null;
  try {
    const stat = fs.statSync(full);
    if (stat.isFile()) return full;
    if (stat.isDirectory()) {
      const index = path.join(full, "index.html");
      if (fs.existsSync(index)) return index;
    }
  } catch {}
  return null;
};

// ---------- The functions in site/api ----------
const require = createRequire(import.meta.url);
const cache = new Map();
const CACHE_MS = 10 * 60 * 1000;

const runFunction = async (name, req, res, url) => {
  if (!/^[\w-]+$/.test(name)) return false;
  const file = path.join(ROOT, "api", `${name}.js`);
  if (!fs.existsSync(file)) return false;
  if (!API) {
    res.writeHead(503, { "Content-Type": "application/json; charset=utf-8", "Cache-Control": "no-store" });
    res.end(JSON.stringify({ error: "The API is off (--no-api)." }));
    log(503, req.method, url.pathname);
    return true;
  }
  const key = url.pathname + url.search;
  const hit = cache.get(key);
  if (hit && Date.now() - hit.at < CACHE_MS) {
    res.writeHead(hit.status, hit.headers);
    res.end(hit.body);
    log(hit.status, req.method, url.pathname, "(cached)");
    return true;
  }
  delete require.cache[require.resolve(file)]; // pick up edits to the function
  const handler = require(file);
  // Just enough of Vercel's request and response helpers for these functions.
  const out = { status: 200, headers: { "Cache-Control": "no-store" }, body: "" };
  const shim = {
    status(code) { out.status = code; return shim; },
    setHeader(k, v) { if (k.toLowerCase() !== "cache-control") out.headers[k] = v; return shim; },
    json(data) { out.headers["Content-Type"] = "application/json; charset=utf-8"; out.body = JSON.stringify(data); return shim; },
    send(data) { out.body = typeof data === "string" ? data : JSON.stringify(data); return shim; },
    end(data) { if (data !== undefined) out.body = String(data); return shim; },
  };
  req.query = Object.fromEntries(url.searchParams);
  try {
    await handler(req, shim);
  } catch (err) {
    out.status = 500;
    out.headers["Content-Type"] = "application/json; charset=utf-8";
    out.body = JSON.stringify({ error: String(err?.message || err) });
  }
  if (out.status === 200) cache.set(key, { at: Date.now(), ...out });
  res.writeHead(out.status, out.headers);
  res.end(out.body);
  log(out.status, req.method, url.pathname);
  return true;
};

// ---------- Requests ----------
const dim = (s) => (process.stdout.isTTY ? `\x1b[2m${s}\x1b[0m` : s);
const log = (status, method, pathname, note = "") => {
  const colour = status >= 400 ? 31 : status >= 300 ? 33 : 32;
  const code = process.stdout.isTTY ? `\x1b[${colour}m${status}\x1b[0m` : String(status);
  console.log(`${code} ${method} ${pathname} ${dim(note)}`.trimEnd());
};

const server = http.createServer(async (req, res) => {
  let url;
  try {
    url = new URL(req.url, `http://${req.headers.host || "localhost"}`);
  } catch {
    res.writeHead(400).end();
    return;
  }
  let pathname;
  try {
    pathname = decodeURIComponent(url.pathname);
  } catch {
    res.writeHead(400).end();
    return;
  }
  if (req.method !== "GET" && req.method !== "HEAD") {
    res.writeHead(405, { Allow: "GET, HEAD" }).end();
    log(405, req.method, pathname);
    return;
  }

  // Functions.
  const api = /^\/api\/([^/]+?)\/?$/.exec(pathname);
  if (api && (await runFunction(api[1], req, res, url))) return;

  // Rewrites to other sites become redirects.
  for (const r of rewrites) {
    const m = r.re.exec(pathname);
    if (!m || !/^https?:\/\//.test(r.destination)) continue;
    const to = r.destination.replace(/:(\w+)/g, (_, k) => encodeURIComponent(m.groups?.[k] ?? ""));
    res.writeHead(302, { Location: to }).end();
    log(302, req.method, pathname, `→ ${to}`);
    return;
  }

  // Clean URLs: /page.html → /page, and /index → /.
  if (config.cleanUrls && /\.html$/.test(pathname)) {
    let clean = pathname.replace(/\.html$/, "");
    if (clean.endsWith("/index")) clean = clean.slice(0, -"index".length);
    res.writeHead(308, { Location: (clean || "/") + url.search }).end();
    log(308, req.method, pathname, `→ ${clean || "/"}`);
    return;
  }
  let file = fileFor(pathname);
  if (!file && config.cleanUrls && !path.extname(pathname)) file = fileFor(pathname.replace(/\/$/, "") + ".html");

  if (!file) {
    const notFound = fileFor("/404.html");
    applyHeaders(res, pathname);
    res.writeHead(404, { "Content-Type": "text/html; charset=utf-8" });
    res.end(notFound ? fs.readFileSync(notFound) : `<!doctype html><title>Not found</title><p>Nothing at ${pathname.replace(/[<&]/g, "")}.</p><p><a href="/">Home</a></p>`);
    log(404, req.method, pathname);
    return;
  }
  applyHeaders(res, pathname);
  res.setHeader("Content-Type", TYPES[path.extname(file).toLowerCase()] || "application/octet-stream");
  res.writeHead(200);
  if (req.method === "HEAD") res.end();
  else fs.createReadStream(file).pipe(res);
  log(200, req.method, pathname);
});

server.on("error", (err) => {
  if (err.code === "EADDRINUSE") console.error(`Port ${PORT} is in use. Try: node scripts/serve-site.mjs --port ${PORT + 1}`);
  else console.error(err.message);
  process.exit(1);
});

server.listen(PORT, "127.0.0.1", () => {
  const base = `http://localhost:${PORT}`;
  const pages = fs
    .readdirSync(ROOT)
    .filter((f) => f.endsWith(".html"))
    .map((f) => (f === "index.html" ? "/" : "/" + f.replace(/\.html$/, "")))
    .sort((a, b) => (a === "/" ? -1 : b === "/" ? 1 : a.localeCompare(b)));
  console.log(`Focal's site, served from site/ at ${base}\n`);
  for (const p of pages) console.log(`  ${base}${p}`);
  console.log(`\n  Add ?os=windows or ?os=mac to see either system's text.`);
  console.log(`  API: ${API ? "on, asking GitHub (answers kept 10 minutes)" : "off (--no-api)"}. Ctrl+C stops.\n`);
});
