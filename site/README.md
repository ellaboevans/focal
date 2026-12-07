# Focal's landing page

One static page, no build step: `index.html` with its CSS and script inline,
and the icon and the 1200×630 share card (`img/og.jpg`) in `img/`. Type is
Geist, with Geist Mono for code (SIL Open Font License, `fonts/OFL.txt`),
hosted here so the page makes
no third-party requests. A resized Arial stands in until Geist loads, so text
doesn't move when it arrives. The demo windows and Focal's quick panel keep
the macOS system font, since they show macOS.

The demos dress as the visitor's system. A script in the head sets
`data-platform` on `<html>` before first paint: `windows` on Windows,
otherwise `mac`. On Windows the scenes get a taskbar with Focal's icon in
the tray (a click turns the blur off and on, as the real icon's left click
does), Windows title-bar buttons and Segoe UI. The quick panel gives way to
a working copy of Focal's settings window (`#swin`): its Look, Gradient and
texture, and Gestures pages, with the app's own labels and choices. Its
other pages are listed but dimmed, as the demo has nothing to show for them.
The window lays itself out by its own width (a container query), so on a
narrow screen the sidebar becomes tabs. Text that differs by system
(shortcuts, the menu bar or the tray, VoiceOver or Narrator, the shell) is a
pair of elements marked `data-os`. Add `?os=windows` or `?os=mac` to the URL
to see either one on any computer.

The demos are plain HTML: each `.scene` is a small desktop whose `.fx`
overlay sits just below the front window with `backdrop-filter`, as Focal's
overlay does, and the script applies Focal's rules to it (toggle, peek,
desktop click, file drag, the sweep from the pointer). A scene's `keeps`
option names windows kept sharp besides the front one, which is how the Side
by side cards show pinning and app groups: those windows sit above the
overlay too.

Preview it with `python3 -m http.server -d site` and open http://localhost:8000.

It is hosted on Vercel at https://tryfocal.elabo.me. The Vercel project's
Root Directory is `site`, with the "Other" preset and no build command, so
`main` goes to production and every other branch gets a preview link.
`vercel.json` keeps fonts and images cached and the page itself fresh.

The download buttons show a [Sileo](https://github.com/hiaaryan/sileo) toast
(MIT) saying what to do with the downloaded file. Sileo needs React,
so `site-src/toast/` bundles both into `js/toast.js` and `js/toast.css`,
which the page loads only when a download button is about to be used. To
rebuild after changing `site-src/toast/toast.js`, run `npm ci && npm run build`
in that folder and commit the files in `site/js/`.

The GitHub star buttons (navbar and the Get section) show the star count
from 25 stars up. `api/stars.js` is a Vercel function that fetches it from
GitHub, and Vercel's CDN keeps each answer for an hour, so visitors never
contact GitHub themselves. Change `SHOW_FROM` in `index.html` to show the
count sooner or later. Setting `GITHUB_TOKEN` in the Vercel project lifts
GitHub's rate limit, though the cache keeps well under it.

The Community section lists everyone with a merged pull request. Cards are in
the order people first contributed: the first says "First contributor", the
rest "Contributor". `api/contributors.js`
builds the list from merged pull requests and GitHub's contributor list, cached
for an hour like the stars. It uses pull requests because a commit whose email
isn't linked to a GitHub account doesn't count in GitHub's own list. The
maintainer's card and the "You, next?" card are fixed in `index.html`. The
contributor cards written there are the list as of the last edit: the function's
list replaces them. Add new contributors there now and then, so the page still
shows them if the function fails or isn't running (as on a plain file server).
Avatars load from `/avatars/<id>`, which `vercel.json` rewrites to GitHub's
avatar server, so visitors don't contact GitHub for those either. The thanks
to stargazers gives the count from `SHOW_FROM` stars up, and says "everyone"
below that.

Special thanks, for help that isn't code, is a hand-written list in the same
section of `index.html`. Ransford Genesis is on it for signing and notarizing
the Mac download.

The download buttons link to `releases/latest/download/Focal.dmg`, so they
always fetch the newest release, and a Sileo toast explains the next step.
On Windows the script points them at `Focal-Setup.exe` instead, and shows the
Windows text in the Get section (elements marked `data-os`); links marked
`data-download="mac"` or `"windows"` keep their file. A download that isn't
for the visitor's system asks first. `api/release.js` gives the latest
version, the size of each download and their downloads across all releases
(cached for an hour), which keep the Get section and the footer current. The download
count shows from 100 (`DOWNLOADS_FROM` in `index.html`). The version written
into the page is only the fallback.

`windows.html` (served at `/windows`) walks Windows users through installing the unsigned beta: the browser's download warning, SmartScreen's "Windows protected your PC", the installer and the tray icon. The screens are drawn in HTML and CSS, simplified, with a gold ring on what to click. The download toast on Windows, the Get section, the FAQ, the changelog and the README link to it. Once the installer is code-signed, trim it to the steps that remain.

`changelog.html` (served at `/changelog`) lists every release, newest first,
and explains how releases work. Entries are written by hand: see
docs/releasing.md. The "Current" badge follows `/api/release`. The page
copies the base styles from `index.html`, so keep the two in step.

Share cards: `img/og.jpg` for the home page and `img/og-changelog.jpg` for the
changelog, both 1200×630. The changelog card is drawn in
`site-src/og/changelog.html`; run `site-src/og/render.sh` after changing it.
