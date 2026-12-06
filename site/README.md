# Focal's landing page

One static page, no build step: `index.html` with its CSS and script inline,
and the icon and screenshot in `img/`. Type is the system font (San Francisco
on Apple devices, as most Mac app sites use), with Inter (SIL Open Font
License, `fonts/OFL.txt`) hosted here for everyone else, so the page makes no
third-party requests.

The demos are plain HTML: each `.scene` is a small desktop whose `.fx`
overlay sits just below the front window with `backdrop-filter`, as Focal's
overlay does, and the script applies Focal's rules to it (toggle, peek,
desktop click, file drag, the sweep from the pointer).

Preview it with `python3 -m http.server -d site` and open http://localhost:8000.

It is published to GitHub Pages by `.github/workflows/pages.yml` when `site/`
changes on `main`. Turn that on once in the repository's Settings › Pages ›
Build and deployment › Source: GitHub Actions.
