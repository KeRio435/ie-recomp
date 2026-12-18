"""Unit tests for site/build.py (8-page × 6-language static website generator)."""

import html.parser
import importlib.util
import json
import os
import re
import shutil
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
EXPECTED_SLUGS = ("", "games/", "download/", "guide/", "faq/", "mods/", "discord/", "legal/")
EXPECTED_PAGE_COUNT = len(EXPECTED_LANGS) * len(EXPECTED_SLUGS)


def _forbidden_mentions_pattern() -> re.Pattern[str]:
    terms = [r"co-authored-by", r"generated\s+with"]
    git_dir_res = subprocess.run(
        ["git", "rev-parse", "--git-common-dir"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    hook_candidates = [ROOT / ".git" / "hooks" / "commit-msg"]
    if git_dir_res.returncode == 0 and git_dir_res.stdout.strip():
        hook_candidates.insert(0, (ROOT / git_dir_res.stdout.strip()).resolve() / "hooks" / "commit-msg")
    for hook in hook_candidates:
        if hook.is_file():
            m = re.search(r"grep -qiE '([^']+)'", hook.read_text(encoding="utf-8", errors="ignore"))
            if m:
                for item in m.group(1).split("|"):
                    item = item.strip()
                    if item and item.lower() != "cursor":
                        terms.append(re.escape(item))
            break
    return re.compile("|".join(terms), re.IGNORECASE)


FORBIDDEN_MENTIONS_RE = _forbidden_mentions_pattern()


class _TagCollector(html.parser.HTMLParser):
    """Lightweight HTML5 structural validator and attribute collector."""

    VOID = {
        "meta", "link", "img", "br", "hr", "input", "source", "area",
        "base", "col", "embed", "param", "track", "wbr",
    }
    SVG_SKIP = {"svg"}

    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.stack: list[str] = []
        self.unbalanced: list[str] = []
        self.links: list[dict[str, str]] = []
        self.anchors: list[dict[str, str]] = []
        self.imgs: list[dict[str, str]] = []
        self.scripts: list[dict[str, str]] = []
        self.metas: list[dict[str, str]] = []
        self.spans: list[dict[str, str]] = []
        self.h1_count = 0
        self.ids: set[str] = set()
        self.html_lang: str | None = None
        self.jsonld: list[str] = []
        self._in_jsonld = False
        self._buf: list[str] = []
        self._svg_depth = 0

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        d = {k: (v or "") for k, v in attrs}
        if "id" in d and d["id"]:
            self.ids.add(d["id"])
        if tag == "svg":
            self._svg_depth += 1
            self.stack.append(tag)
            return
        if self._svg_depth > 0:
            self.stack.append(tag)
            return
        if tag == "html":
            self.html_lang = d.get("lang")
        elif tag == "h1":
            self.h1_count += 1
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
        elif tag == "script":
            self.scripts.append(d)
            if d.get("type") == "application/ld+json":
                self._in_jsonld = True
                self._buf = []
        if tag not in self.VOID:
            self.stack.append(tag)

    def handle_startendtag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        d = {k: (v or "") for k, v in attrs}
        if "id" in d and d["id"]:
            self.ids.add(d["id"])
        if self._svg_depth > 0:
            return
        if tag == "link":
            self.links.append(d)
        elif tag == "img":
            self.imgs.append(d)
        elif tag == "meta":
            self.metas.append(d)

    def handle_endtag(self, tag: str) -> None:
        if tag == "script" and self._in_jsonld:
            self.jsonld.append("".join(self._buf))
            self._in_jsonld = False
        if self._svg_depth > 0:
            if self.stack and self.stack[-1] == tag:
                self.stack.pop()
            else:
                self.unbalanced.append(f"unexpected </{tag}> inside svg with stack={self.stack}")
            if tag == "svg":
                self._svg_depth -= 1
            return
        if tag in self.VOID:
            return
        if self.stack and self.stack[-1] == tag:
            self.stack.pop()
        else:
            self.unbalanced.append(f"unexpected </{tag}> with stack={self.stack}")

    def handle_data(self, data: str) -> None:
        if self._in_jsonld:
            self._buf.append(data)


def _flatten_strings(obj: object) -> list[str]:
    out: list[str] = []
    if isinstance(obj, str):
        out.append(obj)
    elif isinstance(obj, dict):
        for v in obj.values():
            out.extend(_flatten_strings(v))
    elif isinstance(obj, (list, tuple)):
        for item in obj:
            out.extend(_flatten_strings(item))
    return out


EXPECTED_CARTRIDGE_CODES = (
    "YEEF", "YEEP", "YEEI", "YEES", "YEEJ",
    "BEEF", "BEBF", "BEEP", "BEBP", "BEEI", "BEBI", "BEES", "BEBS",
    "AXGP", "AXGZ", "AXBP", "AXBZ", "AXSP", "AXSZ",
)
EXPECTED_SCENE_IDS = ("ds-field", "ds-match", "ie3-field")
MAX_SITE_MEDIA_BYTES = 250 * 1024


class SiteBuildTests(unittest.TestCase):
    def test_site_media_assets_exist_under_250kb_and_aligned(self) -> None:
        media_dir = ROOT / "site" / "media"
        self.assertTrue(media_dir.is_dir(), "site/media directory must exist")
        actual = sorted(p.name for p in media_dir.iterdir() if p.is_file())
        self.assertEqual(actual, sorted(site_build.SITE_MEDIA_FILES))
        self.assertEqual(len(actual), 6)
        try:
            from PIL import Image  # type: ignore
        except ImportError:
            Image = None
        for fname in site_build.SITE_MEDIA_FILES:
            path = media_dir / fname
            self.assertTrue(path.is_file(), f"missing site/media/{fname}")
            size = path.stat().st_size
            self.assertGreater(size, 0, f"{fname} must not be empty")
            self.assertLess(size, MAX_SITE_MEDIA_BYTES, f"{fname} ({size} B) exceeds 250 KB limit")
            head = path.read_bytes()[:12]
            self.assertEqual(head[:4], b"RIFF", f"{fname} must be a RIFF WebP file")
            self.assertEqual(head[8:12], b"WEBP", f"{fname} must be a WebP image")
            if Image is not None:
                with Image.open(path) as im:
                    self.assertEqual(im.size, (1280, 720), f"{fname} must be 1280x720 for aligned before/after sliding")

    def test_texts_cover_all_six_languages_and_eight_pages_with_parity(self) -> None:
        self.assertEqual(tuple(site_build.TEXTS.keys()), EXPECTED_LANGS)
        self.assertEqual(tuple(slug for _, slug in site_build.PAGES), EXPECTED_SLUGS)
        en = site_build.TEXTS["en"]
        for lang, t in site_build.TEXTS.items():
            expected_path = "" if lang == "en" else f"{lang}/"
            self.assertEqual(t["path"], expected_path)
            self.assertEqual(set(t["nav"].keys()), set(en["nav"].keys()), f"{lang}: nav keys")
            self.assertEqual(set(t["meta"].keys()), set(en["meta"].keys()), f"{lang}: meta keys")
            self.assertLessEqual(len(t["meta"]["home"]["title"]), 60, f"{lang}: home title <= 60 chars")
            self.assertEqual(len(t["home"]["features"]), len(en["home"]["features"]), f"{lang}: features count")
            self.assertEqual(len(t["home"]["games_preview"]), len(en["home"]["games_preview"]), f"{lang}: preview count")

            # 3-scene real before/after comparison slider parity
            scenes = t["home"]["compare"]["scenes"]
            self.assertEqual(tuple(s["id"] for s in scenes), EXPECTED_SCENE_IDS, f"{lang}: compare scenes")
            for idx, sc in enumerate(scenes):
                en_sc = en["home"]["compare"]["scenes"][idx]
                self.assertEqual(sc["badge_kind"], en_sc["badge_kind"], f"{lang}: scene {idx} badge_kind")
                self.assertEqual(sc["before_img"], en_sc["before_img"], f"{lang}: scene {idx} before_img")
                self.assertEqual(sc["after_img"], en_sc["after_img"], f"{lang}: scene {idx} after_img")
                self.assertIn(sc["before_img"], site_build.SITE_MEDIA_FILES)
                self.assertIn(sc["after_img"], site_build.SITE_MEDIA_FILES)
                for field in ("badge", "tab", "before_alt", "after_alt", "before_label", "after_label", "caption"):
                    self.assertTrue(sc.get(field, "").strip(), f"{lang}: scene {idx} missing {field}")

            # Games cards + exact 19 verified cartridges (5 IE1 + 8 IE2 + 6 IE3 3DS EU Preview)
            self.assertEqual(len(t["games"]["cards"]), len(en["games"]["cards"]), f"{lang}: games cards count")
            seen_codes: list[str] = []
            for idx, card in enumerate(t["games"]["cards"]):
                self.assertEqual(
                    len(card["editions"]),
                    len(en["games"]["cards"][idx]["editions"]),
                    f"{lang}: game {idx} editions count",
                )
                for ed in card["editions"]:
                    seen_codes.append(ed["code"])
                    if ed["code"] == "YEEJ" or card["platform_key"] == "3ds":
                        self.assertEqual(ed["kind"], "dev", f"{lang}: {ed['code']} must remain Preview/dev")
            self.assertEqual(tuple(seen_codes), EXPECTED_CARTRIDGE_CODES, f"{lang}: 19 verified cartridges mismatch")

            # Games real engine capture gallery parity
            gcards = t["games"]["gallery_cards"]
            self.assertEqual(len(gcards), 3, f"{lang}: games gallery cards count")
            for idx, cap in enumerate(gcards):
                self.assertEqual(cap["img"], en["games"]["gallery_cards"][idx]["img"])
                self.assertIn(cap["img"], site_build.SITE_MEDIA_FILES)
                for field in ("alt", "badge", "badge_kind", "title", "caption"):
                    self.assertTrue(cap.get(field, "").strip(), f"{lang}: gallery card {idx} missing {field}")

            self.assertEqual(len(t["download"]["platforms"]), len(en["download"]["platforms"]), f"{lang}: platforms count")
            self.assertEqual(len(t["guide"]["steps"]), len(en["guide"]["steps"]), f"{lang}: guide steps count")
            self.assertEqual(len(t["faq"]["groups"]), len(en["faq"]["groups"]), f"{lang}: faq groups count")
            self.assertEqual(len(site_build.all_faq_pairs(t)), len(site_build.all_faq_pairs(en)), f"{lang}: faq total count")

            # FAQ covers all 19 verified cartridges and the 6-technique save editor
            faq_ids = {item.get("id") for grp in t["faq"]["groups"] for item in grp["items"]}
            self.assertIn("supported-cartridges", faq_ids, f"{lang}: missing supported-cartridges FAQ")
            self.assertIn("save-editor", faq_ids, f"{lang}: missing save-editor FAQ")
            faq_corpus = "\n".join(_flatten_strings(t["faq"]))
            for code in EXPECTED_CARTRIDGE_CODES:
                self.assertIn(code, faq_corpus, f"{lang}: FAQ must mention cartridge {code}")
            self.assertIn("6", faq_corpus, f"{lang}: FAQ must mention 6-technique save editor")

            self.assertEqual(len(t["legal"]["sections"]), len(en["legal"]["sections"]), f"{lang}: legal sections count")

    def test_japanese_copy_follows_glossary_and_has_native_text(self) -> None:
        ja = site_build.TEXTS["ja"]
        self.assertEqual(ja["locale"], "ja_JP")
        self.assertEqual(ja["label"], "日本語")
        self.assertEqual(ja["short"], "JA")
        jp_char = re.compile(r"[\u3040-\u30ff\u4e00-\u9fff]")
        for page_key, meta in ja["meta"].items():
            self.assertRegex(meta["title"], jp_char, f"ja.meta.{page_key}.title should have Japanese chars")
            self.assertRegex(meta["description"], jp_char, f"ja.meta.{page_key}.description should have Japanese chars")
        corpus = "\n".join(_flatten_strings(ja))
        for required in ("イナズマイレブン2", "ワイドスクリーン", "クイックセーブ", "コントローラー", "ランチャー", "カートリッジ", "自動"):
            self.assertIn(required, corpus)
        for forbidden in ("ワイド画面", "ゲームパッド", "ステートセーブ", "まだ未対応", "オート"):
            self.assertNotIn(forbidden, corpus)

    def test_ie3_highlights_mods_and_no_stale_d3d12_across_all_languages(self) -> None:
        stale_d3d12 = re.compile(r"\b(?:d3d12|direct3d\s*12)\b", re.IGNORECASE)
        llms_raw = (ROOT / "site" / "llms.txt").read_text(encoding="utf-8")
        self.assertNotRegex(llms_raw, stale_d3d12, "llms.txt must not mention Direct3D 12 on 3DS")
        for lang, t in site_build.TEXTS.items():
            full_corpus = "\n".join(_flatten_strings(t))
            self.assertNotRegex(full_corpus, stale_d3d12, f"{lang}: must not contain stale D3D12 reference")
            ie3_card = t["games"]["cards"][2]
            self.assertEqual(ie3_card["platform_key"], "3ds")
            self.assertEqual(ie3_card["status_key"], "dev", f"{lang}: IE3 3DS card must stay Preview/dev")
            ie3_text = "\n".join(_flatten_strings(ie3_card))
            for token in ("335", "20", "26", "ina3{O,B,S}_save.dat", "Vulkan", "D3D11", "OpenGL", "Metal", "Discord"):
                self.assertIn(token, ie3_text, f"{lang}: IE3 card missing {token}")
            self.assertRegex(ie3_text, r"67[\s-]ms", f"{lang}: IE3 card missing 67 ms audio highlight")
            mods_text = "\n".join(_flatten_strings(t["mods"]))
            for token in ("hd/textures/", "textures/", ".zip"):
                self.assertIn(token, mods_text, f"{lang}: mods page missing {token}")
            faq_perf = next(
                item["a"]
                for grp in t["faq"]["groups"]
                for item in grp["items"]
                if item.get("id") == "performance"
            )
            for api in ("Vulkan", "Direct3D 11", "OpenGL", "Metal"):
                self.assertIn(api, faq_perf, f"{lang}: FAQ performance answer missing 3DS renderer {api}")

    def test_full_cli_build_outputs_48_valid_pages_seo_sitemap_and_zero_broken_links(self) -> None:
        base_url = "https://ierecomp.com/"
        version = "0.1.32"
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "site"
            env = {
                k: v
                for k, v in os.environ.items()
                if k not in ("GOOGLE_SITE_VERIFICATION", "BING_SITE_VERIFICATION", "INDEXNOW_KEY")
            }
            res = subprocess.run(
                [sys.executable, str(BUILD_PY), "--out", str(out), "--url", base_url, "--version", version],
                capture_output=True,
                text=True,
                env=env,
                check=True,
            )
            self.assertIn(f"site: {EXPECTED_PAGE_COUNT} pages", res.stdout)

            # Verify favicon.svg is valid XML/SVG, all 6 real captures are copied (<250 KB), and zero Level-5 promo assets copied.
            fav_svg = (out / "favicon.svg").read_text(encoding="utf-8")
            self.assertEqual(ET.fromstring(fav_svg).tag, "{http://www.w3.org/2000/svg}svg")
            self.assertFalse((out / "media" / "launcher-home.webp").exists())
            self.assertFalse((out / "media" / "compare-field-ds.png").exists())
            for fname in site_build.SITE_MEDIA_FILES:
                built_media = out / "media" / fname
                self.assertTrue(built_media.is_file(), f"missing built media/{fname}")
                self.assertLess(built_media.stat().st_size, MAX_SITE_MEDIA_BYTES)

            out_resolved = out.resolve()
            built_count = 0

            for lang in EXPECTED_LANGS:
                for page_key, slug in site_build.PAGES:
                    rel_dir = site_build.page_rel_path(lang, slug)
                    html_path = (out / rel_dir / "index.html") if rel_dir else (out / "index.html")
                    rel = html_path.relative_to(out)
                    self.assertTrue(html_path.is_file(), f"missing {rel}")
                    built_count += 1
                    raw = html_path.read_text(encoding="utf-8")

                    # Zero direct .exe links, zero forbidden mentions, zero external CDN dependencies.
                    self.assertNotRegex(raw, r'href="[^"]*\.exe"', f"{rel} must not contain direct .exe links")
                    self.assertNotRegex(raw, FORBIDDEN_MENTIONS_RE, f"{rel} must not contain forbidden mentions")
                    self.assertNotRegex(raw, r"fonts\.googleapis\.com|cdnjs\.cloudflare|unpkg\.com|jsdelivr\.net")
                    self.assertNotIn("launcher-home.webp", raw)

                    p = _TagCollector()
                    p.feed(raw)
                    self.assertEqual(p.unbalanced, [], f"{rel} unbalanced tags: {p.unbalanced}")
                    self.assertEqual(p.stack, [], f"{rel} unclosed tags: {p.stack}")
                    self.assertEqual(p.html_lang, lang)
                    self.assertEqual(p.h1_count, 1, f"{rel}: expected exactly one <h1>")

                    # Canonical + all 6 hreflang alternates + x-default matching the exact route.
                    canon = [l["href"] for l in p.links if l.get("rel") == "canonical"]
                    expected_canon = base_url + rel_dir
                    self.assertEqual(canon, [expected_canon], f"{rel}: canonical mismatch")

                    alts = {l["hreflang"]: l["href"] for l in p.links if l.get("rel") == "alternate"}
                    for other in EXPECTED_LANGS:
                        self.assertEqual(alts.get(other), base_url + site_build.page_rel_path(other, slug))
                    self.assertEqual(alts.get("x-default"), base_url + site_build.page_rel_path("en", slug))

                    # OpenGraph locale + all 5 alternate locales.
                    og_locale = [m["content"] for m in p.metas if m.get("property") == "og:locale"]
                    self.assertEqual(og_locale, [site_build.TEXTS[lang]["locale"]])
                    og_alts = {m["content"] for m in p.metas if m.get("property") == "og:locale:alternate"}
                    self.assertEqual(
                        og_alts,
                        {site_build.TEXTS[other]["locale"] for other in EXPECTED_LANGS if other != lang},
                    )

                    # Language switcher preserves the exact page route across all 5 other languages.
                    switcher_links = {a["hreflang"]: a["href"] for a in p.anchors if "hreflang" in a}
                    self.assertEqual(set(switcher_links.keys()), set(EXPECTED_LANGS) - {lang})
                    for other, href in switcher_links.items():
                        target = (html_path.parent / href).resolve() / "index.html"
                        expected_target = (out / site_build.page_rel_path(other, slug) / "index.html").resolve()
                        self.assertEqual(target, expected_target, f"{rel}: lang switcher {other} -> {href}")

                    # Zero broken internal links, fragment anchors, stylesheets, icons, scripts, or images.
                    link_hrefs = [a.get("href", "") for a in p.anchors] + [
                        l.get("href", "") for l in p.links if l.get("rel") in ("stylesheet", "icon")
                    ] + [s.get("src", "") for s in p.scripts if s.get("src")]
                    for href in link_hrefs:
                        if not href or href.startswith(("http://", "https://", "mailto:")):
                            continue
                        if href.startswith("#"):
                            self.assertIn(href[1:], p.ids, f"{rel}: broken anchor {href}")
                            continue
                        path_part, _, frag = href.partition("#")
                        target = (html_path.parent / path_part).resolve()
                        if path_part.endswith("/"):
                            target = target / "index.html"
                        self.assertTrue(target.is_relative_to(out_resolved), f"{rel}: escaping link {href}")
                        self.assertTrue(target.is_file(), f"{rel}: broken internal link {href} -> {target}")
                        if frag:
                            target_raw = target.read_text(encoding="utf-8")
                            self.assertIn(f'id="{frag}"', target_raw, f"{rel}: broken cross-page anchor {href}")

                    for img in p.imgs:
                        src = img.get("src", "")
                        self.assertIn("alt", img, f"{rel}: img {src} missing alt attribute")
                        if src and not src.endswith("logo.png"):
                            self.assertTrue(img.get("alt", "").strip(), f"{rel}: content img {src} must have non-empty alt text")
                        if src and not src.startswith(("http://", "https://")):
                            target = (html_path.parent / src).resolve()
                            self.assertTrue(target.is_relative_to(out_resolved), f"{rel}: escaping img {src}")
                            self.assertTrue(target.is_file(), f"{rel}: broken img {src} -> {target}")

                    # Valid JSON-LD structured data.
                    self.assertEqual(len(p.jsonld), 1)
                    ld = json.loads(p.jsonld[0])
                    graph = {
                        node["@type"] if isinstance(node["@type"], str) else tuple(node["@type"]): node
                        for node in ld["@graph"]
                    }
                    self.assertEqual(graph["WebSite"]["inLanguage"], list(EXPECTED_LANGS))
                    self.assertEqual(graph["WebPage"]["inLanguage"], lang)
                    if page_key in ("home", "faq"):
                        self.assertEqual(graph["FAQPage"]["inLanguage"], lang)
                        self.assertEqual(len(graph["FAQPage"]["mainEntity"]), 14)
                    if page_key in ("home", "download", "games"):
                        self.assertIn(("SoftwareApplication", "VideoGame"), graph)

            self.assertEqual(built_count, EXPECTED_PAGE_COUNT)

            # 404.html has noindex and absolute links for style, script, favicon, media, and every language.
            page_404 = (out / "404.html").read_text(encoding="utf-8")
            self.assertIn('<meta name="robots" content="noindex">', page_404)
            self.assertIn(f'href="{base_url}style.css"', page_404)
            self.assertIn(f'src="{base_url}site.js"', page_404)
            self.assertIn(f'href="{base_url}favicon.svg"', page_404)
            self.assertIn(f'src="{base_url}media/logo.png"', page_404)
            self.assertNotRegex(page_404, r'href="[^"]*\.exe"')
            self.assertNotRegex(page_404, FORBIDDEN_MENTIONS_RE)
            for other in ("fr", "es", "it", "de", "ja"):
                self.assertIn(f'href="{base_url}{other}/"', page_404)

            # sitemap.xml parses as valid XML and cross-links all 48 URLs across all 6 languages + x-default.
            sm_raw = (out / "sitemap.xml").read_text(encoding="utf-8")
            self.assertNotRegex(sm_raw, FORBIDDEN_MENTIONS_RE)
            sm = ET.fromstring(sm_raw)
            ns = {"s": "http://www.sitemaps.org/schemas/sitemap/0.9", "x": "http://www.w3.org/1999/xhtml"}
            urls = sm.findall("s:url", ns)
            self.assertEqual(len(urls), EXPECTED_PAGE_COUNT)
            locs = {u.findtext("s:loc", namespaces=ns) for u in urls}
            expected_locs = {
                base_url + site_build.page_rel_path(lang, slug)
                for lang in EXPECTED_LANGS
                for _, slug in site_build.PAGES
            }
            self.assertEqual(locs, expected_locs)
            for u in urls:
                xlinks = {el.attrib["hreflang"]: el.attrib["href"] for el in u.findall("x:link", ns)}
                self.assertEqual(set(xlinks.keys()), set(EXPECTED_LANGS) | {"x-default"})

            # robots.txt and llms.txt have no unreplaced placeholders and reference all 6 site URLs.
            robots = (out / "robots.txt").read_text(encoding="utf-8")
            llms = (out / "llms.txt").read_text(encoding="utf-8")
            for content in (robots, llms):
                self.assertNotIn("{{", content)
                self.assertNotRegex(content, r"\.exe\b")
                self.assertNotRegex(content, FORBIDDEN_MENTIONS_RE)
            self.assertIn(f"Sitemap: {base_url}sitemap.xml", robots)
            self.assertIn(f"Current published launcher version: {version}.", llms)
            self.assertIn(f"[日本語]({base_url}ja/)", llms)
            for other in ("fr", "es", "it", "de", "ja"):
                self.assertIn(f"{base_url}{other}/", llms)
            self.assertTrue((out / ".nojekyll").is_file())
            self.assertTrue((out / "style.css").is_file())
            self.assertTrue((out / "site.js").is_file())

    def test_default_cli_invocation_builds_into_site_dist(self) -> None:
        default_out = ROOT / "site" / "dist"
        existed = default_out.exists()
        try:
            res = subprocess.run(
                [sys.executable, str(BUILD_PY)],
                cwd=ROOT,
                capture_output=True,
                text=True,
                check=True,
            )
            self.assertIn(f"site: {EXPECTED_PAGE_COUNT} pages", res.stdout)
            self.assertIn("https://ierecomp.com/", res.stdout)
            self.assertTrue((default_out / "index.html").is_file())
            self.assertTrue((default_out / "fr" / "games" / "index.html").is_file())
            self.assertTrue((default_out / "ja" / "legal" / "index.html").is_file())
            self.assertTrue((default_out / "sitemap.xml").is_file())
            self.assertTrue((default_out / "favicon.svg").is_file())
        finally:
            if not existed and default_out.exists():
                shutil.rmtree(default_out, ignore_errors=True)

    def test_site_workflow_indexnow_lists_all_six_languages(self) -> None:
        workflow = SITE_WORKFLOW.read_text(encoding="utf-8")
        for other in ("fr", "es", "it", "de", "ja"):
            self.assertIn(f'u+"{other}/"', workflow)


if __name__ == "__main__":
    unittest.main()
