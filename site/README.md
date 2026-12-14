# Focal's landing page

One static page, no build step: `index.html` with its CSS and script inline,
and the icon and the 1200×630 share card (`img/og.jpg`) in `img/`. Type is
Geist, with Geist Mono for code (SIL Open Font License, `fonts/OFL.txt`),
hosted here so the page makes no third-party requests. A resized Arial stands
in until Geist loads, so text doesn't move when it arrives.

The page is dark only, in sheets: rounded panels on a near-black page, a
floating pill navigation bar, and Focal's violet for the main action. The
colours are tokens at the top of the style sheet; every text colour passes
WCAG AA on every ground it sits on (the comment there lists the lowest
pairs). Keep it that way when adding a colour.

**The demo** shows three moments (on a call, in a café, with a guest) as tabs
over a small desktop. The window in front stays sharp and the others blur, as
Focal does; switching moments moves the windows and the blur. The moments are
the `SCENES` object in the script. It plays on its own, with a progress bar
on the selected tab, only while it's on screen and the pointer isn't over it.
Choosing a moment, or the pause button, stops it. The tabs follow the ARIA
tabs pattern (arrow keys, Home and End).

**Motion.** The hero comes in one piece at a time (`.load`, ordered by
`--d`), then the highlighter marks sweep in. Sections rise in as they scroll
into view (`.reveal`, staggered by `--i`, run by an IntersectionObserver).
Cards lift on hover with a light that follows the pointer (`data-spot`), and
each feature card's picture reacts too. The FAQ opens and closes smoothly.
Content is hidden for its entrance only once the script has run (`html.js`),
so the page reads fully without JavaScript. With Reduce Motion everything
arrives in place, and the demo doesn't play on its own.

**Visitor's system.** A script in the head sets `data-os-detected` on
`<html>` before first paint: `mac`, `windows` or empty (a phone, Linux…).
On Windows the Windows download comes first and takes the primary style,
the demo's guest banner says Windows Hello, and text that differs by system
(elements marked `data-os`) shows the Windows version. Add `?os=windows` or
`?os=mac` to the URL to see either one on any computer.

Preview it with `python3 -m http.server -d site` and open http://localhost:8000.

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
entries are written as plain `<h4>New</h4>`. With `?have=<version>` (Focal's
Check for Updates… in 1.2.0 to 1.4.0) a bar at the top says whether a newer
version is out and marks the releases since yours.

`changelog.html` and `windows.html` copy the base styles (tokens, navigation,
buttons, footer, motion) from `index.html`; keep the three in step.

`support.html` (served at `/support`, linked as "Support Focal" in every
footer) asks for donations: what they pay for, a Paystack button
(`paystack.shop/pay/supportfocal`, which sends people back to
`/support?thanks=1` to show a thank-you), and a USDT address on Tron (TRC20)
with Binance's own QR code in `img/usdt-trc20-qr.png`. If the address or its
network changes, update the address, the chips, the warning and the QR code
together, and check the new QR code scans to the same address.

Share cards, 1200×630: `img/og.jpg` (home), `img/og-changelog.jpg` and
`img/og-windows.jpg`. Each shows one window sharp on the blurred wallpaper,
with the page's line below it. They're drawn in `site-src/og/` (`home.html`,
`changelog.html`, `windows.html`); run `site-src/og/render.sh` after changing
one, then bump the `?v=` on that page's `og:image` and `twitter:image` tags so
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
