# Focal's landing page

Four static pages, no build step: `index.html` (the home page),
`changelog.html`, `windows.html` and `support.html`, each with its CSS and
script inline. The icon and the 1200×630 share cards are in `img/`, and the
abstract art in `img/art/`. Headlines are set in Instrument Serif (with its
italic for the accent word), everything else in Geist, and code and small
labels in Geist Mono (all SIL Open Font License, `fonts/OFL.txt`), hosted here
so the pages make no third-party requests. Resized system fonts stand in
until they load, so text barely moves when they arrive.

The pages are dark only: near-black, with Focal's art behind every section,
translucent surfaces over it, a floating glass navigation bar, a pearl button
for the main action, and the iris colours (cyan, green, amber, ember, violet)
as a gradient for accents. The colours are tokens at the top of the style
sheet.

**Shared base styles.** Each page's `<style>` starts with the same block,
between `/* ======== Shared base: start ========` and `Shared base: end`:
fonts, tokens, navigation, buttons, art, surfaces, footer, motion, and the
settings people choose. Edit it in `index.html` only, then run
`python3 scripts/sync-site-base.py` to copy it to the other pages; CI checks
they match. Each page's own styles follow the block.

**The art** (`img/art/hero`, `aurora`, `ember`, `dusk` and `tide`, as WebP,
each with a 1200-wide `-sm` version) is soft folds of light in the iris
colours, drawn by a shader in `site-src/art/art.html`, procedural like the
icon. Run `site-src/art/render.sh` (Chrome and `cwebp`) after changing it; it
also draws the DMG window's art. In the pages it appears as:
- `.page-art`: the drifting art at the top of a page, behind its heading, with
  a dark pool (`--scrim`) under the text.
- `.art-bg` inside a `.scene`: art behind one section, placed with `--pos`,
  strength `--a`, edges faded with `--mask`, and `--inset` to bleed past the
  section (to the window's edges: `--inset: -140px calc(50% - 50vw)`).
- `.ambient`: the same, fixed behind a whole long page, faint.
Big surfaces over art (`.surface`) are tinted rather than blurred, as the art
is already soft and scrolling stays smooth; `.glass` blurs, for small things.
A heading block that sits straight on art gets `.pool`, a dark pool under it.

**Accessibility.** Every text colour passes WCAG AA against what is actually
drawn behind it, art included. That was measured, not assumed: each page was
rendered at 1440 and 390 px wide with its text hidden, and each run of text
compared with the pixels under it (the worst 5%, at the worst scroll
position). The lowest is about 5:1. When you add text over art, give it a
surface, a scrim or a pool, and check it. The pages also follow the settings
people choose: Reduce Motion (everything arrives in place, the art stays
still, the demo doesn't play on its own), Reduce Transparency (surfaces turn
solid), Increase Contrast (brighter secondary text and edges, quieter art)
and forced colours, Windows' contrast themes (the art steps aside, controls
keep their edges). Buttons are named by their visible text, so voice control
works by saying what you see. Every page has a skip link, keeps its focus
ring visible and clear of the fixed navigation, reflows to 320 px wide, and
keeps its text whole with WCAG's text spacing.

**The demo** is a small desktop with three moments (on a call, in a café,
with a guest) as tabs. It works as Focal does: a blur layer (`.veil`) sits
above every window but the one in front. Clicking a window brings it in front
(under Guest Lock, it nudges the unlock banner instead), and the Focal switch
sweeps the blur off and on from the menu-bar icon. The moments and their
windows are the `SCENES` object in the script, drawn by the `KINDS`
templates. It plays on its own, with a progress bar on the selected tab, only
while it's on screen and the pointer isn't over it. Choosing a moment, or the
pause button, stops it. The tabs follow the ARIA tabs pattern (arrow keys,
Home and End).

**Motion.** The hero comes in one piece at a time (`.load`, ordered by `--d`),
rising out of a blur, while the art drifts slowly. The statement under the
demo brings each word into focus as it scrolls up. Sections rise in as they
scroll into view (`.reveal`, staggered by `--i`, run by an
IntersectionObserver). Cards lift on hover with a light that follows the
pointer (`data-spot`). The FAQ opens and closes smoothly. Content is hidden
for its entrance only once the script has run (`html.js`), so the page reads
fully without JavaScript.

**Visitor's system.** A script in the head sets `data-os-detected` on
`<html>` before first paint: `mac`, `windows` or empty (a phone, Linux…).
On Windows the Windows download comes first and takes the primary style,
the demo's guest banner says Windows Hello, and text that differs by system
(elements marked `data-os`) shows the Windows version. Add `?os=windows` or
`?os=mac` to the URL to see either one on any computer.

Preview it with `node scripts/serve-site.mjs` (Node 18 or later, no
packages) and open http://localhost:8000. It serves the site as Vercel does:
clean URLs (`/changelog`, `/windows`, `/support`), the headers in
`vercel.json`, and the functions in `api/`, run in Node and asking GitHub, so
the version, download count and stars show as they will live. `--no-api`
leaves GitHub alone, `--port` picks another port. (A plain
`python3 -m http.server -d site` also works for the home page, but its links
to the other pages need clean URLs.)

It is hosted on Vercel at https://tryfocal.elabo.me. The Vercel project's
Root Directory is `site`, with the "Other" preset and no build command, so
`main` goes to production and every other branch gets a preview link.
`vercel.json` keeps fonts and images cached and the page itself fresh.

The download buttons link to `releases/latest/download/Focal.dmg` and
`Focal-Setup.exe`, so they always fetch the newest release and work without
JavaScript. A [Sileo](https://github.com/hiaaryan/sileo) toast (MIT) then
says what to do with the file; on Windows it links to the install guide. A
download that isn't for the visitor's system asks first. Sileo needs React,
so `site-src/toast/` bundles both into `js/toast.js` and `js/toast.css`,
which the page loads only when a download button is about to be used. To
rebuild after changing `site-src/toast/toast.js`, run `npm ci && npm run build`
in that folder and commit the files in `site/js/`.

`api/release.js` (a Vercel function, cached for an hour) gives the latest
version and the downloads across all releases. The version written into the
page is only the fallback; the download count shows from 100
(`DOWNLOADS_FROM` in `index.html`).

The GitHub link in the footer shows the star count from 25 stars up
(`SHOW_FROM`), from `api/stars.js`, cached for an hour like the release, so
visitors never contact GitHub themselves. Setting `GITHUB_TOKEN` in the
Vercel project lifts GitHub's rate limit, though the cache keeps well under
it. The footer also links to the contributing guide.

`api/contributors.js` lists everyone with a merged pull request. The home page
no longer has a Community section, so nothing calls it for now; it stays for
when contributors are shown again.

`windows.html` (served at `/windows`) walks Windows users through installing the unsigned beta: the browser's download warning, SmartScreen's "Windows protected your PC", the installer and the tray icon. The screens are drawn in HTML and CSS, simplified, with a violet ring on what to click, and each picture scales down to fit a phone. A step bar follows the step being read (hidden on phones). The download toast on Windows, the home page's closing section and FAQ, the changelog and the README link to it. Once the installer is code-signed, trim it to the steps that remain.

`changelog.html` (served at `/changelog`) lists every release, newest first,
and explains how releases work. Entries are written by hand: see
docs/releasing.md. The "Current" badge follows `/api/release`. Each release is a panel;
the script colours each section's tag (New, Fixed, Improved, Thanks) from its heading, so
entries are written as plain `<h4>New</h4>` (the update window's notes are
read from them; the script tells assistive tech they're level 3, under each
release's `<h2>`). Each release is `<article class="release surface">`. With `?have=<version>` (Focal's
Check for Updates… in 1.2.0 to 1.4.0) a bar at the top says whether a newer
version is out and marks the releases since yours.

`changelog.html`, `windows.html` and `support.html` share the base styles in
`index.html` (see Shared base styles above).

`support.html` (served at `/support`, linked as "Support Focal" in every
footer) asks for donations: what they pay for, a Paystack button
(`paystack.shop/pay/supportfocal`, which sends people back to
`/support?thanks=1` to show a thank-you), and a USDT address on Tron (TRC20)
with Binance's own QR code in `img/usdt-trc20-qr.png`. If the address or its
network changes, update the address, the chips, the warning and the QR code
together, and check the new QR code scans to the same address.

Share cards, 1200×630: `img/og.jpg` (home), `img/og-changelog.jpg`,
`img/og-windows.jpg` and `img/og-support.jpg`. Each is the page's headline
in Instrument Serif beside Focal's icon in a sharp lens, with the page's art
blurred around it (the same idea as the DMG window). They're drawn in
`site-src/og/` (`home.html`, `changelog.html`, `windows.html`,
`support.html`); run `site-src/og/render.sh` after changing one, then bump the `?v=` on that page's `og:image` and `twitter:image` tags so
social sites fetch the new picture.

**For AI assistants and agents.** `llms.txt` (the [llms.txt](https://llmstxt.org)
format) introduces Focal and links to a Markdown version of each page:
`index.md`, `guide.md` (every feature, shortcut, command and setting, which
has no HTML page), `windows.md` and `support.md`, all written by hand, and
`changelog.md`. `llms-full.txt` holds all of them in one file. Each HTML page
points at its Markdown version with `<link rel="alternate" type="text/markdown">`.
`changelog.md` and `llms-full.txt` are generated: run
`python3 scripts/build-llms.py` after changing the changelog or any of the
hand-written files, and CI checks they're up to date. When a page's text
changes, change its `.md` too. `vercel.json` serves them as UTF-8 text.

The home page's "Ask an AI" section opens ChatGPT, Claude, Perplexity, Gemini
or Grok with a question (in each link's `q` parameter), and copies the
question too, for assistants that don't fill it in. The question carries the
key facts itself and points at `llms.txt` for the rest, because an assistant
may not open links: ChatGPT only browses with search on (its link adds
`hints=search`), and others answer from their search index, which may not
have the file yet. When the key facts in `llms.txt` change, change the
question to match. The logos are from [LobeHub Icons](https://github.com/lobehub/lobe-icons)
(MIT). `robots.txt` allows everyone and points at `sitemap.xml`; add new pages
to the sitemap.
