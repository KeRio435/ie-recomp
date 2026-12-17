"""Unit tests for site/build.py (6-language static website generator)."""

import html.parser
import importlib.util
import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BUILD_PY = ROOT / "site" / "build.py"
SITE_WORKFLOW = ROOT / ".github" / "workflows" / "site.yml"

spec = importlib.util.spec_from_file_location("site_build", BUILD_PY)
site_build = importlib.util.module_from_spec(spec)
spec.loader.exec_module(site_build)

EXPECTED_LANGS = ("en", "fr", "es", "it", "de", "ja")


def _forbidden_mentions_pattern() -> re.Pattern[str]:
    terms = [r"co-authored-by", r"generated\s+with"]
    hook = ROOT / ".git" / "hooks" / "commit-msg"
    if hook.is_file():
        m = re.search(r"grep -qiE '([^']+)'", hook.read_text(encoding="utf-8", errors="ignore"))
        if m:
            for item in m.group(1).split("|"):
                item = item.strip()
                if item and item.lower() != "cursor":
                    terms.append(re.escape(item))
    return re.compile("|".join(terms), re.IGNORECASE)


FORBIDDEN_MENTIONS_RE = _forbidden_mentions_pattern()


class _TagCollector(html.parser.HTMLParser):
    """Lightweight HTML5 structural validator and attribute collector."""

    VOID = {"meta", "link", "img", "br", "hr", "input", "source", "area", "base", "col", "embed", "param", "track", "wbr"}

    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.stack: list[str] = []
        self.unbalanced: list[str] = []
        self.links: list[dict[str, str]] = []
        self.anchors: list[dict[str, str]] = []
        self.imgs: list[dict[str, str]] = []
        self.metas: list[dict[str, str]] = []
        self.spans: list[dict[str, str]] = []
        self.ids: set[str] = set()
        self.html_lang: str | None = None
        self.jsonld: list[str] = []
        self._in_jsonld = False
        self._buf: list[str] = []

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        d = {k: (v or "") for k, v in attrs}
        if "id" in d and d["id"]:
            self.ids.add(d["id"])
        if tag == "html":
            self.html_lang = d.get("lang")
        elif tag == "link":
            self.links.append(d)
        elif tag == "a":
            self.anchors.append(d)
        elif tag == "img":
            self.imgs.append(d)
        elif tag == "meta":
            self.metas.append(d)
        elif tag == "span":
            self.spans.append(d)
        elif tag == "script" and d.get("type") == "application/ld+json":
            self._in_jsonld = True
            self._buf = []
        if tag not in self.VOID:
            self.stack.append(tag)

    def handle_endtag(self, tag: str) -> None:
        if tag == "script" and self._in_jsonld:
            self.jsonld.append("".join(self._buf))
            self._in_jsonld = False
        if tag in self.VOID:
            return
        if self.stack and self.stack[-1] == tag:
            self.stack.pop()
        else:
            self.unbalanced.append(f"unexpected </{tag}> with stack={self.stack}")

    def handle_data(self, data: str) -> None:
        if self._in_jsonld:
            self._buf.append(data)


class SiteBuildTests(unittest.TestCase):
    def test_texts_cover_all_six_languages_with_parity(self) -> None:
        self.assertEqual(tuple(site_build.TEXTS.keys()), EXPECTED_LANGS)
        en = site_build.TEXTS["en"]
        for lang, t in site_build.TEXTS.items():
            self.assertEqual(len(t["nav"]), len(en["nav"]), f"{lang}: nav length")
            self.assertEqual(len(t["features"]), len(en["features"]), f"{lang}: features length")
            self.assertEqual(len(t["how"]), len(en["how"]), f"{lang}: how length")
            self.assertEqual(len(t["faq"]), len(en["faq"]), f"{lang}: faq length")
            self.assertLessEqual(len(t["title"]), 60, f"{lang}: SEO title should be <= 60 chars")
            expected_path = "" if lang == "en" else f"{lang}/"
            self.assertEqual(t["path"], expected_path)

    def test_japanese_copy_follows_glossary_and_has_native_text(self) -> None:
        ja = site_build.TEXTS["ja"]
        self.assertEqual(ja["locale"], "ja_JP")
        self.assertEqual(ja["label"], "日本語")
        self.assertEqual(ja["short"], "JA")
        jp_char = re.compile(r"[\u3040-\u30ff\u4e00-\u9fff]")
        for key in ("title", "description", "h1", "lead", "download", "source", "caption", "games", "legal", "footer"):
            self.assertRegex(ja[key], jp_char, f"ja.{key} should contain Japanese characters")
        corpus = "\n".join(
            [
                ja["title"],
                ja["description"],
                ja["h1"],
                ja["lead"],
                ja["games"],
                ja["legal"],
                ja["footer"],
                *[f"{h} {p}" for h, p in ja["features"]],
                *ja["how"],
                *[f"{q} {a}" for q, a in ja["faq"]],
            ]
        )
        for required in ("イナズマイレブン2", "ワイドスクリーン", "クイックセーブ", "コントローラー", "ランチャー", "カートリッジ"):
            self.assertIn(required, corpus)
        for forbidden in ("ワイド画面", "ゲームパッド", "ステートセーブ", "まだ未対応", "オート"):
            self.assertNotIn(forbidden, corpus)

    def test_full_cli_build_outputs_valid_html_sitemap_robots_and_llms(self) -> None:
        base_url = "https://nassct.github.io/ie-recomp/"
        version = "0.1.32"
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "site"
            env = {k: v for k, v in os.environ.items() if k not in ("GOOGLE_SITE_VERIFICATION", "BING_SITE_VERIFICATION", "INDEXNOW_KEY")}
            res = subprocess.run(
                [sys.executable, str(BUILD_PY), "--out", str(out), "--url", base_url, "--version", version],
                capture_output=True,
                text=True,
                env=env,
                check=True,
            )
            self.assertIn("site: 6 pages", res.stdout)

            # All 6 language pages + assets exist and parse cleanly.
            for lang in EXPECTED_LANGS:
                rel = Path("index.html") if lang == "en" else Path(lang) / "index.html"
                html_path = out / rel
                self.assertTrue(html_path.is_file(), f"missing {rel}")
                raw = html_path.read_text(encoding="utf-8")

                # Never link directly to an .exe binary or include forbidden attribution mentions.
                self.assertNotRegex(raw, r'href="[^"]*\.exe"', f"{rel} must not contain direct .exe links")
                self.assertNotRegex(raw, FORBIDDEN_MENTIONS_RE, f"{rel} must not contain forbidden mentions")
                self.assertIn(site_build.DISCORD, raw)

                p = _TagCollector()
                p.feed(raw)
                self.assertEqual(p.unbalanced, [], f"{rel} unbalanced tags: {p.unbalanced}")
                self.assertEqual(p.stack, [], f"{rel} unclosed tags: {p.stack}")
                self.assertEqual(p.html_lang, lang)

                # Canonical + all 6 hreflang alternates + x-default.
                canon = [l["href"] for l in p.links if l.get("rel") == "canonical"]
                expected_canon = base_url + ("" if lang == "en" else f"{lang}/")
                self.assertEqual(canon, [expected_canon])

                alts = {l["hreflang"]: l["href"] for l in p.links if l.get("rel") == "alternate"}
                for other in EXPECTED_LANGS:
                    self.assertEqual(alts.get(other), base_url + ("" if other == "en" else f"{other}/"))
                self.assertEqual(alts.get("x-default"), base_url)

                # OpenGraph locale and alternate locales cover all 6 languages.
                og_locale = [m["content"] for m in p.metas if m.get("property") == "og:locale"]
                self.assertEqual(og_locale, [site_build.TEXTS[lang]["locale"]])
                og_alts = {m["content"] for m in p.metas if m.get("property") == "og:locale:alternate"}
                self.assertEqual(
                    og_alts,
                    {site_build.TEXTS[other]["locale"] for other in EXPECTED_LANGS if other != lang},
                )

                # Header language switcher marks current language and links cleanly to all other 5 languages.
                cur_spans = [s for s in p.spans if s.get("aria-current") == "page"]
                self.assertEqual(len(cur_spans), 1)
                self.assertEqual(cur_spans[0].get("lang"), lang)

                switcher_links = {a["hreflang"]: a["href"] for a in p.anchors if "hreflang" in a}
                self.assertEqual(set(switcher_links.keys()), set(EXPECTED_LANGS) - {lang})
                for other, href in switcher_links.items():
                    if lang == "en":
                        self.assertEqual(href, f"{other}/")
                    elif other == "en":
                        self.assertEqual(href, "../")
                    else:
                        self.assertEqual(href, f"../{other}/")

                # Zero broken internal links, fragment anchors, stylesheets, icons, or images.
                out_resolved = out.resolve()
                for href in [a.get("href", "") for a in p.anchors] + [
                    l.get("href", "") for l in p.links if l.get("rel") in ("stylesheet", "icon")
                ]:
                    if not href or href.startswith(("http://", "https://", "mailto:")):
                        continue
                    if href.startswith("#"):
                        self.assertIn(href[1:], p.ids, f"{rel}: broken anchor {href}")
                        continue
                    target = (html_path.parent / href).resolve()
                    if href.endswith("/"):
                        target = target / "index.html"
                    self.assertTrue(target.is_relative_to(out_resolved), f"{rel}: escaping link {href}")
                    self.assertTrue(target.is_file(), f"{rel}: broken internal link {href} -> {target}")
                for img in p.imgs:
                    src = img.get("src", "")
                    if src and not src.startswith(("http://", "https://")):
                        target = (html_path.parent / src).resolve()
                        self.assertTrue(target.is_relative_to(out_resolved), f"{rel}: escaping img {src}")
                        self.assertTrue(target.is_file(), f"{rel}: broken img {src} -> {target}")

                # Valid JSON-LD structured data with all 6 WebSite languages.
                self.assertEqual(len(p.jsonld), 1)
                ld = json.loads(p.jsonld[0])
                graph = {node["@type"] if isinstance(node["@type"], str) else tuple(node["@type"]): node for node in ld["@graph"]}
                self.assertEqual(graph["WebSite"]["inLanguage"], list(EXPECTED_LANGS))
                self.assertEqual(graph["FAQPage"]["inLanguage"], lang)
                self.assertEqual(len(graph["FAQPage"]["mainEntity"]), 7)

            # 404.html has noindex and absolute links for style, media, and every language directory.
            page_404 = (out / "404.html").read_text(encoding="utf-8")
            self.assertIn('<meta name="robots" content="noindex">', page_404)
            self.assertIn(f'href="{base_url}style.css"', page_404)
            self.assertIn(f'src="{base_url}media/logo.png"', page_404)
            self.assertNotRegex(page_404, r'href="[^"]*\.exe"')
            self.assertNotRegex(page_404, FORBIDDEN_MENTIONS_RE)
            for other in ("fr", "es", "it", "de", "ja"):
                self.assertIn(f'href="{base_url}{other}/"', page_404)

            # sitemap.xml parses as valid XML and cross-links all 6 languages + x-default.
            sm_raw = (out / "sitemap.xml").read_text(encoding="utf-8")
            self.assertNotRegex(sm_raw, FORBIDDEN_MENTIONS_RE)
            sm = ET.fromstring(sm_raw)
            ns = {"s": "http://www.sitemaps.org/schemas/sitemap/0.9", "x": "http://www.w3.org/1999/xhtml"}
            urls = sm.findall("s:url", ns)
            self.assertEqual(len(urls), 6)
            locs = [u.findtext("s:loc", namespaces=ns) for u in urls]
            self.assertEqual(
                locs,
                [base_url, base_url + "fr/", base_url + "es/", base_url + "it/", base_url + "de/", base_url + "ja/"],
            )
            for u in urls:
                xlinks = {el.attrib["hreflang"]: el.attrib["href"] for el in u.findall("x:link", ns)}
                self.assertEqual(set(xlinks.keys()), set(EXPECTED_LANGS) | {"x-default"})
                self.assertEqual(xlinks["x-default"], base_url)
                for code in EXPECTED_LANGS:
                    self.assertEqual(xlinks[code], base_url + ("" if code == "en" else f"{code}/"))

            # robots.txt and llms.txt have no unreplaced placeholders and reference all 6 site URLs.
            robots = (out / "robots.txt").read_text(encoding="utf-8")
            llms = (out / "llms.txt").read_text(encoding="utf-8")
            for content in (robots, llms):
                self.assertNotIn("{{", content)
                self.assertNotRegex(content, r"\.exe\b")
                self.assertNotRegex(content, FORBIDDEN_MENTIONS_RE)
            self.assertIn(f"Sitemap: {base_url}sitemap.xml", robots)
            self.assertIn(f"Current version: {version}.", llms)
            self.assertIn(f"[日本語]({base_url}ja/)", llms)
            for other in ("fr", "es", "it", "de", "ja"):
                self.assertIn(f"{base_url}{other}/", llms)
            self.assertTrue((out / ".nojekyll").is_file())
            self.assertTrue((out / "style.css").is_file())

    def test_site_workflow_indexnow_lists_all_six_languages(self) -> None:
        workflow = SITE_WORKFLOW.read_text(encoding="utf-8")
        for other in ("fr", "es", "it", "de", "ja"):
            self.assertIn(f'u+"{other}/"', workflow)


if __name__ == "__main__":
    unittest.main()
