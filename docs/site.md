# The website

`site/` holds IE Recomp's small website in six languages (English, French, Spanish, Italian, German, Japanese), built by `site/build.py`
for search engines and new players, with everything they read:

- titles, descriptions, `hreflang` across all six languages (`en`, `fr`, `es`, `it`, `de`, `ja`, plus `x-default`), Open Graph and Twitter cards (`site/og.png`);
- structured data (schema.org): the site, the project, the software (`SoftwareApplication`, `VideoGame`,
  with the latest launcher version) and the questions (`FAQPage`);
- `robots.txt` (everyone allowed, AI crawlers included), `sitemap.xml` (all six pages with `xhtml:link` cross-links and today's date),
  `llms.txt` (the project in a few lines), a `404.html` that is not indexed;
- the Google and Bing verification tags and the IndexNow key, from repository variables.

Try it locally: `python3 site/build.py --out _site --url http://localhost:8000/ --version 0.1.32`, then
`python3 -m http.server -d _site`.

## Putting it online (GitHub Pages, free)

The **Site** workflow (`.github/workflows/site.yml`) is off until the variable `SITE_URL` exists.

1. Settings › Pages › Build and deployment › Source: **GitHub Actions**.
2. Settings › Secrets and variables › Actions › Variables: `SITE_URL` = `https://nassct.github.io/ie-recomp/`
   (with a domain later: `https://<domain>/`, and the domain in Settings › Pages › Custom domain).
3. Actions › Site › Run workflow. The site is online a minute later.

It is then rebuilt by itself when `site/` or `docs/media/` changes on `main`, after every launcher release
(new version number in the page) and every Monday, and IndexNow tells Bing, Yandex, Seznam and Naver.

## Search engines

- **Google Search Console** (search.google.com/search-console): add the property (URL prefix = `SITE_URL`),
  choose "HTML tag", copy only the `content="…"` value into the variable `GOOGLE_SITE_VERIFICATION`,
  run the workflow, then press Verify. Then Sitemaps › `sitemap.xml`.
- **Bing Webmaster Tools** (bing.com/webmasters): "Import from Google Search Console" once Google is
  verified, or the `msvalidate.01` tag in `BING_SITE_VERIFICATION`. Bing also feeds DuckDuckGo, Yahoo,
  Ecosia and AI search engines.
- **IndexNow**: any 32 letters and digits in `INDEXNOW_KEY` (the workflow publishes `<key>.txt` and pings
  after each build).

On a `github.io` project address, `robots.txt` is not at the root of the host, so engines do not read it:
the sitemap still works when given in Search Console. A custom domain fixes this.
