# Focal's landing page

One static page, no build step: `index.html` with its CSS and script inline,
the icon and screenshot in `img/`, and Bodoni Moda (SIL Open Font License,
`fonts/OFL.txt`) hosted here so the page makes no third-party requests.

Preview it with `python3 -m http.server -d site` and open http://localhost:8000.

It is published to GitHub Pages by `.github/workflows/pages.yml` when `site/`
changes on `main`. Turn that on once in the repository's Settings › Pages ›
Build and deployment › Source: GitHub Actions.
