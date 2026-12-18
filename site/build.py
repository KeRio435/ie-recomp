#!/usr/bin/env python3
"""Static website generator for IE Recomp (8 dedicated pages × 6 languages = 48 HTML pages).

Usage:
    python3 site/build.py
    python3 site/build.py --out _site --url https://ierecomp.com/ [--version 0.1.32]

Optional environment variables (set as GitHub Actions repository variables):
    GOOGLE_SITE_VERIFICATION  content for <meta name="google-site-verification">
    BING_SITE_VERIFICATION    content for <meta name="msvalidate.01">
    INDEXNOW_KEY              IndexNow verification key (8–128 alphanumeric/hyphen chars)
"""

from __future__ import annotations

import argparse
import datetime
import html
import json
import os
import re
import shutil
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

from i18n import PAGES, TEXTS  # noqa: E402
from svg_art import (  # noqa: E402
    favicon_svg,
    hero_backdrop_svg,
    icon,
    pipeline_diagram_svg,
)

MEDIA = HERE.parent / "docs" / "media"
SITE_MEDIA = HERE / "media"
DEFAULT_OUT = HERE / "dist"
DEFAULT_URL = "https://ierecomp.com/"

REPO = "https://github.com/NassCT/ie-recomp"
DOWNLOAD = REPO + "/releases/latest"
ENGINE = "https://github.com/NassCT/ie-recomp-engine"
ENGINE_3DS = "https://github.com/NassCT/ie-recomp-engine-3ds"
DISCORD = "https://discord.gg/wWQhqh8KJU"
DECOMPBUDDY = "https://decompbuddy.com/games/inazuma-eleven-ie-recomp-nintendo-ds"
RECOMPLAUNCHER = "https://recomplauncher.com/game/ie-recomp"
MODS_GUIDE = ENGINE + "/blob/main/docs/modding/MODS.md#your-first-mod-in-5-minutes"

# Only clean brand logo from docs/media (all before/after gameplay captures live in site/media/).
PICTURES = [
    "logo.png",
]

# Real aligned before/after gameplay captures stored under site/media/ (< 250 KB each).
SITE_MEDIA_FILES = (
    "compare-ds-field-before.webp",
    "compare-ds-field-after.webp",
    "compare-ds-match-before.webp",
    "compare-ds-match-after.webp",
    "compare-ie3-field-before.webp",
    "compare-ie3-field-after.webp",
)

NAV_ORDER = ("games", "download", "guide", "mods", "faq", "discord")


def page_rel_path(lang: str, slug: str) -> str:
    """Return site-root-relative directory path (always empty or ending with '/')."""
    return TEXTS[lang]["path"] + slug


def root_prefix(lang: str, slug: str, *, absolute_root: bool, url: str) -> str:
    """Return relative prefix to reach the site root from (lang, slug), or absolute url on 404."""
    if absolute_root:
        return url
    depth = (0 if lang == "en" else 1) + (1 if slug else 0)
    return "../" * depth


def href_for(
    from_lang: str,
    from_slug: str,
    to_lang: str,
    to_slug: str,
    *,
    absolute_root: bool,
    url: str,
    anchor: str = "",
) -> str:
    """Compute a clean relative (or absolute on 404) href between any two localized pages."""
    root = root_prefix(from_lang, from_slug, absolute_root=absolute_root, url=url)
    target = root + page_rel_path(to_lang, to_slug)
    if not target:
        target = "./"
    return target + (f"#{anchor}" if anchor else "")


def format_version_chip(version: str) -> str:
    """Return a clean version chip when an explicit numeric/tag version is given."""
    v = version.strip()
    if not v or v.lower() == "latest":
        return ""
    label = v if v.startswith("v") else f"v{v}"
    return f' <span class="btn-ver">{html.escape(label)}</span>'


def all_faq_pairs(t: dict) -> list[tuple[str, str]]:
    """Flatten every FAQ question/answer pair for JSON-LD FAQPage output."""
    pairs: list[tuple[str, str]] = []
    for group in t["faq"]["groups"]:
        for item in group["items"]:
            pairs.append((item["q"], item["a"]))
    return pairs


def structured_data(lang: str, page_key: str, slug: str, url: str, version: str) -> str:
    """Generate clean schema.org JSON-LD tailored to the page."""
    t = TEXTS[lang]
    page_url = url + page_rel_path(lang, slug)
    meta = t["meta"][page_key]
    graph: list[dict] = [
        {
            "@type": "WebSite",
            "@id": url + "#website",
            "url": url,
            "name": "IE Recomp",
            "alternateName": ["ie-recomp", "Inazuma Eleven Recomp"],
            "inLanguage": list(TEXTS.keys()),
        },
        {
            "@type": "Organization",
            "@id": url + "#org",
            "name": "IE Recomp",
            "url": url,
            "logo": url + "media/logo.png",
            "sameAs": [REPO, ENGINE, ENGINE_3DS, DISCORD, DECOMPBUDDY, RECOMPLAUNCHER],
        },
        {
            "@type": "WebPage",
            "@id": page_url + "#webpage",
            "url": page_url,
            "name": meta["title"],
            "description": meta["description"],
            "inLanguage": lang,
            "isPartOf": {"@id": url + "#website"},
        },
    ]
    if page_key in ("home", "download", "games"):
        graph.append(
            {
                "@type": ["SoftwareApplication", "VideoGame"],
                "@id": url + "#app",
                "name": "IE Recomp",
                "alternateName": ["ie-recomp", "Inazuma Eleven Recomp"],
                "description": t["meta"]["home"]["description"],
                "url": url + TEXTS[lang]["path"],
                "applicationCategory": "GameApplication",
                "operatingSystem": "Windows 10, Windows 11, Linux, macOS",
                "softwareVersion": version,
                "downloadUrl": DOWNLOAD,
                "codeRepository": REPO,
                "license": "https://opensource.org/licenses/MIT",
                "isAccessibleForFree": True,
                "offers": {"@type": "Offer", "price": "0", "priceCurrency": "EUR"},
                "image": url + "media/compare-ds-field-after.webp",
                "screenshot": [
                    url + "media/compare-ds-field-after.webp",
                    url + "media/compare-ds-match-after.webp",
                    url + "media/compare-ie3-field-after.webp",
                ],
                "inLanguage": list(TEXTS.keys()),
                "gamePlatform": ["PC", "Windows", "Linux", "macOS"],
                "genre": ["Sports", "Role-playing game"],
                "publisher": {"@id": url + "#org"},
                "author": {"@type": "Person", "name": "NassCT", "url": "https://github.com/NassCT"},
            }
        )
    if page_key in ("home", "faq"):
        graph.append(
            {
                "@type": "FAQPage",
                "@id": page_url + "#faq",
                "inLanguage": lang,
                "mainEntity": [
                    {"@type": "Question", "name": q, "acceptedAnswer": {"@type": "Answer", "text": a}}
                    for q, a in all_faq_pairs(t)
                ],
            }
        )
    return json.dumps({"@context": "https://schema.org", "@graph": graph}, ensure_ascii=False, indent=1)


def render_lang_dropdown(lang: str, slug: str, *, absolute_root: bool, url: str) -> str:
    """Render the accessible 6-language switcher dropdown preserving the current page path."""
    e = html.escape
    t = TEXTS[lang]
    items = []
    for code, entry in TEXTS.items():
        if code == lang:
            items.append(
                f'<span class="lang-cur" aria-current="page" lang="{code}">'
                f'<span>{e(entry["label"])}</span><span class="lang-code">{e(entry["short"])}</span></span>'
            )
        else:
            href = href_for(lang, slug, code, slug, absolute_root=absolute_root, url=url)
            items.append(
                f'<a href="{href}" hreflang="{code}" lang="{code}">'
                f'<span>{e(entry["label"])}</span><span class="lang-code">{e(entry["short"])}</span></a>'
            )
    return (
        f'<details class="lang-menu">'
        f'<summary aria-label="{e(t["lang_label"])}: {e(t["label"])}">'
        f'{icon("globe")}<span>{e(t["short"])}</span>{icon("chevron", "ic chev")}'
        f"</summary>"
        f'<div class="lang-popover" role="region" aria-label="{e(t["lang_label"])}">'
        f'{"".join(items)}</div></details>'
    )


def render_mobile_langs(lang: str, slug: str, *, absolute_root: bool, url: str) -> str:
    """Render compact 6-language links inside the mobile drawer and footer."""
    e = html.escape
    out = []
    for code, entry in TEXTS.items():
        if code == lang:
            out.append(f'<span class="lang-cur" lang="{code}">{e(entry["short"])}</span>')
        else:
            href = href_for(lang, slug, code, slug, absolute_root=absolute_root, url=url)
            out.append(f'<a href="{href}" lang="{code}" title="{e(entry["label"])}">{e(entry["short"])}</a>')
    return "".join(out)


def render_header(lang: str, page_key: str, slug: str, *, absolute_root: bool, url: str) -> str:
    e = html.escape
    t = TEXTS[lang]
    root = root_prefix(lang, slug, absolute_root=absolute_root, url=url)
    home_href = href_for(lang, slug, lang, "", absolute_root=absolute_root, url=url)

    nav_links = []
    mobile_links = []
    for key in NAV_ORDER:
        target_slug = dict(PAGES)[key]
        href = href_for(lang, slug, lang, target_slug, absolute_root=absolute_root, url=url)
        cur = ' aria-current="page"' if key == page_key else ""
        nav_links.append(f'<a href="{href}"{cur}>{e(t["nav"][key])}</a>')
        mobile_links.append(f'<a href="{href}"{cur}>{e(t["nav"][key])}</a>')
    # Include Home & Legal in mobile drawer for complete 8-page reachability
    home_cur = ' aria-current="page"' if page_key == "home" else ""
    legal_href = href_for(lang, slug, lang, "legal/", absolute_root=absolute_root, url=url)
    legal_cur = ' aria-current="page"' if page_key == "legal" else ""
    mobile_links.insert(0, f'<a href="{home_href}"{home_cur}>{e(t["nav"]["home"])}</a>')
    mobile_links.append(f'<a href="{legal_href}"{legal_cur}>{e(t["nav"]["legal"])}</a>')

    lang_dropdown = render_lang_dropdown(lang, slug, absolute_root=absolute_root, url=url)
    mobile_langs = render_mobile_langs(lang, slug, absolute_root=absolute_root, url=url)

    return f"""<header class="site-header">
  <div class="container nav-bar">
    <a class="brand-link" href="{home_href}" aria-label="{e(t['home_aria'])}">
      <img src="{root}media/logo.png" width="38" height="38" alt="">
      <span class="brand-wordmark">IE <span>RECOMP</span></span>
    </a>
    <nav class="primary-nav" aria-label="Primary">
      {"".join(nav_links)}
    </nav>
    <div class="header-actions">
      {lang_dropdown}
      <button type="button" id="nav-toggle" class="nav-toggle" aria-expanded="false" aria-controls="mobile-drawer" aria-label="{e(t['menu_open'])}">
        {icon("menu")}
      </button>
    </div>
  </div>
  <div id="mobile-drawer" class="mobile-drawer" hidden>
    <nav class="mobile-nav-list" aria-label="Mobile navigation">
      {"".join(mobile_links)}
    </nav>
    <div class="mobile-langs" aria-label="{e(t['lang_label'])}">
      {mobile_langs}
    </div>
  </div>
</header>"""


def render_footer(lang: str, slug: str, *, absolute_root: bool, url: str) -> str:
    e = html.escape
    t = TEXTS[lang]
    f = t["footer"]
    root = root_prefix(lang, slug, absolute_root=absolute_root, url=url)
    page_link = lambda key: href_for(lang, slug, lang, dict(PAGES)[key], absolute_root=absolute_root, url=url)
    langs_row = render_mobile_langs(lang, slug, absolute_root=absolute_root, url=url)
    return f"""<footer class="site-footer">
  <div class="container">
    <div class="footer-grid">
      <div class="footer-brand">
        <a class="brand-link" href="{page_link('home')}">
          <img src="{root}media/logo.png" width="34" height="34" alt="">
          <span class="brand-wordmark">IE <span>RECOMP</span></span>
        </a>
        <p>{e(f['tagline'])}</p>
        <div class="badges" style="margin-top:14px">
          <span class="badge badge-ds">{icon("shield")} {e(f['mit_badge'])}</span>
        </div>
      </div>
      <div class="footer-col">
        <h3>{e(f['col_project'])}</h3>
        <ul>
          <li><a href="{page_link('home')}">{e(t['nav']['home'])}</a></li>
          <li><a href="{page_link('games')}">{e(t['nav']['games'])}</a></li>
          <li><a href="{page_link('download')}">{e(t['nav']['download'])}</a></li>
          <li><a href="{page_link('legal')}">{e(t['nav']['legal'])}</a></li>
        </ul>
      </div>
      <div class="footer-col">
        <h3>{e(f['col_resources'])}</h3>
        <ul>
          <li><a href="{page_link('guide')}">{e(t['nav']['guide'])}</a></li>
          <li><a href="{page_link('mods')}">{e(t['nav']['mods'])}</a></li>
          <li><a href="{page_link('faq')}">{e(t['nav']['faq'])}</a></li>
          <li><a href="{DECOMPBUDDY}" rel="noopener">Decomp Buddy</a></li>
          <li><a href="{RECOMPLAUNCHER}" rel="noopener">RecompLauncher</a></li>
        </ul>
      </div>
      <div class="footer-col">
        <h3>{e(f['col_community'])}</h3>
        <ul>
          <li><a href="{page_link('discord')}">{e(t['nav']['discord'])}</a></li>
          <li><a href="{REPO}" rel="noopener">{e(f['github_launcher'])}</a></li>
          <li><a href="{ENGINE}" rel="noopener">{e(f['github_engine'])}</a></li>
          <li><a href="{ENGINE_3DS}" rel="noopener">{e(f['github_engine_3ds'])}</a></li>
        </ul>
      </div>
    </div>
    <div class="footer-bottom">
      <span>{e(f['disclaimer'])}</span>
      <div class="footer-langs" aria-label="{e(t['lang_label'])}">{langs_row}</div>
    </div>
  </div>
</footer>"""


# ==================== 8 DEDICATED PAGE RENDERERS ====================


def render_home(lang: str, slug: str, version: str, *, absolute_root: bool, url: str) -> str:
    e = html.escape
    t = TEXTS[lang]
    h = t["home"]
    cmp = h["compare"]
    root = root_prefix(lang, slug, absolute_root=absolute_root, url=url)
    page_link = lambda key: href_for(lang, slug, lang, dict(PAGES)[key], absolute_root=absolute_root, url=url)

    facts_html = "".join(f'<span>{icon(ic)} {e(label)}</span>' for ic, label in h["facts"])
    features_html = "".join(
        f'<article class="glass-card">'
        f'<div class="card-icon {accent}">{icon(ic, "ic ic-lg")}</div>'
        f'<h3>{e(title)}</h3><p>{e(desc)}</p></article>'
        for ic, accent, title, desc in h["features"]
    )
    games_preview_html = "".join(
        f'<article class="glass-panel">'
        f'<div class="badges" style="margin-bottom:12px">'
        f'<span class="badge badge-{g["platform_kind"]}">{e(g["platform"])}</span>'
        f'<span class="badge badge-{g["status_kind"]}">{e(g["status"])}</span>'
        f'</div>'
        f'<h3>{e(g["title"])}</h3>'
        f'<p style="color:var(--cyan);font-size:0.86rem;font-weight:700;margin-bottom:8px">{e(g["regions"])}</p>'
        f'<p>{e(g["desc"])}</p>'
        f"</article>"
        for g in h["games_preview"]
    )
    ver_chip = format_version_chip(version)

    scenes = cmp["scenes"]
    first_scene_id = scenes[0]["id"]
    compare_tabs_html = "".join(
        f'<button type="button" id="compare-tab-{e(sc["id"])}" class="compare-tab" role="tab" '
        f'aria-selected="{"true" if idx == 0 else "false"}" '
        f'tabindex="{"0" if idx == 0 else "-1"}" '
        f'aria-controls="compare-stage" data-compare-tab="{e(sc["id"])}">'
        f'<span class="compare-tab-badge is-{e(sc["badge_kind"])}">{e(sc["badge"])}</span>'
        f'<span>{e(sc["tab"])}</span></button>'
        for idx, sc in enumerate(scenes)
    )
    compare_layers_html = []
    compare_legends_html = []
    compare_captions_html = []
    for idx, sc in enumerate(scenes):
        sid = e(sc["id"])
        hidden_cls = "" if idx == 0 else " is-hidden"
        prio = ' fetchpriority="high"' if idx == 0 else ""
        compare_layers_html.append(
            f'<div class="compare-layer{hidden_cls}" data-compare-mode="{sid}">'
            f'<img src="{root}media/{e(sc["after_img"])}" width="1280" height="720" '
            f'alt="{e(sc["after_alt"])}"{prio}></div>'
            f'<div class="compare-layer compare-before{hidden_cls}" data-compare-mode="{sid}">'
            f'<img src="{root}media/{e(sc["before_img"])}" width="1280" height="720" '
            f'alt="{e(sc["before_alt"])}"{prio}></div>'
        )
        compare_legends_html.append(
            f'<div class="compare-legend{hidden_cls}" data-compare-mode="{sid}">'
            f'<span class="compare-pill compare-pill-before">{e(sc["before_label"])}</span>'
            f'<span class="compare-pill compare-pill-after">{e(sc["after_label"])}</span>'
            f'</div>'
        )
        compare_captions_html.append(
            f'<span data-compare-mode="{sid}"{(" class=\"is-hidden\"" if idx > 0 else "")}>{e(sc["caption"])}</span>'
        )

    return f"""<section class="hero">
  <div class="hero-bg">{hero_backdrop_svg()}</div>
  <div class="container hero-inner">
    <p class="hero-kicker">{icon("bolt")} {e(h['kicker'])}</p>
    <h1>{e(h['h1'])}</h1>
    <p class="hero-lead">{e(h['lead'])}</p>
    <div class="btn-row">
      <a class="btn btn-primary" href="{DOWNLOAD}" rel="noopener">{icon("download")} <span>{e(h['cta_download'])}</span>{ver_chip}</a>
      <a class="btn btn-secondary" href="{page_link('guide')}">{icon("book")} <span>{e(h['cta_guide'])}</span></a>
    </div>
    <p style="margin:14px 0 0;font-size:0.9rem"><a href="{page_link('download')}">{e(h['cta_all_platforms'])} &rarr;</a></p>
    <div class="fact-strip">{facts_html}</div>
  </div>
</section>

<section id="compare" class="section">
  <div class="container">
    <div class="section-head">
      <div>
        <h2>{e(cmp['heading'])}</h2>
        <p>{e(cmp['sub'])}</p>
      </div>
    </div>
    <div class="glass-panel compare-shell">
      <div class="compare-bar">
        <div class="compare-tabs" role="tablist" aria-label="{e(cmp['heading'])}">
          {compare_tabs_html}
        </div>
        <span class="compare-hint">{icon("sliders")} {e(cmp['hint'])}</span>
      </div>
      <div id="compare-stage" class="compare-stage" role="tabpanel" aria-labelledby="compare-tab-{e(first_scene_id)}">
        {"".join(compare_layers_html)}
        <div class="compare-divider" aria-hidden="true"><span class="compare-knob">&harr;</span></div>
        <input id="compare-range" class="compare-range" type="range" min="5" max="95" value="50" aria-label="{e(cmp['range_aria'])}" aria-valuemin="5" aria-valuemax="95" aria-valuenow="50" aria-valuetext="50%">
      </div>
      {"".join(compare_legends_html)}
      <div class="compare-caption">
        {"".join(compare_captions_html)}
        <span>{e(cmp['caption_right'])}</span>
      </div>
    </div>
  </div>
</section>

<section class="section">
  <div class="container">
    <div class="section-head">
      <div>
        <h2>{e(h['features_h'])}</h2>
        <p>{e(h['features_sub'])}</p>
      </div>
    </div>
    <div class="grid-4">{features_html}</div>
  </div>
</section>

<section class="section">
  <div class="container">
    <div class="section-head">
      <div>
        <h2>{e(h['how_h'])}</h2>
        <p>{e(h['how_sub'])}</p>
      </div>
      <a class="btn btn-secondary btn-sm" href="{page_link('guide')}">{e(h['how_cta'])} {icon("arrow-right")}</a>
    </div>
    <div class="glass-panel diagram-wrap">
      <div class="diagram-desktop">{pipeline_diagram_svg(h['pipeline_steps'], h['pipeline_subs'], h['pipeline_aria'])}</div>
      <ol class="diagram-mobile">{"".join(f'<li><span class="step-num">{idx}</span><div><strong>{e(step)}</strong><span>{e(sub)}</span></div></li>' for idx, (step, sub) in enumerate(zip(h['pipeline_steps'], h['pipeline_subs']), 1))}</ol>
    </div>
  </div>
</section>

<section class="section">
  <div class="container">
    <div class="section-head">
      <div>
        <h2>{e(h['games_h'])}</h2>
        <p>{e(h['games_sub'])}</p>
      </div>
      <a class="btn btn-secondary btn-sm" href="{page_link('games')}">{e(h['games_cta'])} {icon("arrow-right")}</a>
    </div>
    <div class="grid-3">{games_preview_html}</div>
  </div>
</section>

<section class="section section-tight">
  <div class="container">
    <div class="glass-panel community-strip">
      <div>
        <h2>{e(h['community_h'])}</h2>
        <p>{e(h['community_p'])}</p>
      </div>
      <div class="btn-row">
        <a class="btn btn-primary" href="{DISCORD}" rel="noopener">{icon("discord")} <span>{e(h['community_discord'])}</span></a>
        <a class="btn btn-secondary" href="{REPO}" rel="noopener">{icon("github")} <span>{e(h['community_github'])}</span></a>
      </div>
    </div>
  </div>
</section>"""


def render_games(lang: str, slug: str, *, absolute_root: bool, url: str) -> str:
    e = html.escape
    g = TEXTS[lang]["games"]
    filters = g["filters"]
    root = root_prefix(lang, slug, absolute_root=absolute_root, url=url)
    compare_href = href_for(lang, slug, lang, "", absolute_root=absolute_root, url=url, anchor="compare")

    filter_btns = [
        ("all", filters["all"], "true"),
        ("ds", filters["ds"], "false"),
        ("3ds", filters["3ds"], "false"),
        ("playable", filters["playable"], "false"),
        ("dev", filters["dev"], "false"),
    ]
    filter_html = "".join(
        f'<button type="button" class="filter-btn" data-game-filter="{k}" aria-pressed="{pressed}">{e(lbl)}</button>'
        for k, lbl, pressed in filter_btns
    )

    cards_html = []
    for card in g["cards"]:
        editions_html = "".join(
            f'<div class="edition-chip">'
            f'<div class="edition-top"><span class="edition-orig">{e(ed["orig"])}</span>'
            f'<span class="badge badge-{ed["kind"]}">{e(ed["status"])}</span></div>'
            f'<span class="edition-local">{e(ed["local"])}</span>'
            f'<div class="edition-meta"><span class="region-tag">{e(ed["region"])}</span>'
            f'<code>{e(ed["code"])}</code></div></div>'
            for ed in card["editions"]
        )
        feats_html = "".join(f'<span class="badge badge-muted">{e(ft)}</span>' for ft in card["features"])
        cards_html.append(
            f'<article class="glass-panel game-card" data-game-card '
            f'data-platform="{card["platform_key"]}" data-status="{card["status_key"]}">'
            f'<div class="game-card-head">'
            f'<div><h2 class="game-card-title">{e(card["title"])}</h2>'
            f'<p class="game-subtitle">{e(card["subtitle"])}</p></div>'
            f'<div class="badges">'
            f'<span class="badge badge-{card["platform_kind"]}">{e(card["platform_label"])}</span>'
            f'<span class="badge badge-{card["status_kind"]}">{e(card["status_label"])}</span>'
            f"</div></div>"
            f'<p>{e(card["summary"])}</p>'
            f'<div class="editions-grid">{editions_html}</div>'
            f'<div class="badges">{feats_html}</div>'
            f"</article>"
        )

    gallery_html = "".join(
        f'<article class="glass-card capture-card">'
        f'<div class="capture-thumb">'
        f'<img src="{root}media/{e(cap["img"])}" width="1280" height="720" alt="{e(cap["alt"])}">'
        f'</div>'
        f'<div class="capture-body">'
        f'<div class="badges"><span class="badge badge-{e(cap["badge_kind"])}">{e(cap["badge"])}</span></div>'
        f'<h3>{e(cap["title"])}</h3>'
        f'<p>{e(cap["caption"])}</p>'
        f'</div></article>'
        for cap in g["gallery_cards"]
    )

    th_html = "".join(f"<th>{e(col)}</th>" for col in g["matrix_cols"])
    rows_html = "".join(
        "<tr>" + "".join(f"<td>{e(cell)}</td>" for cell in row) + "</tr>"
        for row in g["matrix_rows"]
    )

    return f"""<section class="page-head">
  <div class="container">
    <h1>{e(g['h1'])}</h1>
    <p>{e(g['lead'])}</p>
  </div>
</section>

<section class="section">
  <div class="container">
    <div class="filter-bar" role="group" aria-label="{e(g['h1'])}">
      {filter_html}
    </div>
    <div style="display:flex;flex-direction:column;gap:22px">
      {"".join(cards_html)}
    </div>
  </div>
</section>

<section class="section section-tight">
  <div class="container">
    <div class="section-head">
      <div>
        <h2>{e(g['gallery_h'])}</h2>
        <p>{e(g['gallery_sub'])}</p>
      </div>
      <a class="btn btn-secondary btn-sm" href="{compare_href}">{e(g['gallery_cta'])} {icon("arrow-right")}</a>
    </div>
    <div class="grid-3">{gallery_html}</div>
  </div>
</section>

<section class="section section-tight">
  <div class="container">
    <div class="section-head">
      <div>
        <h2>{e(g['matrix_h'])}</h2>
        <p>{e(g['matrix_sub'])}</p>
      </div>
    </div>
    <div class="table-wrap">
      <table class="data-table">
        <thead><tr>{th_html}</tr></thead>
        <tbody>{rows_html}</tbody>
      </table>
    </div>
  </div>
</section>

<section class="section section-tight">
  <div class="container">
    <div class="callout amber">
      {icon("clock", "ic ic-lg")}
      <div>
        <strong>{e(g['roadmap_h'])}</strong>
        <p style="margin:6px 0 0">{e(g['roadmap_p'])}</p>
      </div>
    </div>
  </div>
</section>"""


def render_download(lang: str, slug: str, version: str, *, absolute_root: bool, url: str) -> str:
    e = html.escape
    d = TEXTS[lang]["download"]
    faq_ios_href = href_for(lang, slug, lang, "faq/", absolute_root=absolute_root, url=url, anchor="ios")
    display_ver = version if version and version != "latest" else "0.1.32"
    ver_note = d["current_note"].format(version=display_ver)

    href_map = {
        "releases": (DOWNLOAD, True),
        "repo": (REPO, True),
        "faq_ios": (faq_ios_href, False),
        "decompbuddy": (DECOMPBUDDY, True),
        "recomplauncher": (RECOMPLAUNCHER, True),
        "engine": (ENGINE, True),
    }

    plat_cards = []
    for p in d["platforms"]:
        href, is_ext = href_map[p["href_type"]]
        rel = ' rel="noopener"' if is_ext else ""
        btn_cls = "btn-primary" if p["status_kind"] == "ok" else "btn-secondary"
        plat_cards.append(
            f'<article class="glass-panel" style="display:flex;flex-direction:column;gap:12px">'
            f'<div style="display:flex;align-items:center;justify-content:space-between;gap:12px">'
            f'<div class="card-icon {"cyan" if p["status_kind"] == "ok" else "amber"}" style="margin:0">{icon(p["icon"], "ic ic-lg")}</div>'
            f'<span class="badge badge-{p["status_kind"]}">{e(p["status"])}</span></div>'
            f'<h3>{e(p["name"])}</h3>'
            f'<p>{e(p["desc"])}</p>'
            f'<p style="font-size:0.86rem;color:var(--mute)">{e(p["note"])}</p>'
            f'<div style="margin-top:auto;padding-top:8px">'
            f'<a class="btn {btn_cls} btn-sm" href="{href}"{rel}>{e(p["cta"])} {icon("arrow-right")}</a></div>'
            f"</article>"
        )

    catalog_cards = []
    for ic, title, desc, target in d["catalogs"]:
        href, _ = href_map[target]
        catalog_cards.append(
            f'<article class="glass-card" style="display:flex;flex-direction:column;gap:10px">'
            f'<div class="card-icon" style="margin:0">{icon(ic)}</div>'
            f'<h3>{e(title)}</h3><p>{e(desc)}</p>'
            f'<p style="margin-top:auto;padding-top:6px"><a href="{href}" rel="noopener">{e(title)} &rarr;</a></p>'
            f"</article>"
        )

    trust_cards = "".join(
        f'<article class="glass-card">'
        f'<div class="card-icon green">{icon(ic)}</div>'
        f'<h3>{e(title)}</h3><p>{e(desc)}</p></article>'
        for ic, title, desc in d["trust"]
    )

    return f"""<section class="page-head">
  <div class="container">
    <h1>{e(d['h1'])}</h1>
    <p>{e(d['lead'])}</p>
    <p style="margin-top:14px;color:var(--cyan);font-size:0.94rem;font-weight:700">{e(ver_note)}</p>
  </div>
</section>

<section class="section">
  <div class="container">
    <div class="callout amber" style="margin-bottom:28px">
      {icon("cartridge", "ic ic-lg")}
      <div>
        <strong>{e(d['cartridge_title'])}</strong>
        <p style="margin:5px 0 0">{e(d['cartridge_text'])}</p>
      </div>
    </div>
    <div class="grid-5-balanced">{"".join(plat_cards)}</div>
  </div>
</section>

<section class="section section-tight">
  <div class="container">
    <div class="section-head">
      <div>
        <h2>{e(d['catalogs_h'])}</h2>
        <p>{e(d['catalogs_sub'])}</p>
      </div>
    </div>
    <div class="grid-4">{"".join(catalog_cards)}</div>
  </div>
</section>

<section class="section section-tight">
  <div class="container">
    <div class="section-head">
      <div><h2>{e(d['trust_h'])}</h2></div>
    </div>
    <div class="grid-4">{trust_cards}</div>
  </div>
</section>"""


def render_guide(lang: str, slug: str, *, absolute_root: bool, url: str) -> str:
    e = html.escape
    t = TEXTS[lang]
    g = t["guide"]
    h = t["home"]

    steps_html = []
    for st in g["steps"]:
        bullets = "".join(f"<li>{e(b)}</li>" for b in st["bullets"])
        cmds = "".join(
            f'<div class="cmd-box"><div><span style="color:var(--mute);font-size:0.8rem;display:block">{e(os_lbl)}</span>'
            f'<code>{e(cmd)}</code></div>'
            f'<button type="button" class="copy-btn" data-copy="{e(cmd)}" data-label="{e(t["copy"])}" data-copied="{e(t["copied"])}">'
            f'{e(t["copy"])}</button></div>'
            for os_lbl, cmd in st["commands"]
        )
        steps_html.append(
            f'<article class="glass-panel">'
            f'<span class="step-num">{e(st["num"])}</span>'
            f'<h3>{e(st["title"])}</h3>'
            f'<p>{e(st["summary"])}</p>'
            f'<ul class="clean-list">{bullets}</ul>'
            f"{cmds}</article>"
        )

    th = "".join(f"<th>{e(c)}</th>" for c in g["controls_cols"])
    rows = "".join(
        "<tr>" + "".join(f"<td>{e(cell)}</td>" for cell in row) + "</tr>"
        for row in g["controls_rows"]
    )
    trouble_html = "".join(
        f'<details class="acc-item"><summary><span>{e(q)}</span>{icon("chevron", "ic chev")}</summary>'
        f'<div class="acc-body"><p>{e(a)}</p></div></details>'
        for q, a in g["trouble"]
    )

    return f"""<section class="page-head">
  <div class="container">
    <h1>{e(g['h1'])}</h1>
    <p>{e(g['lead'])}</p>
  </div>
</section>

<section class="section">
  <div class="container">
    <div class="glass-panel diagram-wrap">
      <div class="diagram-desktop">{pipeline_diagram_svg(h['pipeline_steps'], h['pipeline_subs'], g['pipeline_aria'])}</div>
      <ol class="diagram-mobile">{"".join(f'<li><span class="step-num">{idx}</span><div><strong>{e(step)}</strong><span>{e(sub)}</span></div></li>' for idx, (step, sub) in enumerate(zip(h['pipeline_steps'], h['pipeline_subs']), 1))}</ol>
    </div>
    <div class="grid-2">{"".join(steps_html)}</div>
  </div>
</section>

<section class="section section-tight">
  <div class="container">
    <div class="section-head">
      <div>
        <h2>{e(g['controls_h'])}</h2>
        <p>{e(g['controls_sub'])}</p>
      </div>
      <a class="btn btn-secondary btn-sm" href="{g['full_guide_url']}" rel="noopener">{e(g['full_guide_cta'])} {icon("external")}</a>
    </div>
    <div class="table-wrap" style="margin-bottom:20px">
      <table class="data-table">
        <thead><tr>{th}</tr></thead>
        <tbody>{rows}</tbody>
      </table>
    </div>
    <div class="callout amber">
      {icon("widescreen", "ic ic-lg")}
      <div>
        <strong>{e(g['pip_tip_title'])}</strong>
        <p style="margin:6px 0 0">{e(g['pip_tip_body'])}</p>
      </div>
    </div>
  </div>
</section>

<section class="section section-tight">
  <div class="container">
    <div class="section-head">
      <div>
        <h2>{e(g['trouble_h'])}</h2>
        <p>{e(g['trouble_sub'])}</p>
      </div>
    </div>
    <div class="accordion">{trouble_html}</div>
  </div>
</section>"""


def render_faq(lang: str, slug: str, *, absolute_root: bool, url: str) -> str:
    e = html.escape
    f = TEXTS[lang]["faq"]
    groups_html = []
    for grp in f["groups"]:
        items_html = []
        for idx, item in enumerate(grp["items"]):
            open_attr = " open" if (grp is f["groups"][0] and idx == 0) or item.get("id") == "ios" else ""
            id_attr = f' id="{e(item["id"])}"' if item.get("id") else ""
            items_html.append(
                f'<details class="acc-item" data-faq-item{id_attr}{open_attr}>'
                f'<summary><span>{e(item["q"])}</span>{icon("chevron", "ic chev")}</summary>'
                f'<div class="acc-body"><p>{e(item["a"])}</p></div></details>'
            )
        groups_html.append(
            f'<div class="faq-group">'
            f'<h2 class="faq-group-title">{icon(grp["icon"])} {e(grp["title"])}</h2>'
            f'<div class="accordion">{"".join(items_html)}</div></div>'
        )
    return f"""<section class="page-head">
  <div class="container">
    <h1>{e(f['h1'])}</h1>
    <p>{e(f['lead'])}</p>
  </div>
</section>

<section class="section">
  <div class="container">
    <div class="faq-search-row">
      <input id="faq-filter" class="faq-input" type="search" placeholder="{e(f['search_placeholder'])}" aria-label="{e(f['search_aria'])}">
    </div>
    {"".join(groups_html)}
  </div>
</section>"""


def render_mods(lang: str, slug: str, *, absolute_root: bool, url: str) -> str:
    e = html.escape
    m = TEXTS[lang]["mods"]

    layers_html = "".join(
        f'<div class="stack-layer{" priority" if prio else ""}">'
        f'<div><strong style="color:var(--ink)">{e(name)}</strong>'
        f'<div style="font-size:0.86rem;color:var(--mute)">{e(desc)}</div></div>'
        f'<span class="badge {"badge-3ds" if prio else "badge-ds"}">#{e(num)}</span></div>'
        for num, name, desc, prio in m["stack_layers"]
    )
    editors_html = "".join(
        f'<article class="glass-panel">'
        f'<div class="card-icon {ed["accent"]}">{icon(ed["icon"], "ic ic-lg")}</div>'
        f'<h3>{e(ed["title"])}</h3><p>{e(ed["desc"])}</p>'
        f'<ul class="clean-list">{"".join(f"<li>{e(b)}</li>" for b in ed["bullets"])}</ul>'
        f"</article>"
        for ed in m["editors"]
    )
    packs_html = "".join(
        f'<article class="glass-card"><div class="card-icon">{icon(ic, "ic ic-lg")}</div>'
        f'<h3>{e(title)}</h3><p>{e(desc)}</p></article>'
        for ic, title, desc in m["packs"]
    )
    do_li = "".join(f'<li>{icon("check")}<span>{e(x)}</span></li>' for x in m["do_items"])
    dont_li = "".join(f'<li>{icon("close")}<span>{e(x)}</span></li>' for x in m["dont_items"])

    return f"""<section class="page-head">
  <div class="container">
    <h1>{e(m['h1'])}</h1>
    <p>{e(m['lead'])}</p>
  </div>
</section>

<section class="section">
  <div class="container">
    <div class="grid-2" style="align-items:start">
      <div class="glass-panel">
        <h2>{e(m['how_h'])}</h2>
        <p style="margin-bottom:20px">{e(m['how_p'])}</p>
        <a class="btn btn-secondary btn-sm" href="{MODS_GUIDE}" rel="noopener">{icon("book")} {e(m['mod_guide_cta'])}</a>
      </div>
      <div class="glass-card">
        <h3 style="margin-bottom:14px;color:var(--gold)">{e(m['stack_title'])}</h3>
        {layers_html}
      </div>
    </div>
  </div>
</section>

<section class="section section-tight">
  <div class="container">
    <div class="section-head"><div><h2>{e(m['editors_h'])}</h2></div></div>
    <div class="grid-2">{editors_html}</div>
  </div>
</section>

<section class="section section-tight">
  <div class="container">
    <div class="section-head"><div><h2>{e(m['packs_h'])}</h2></div></div>
    <div class="grid-3">{packs_html}</div>
  </div>
</section>

<section class="section section-tight">
  <div class="container">
    <div class="section-head"><div><h2>{e(m['rules_h'])}</h2></div></div>
    <div class="grid-2">
      <article class="glass-card">
        <h3 style="color:var(--green)">{e(m['do_title'])}</h3>
        <ul class="check-list ok">{do_li}</ul>
      </article>
      <article class="glass-card">
        <h3 style="color:var(--red)">{e(m['dont_title'])}</h3>
        <ul class="check-list no">{dont_li}</ul>
      </article>
    </div>
  </div>
</section>"""


def render_discord(lang: str, slug: str, *, absolute_root: bool, url: str) -> str:
    e = html.escape
    d = TEXTS[lang]["discord"]
    channels_html = "".join(
        f'<article class="glass-card"><div class="card-icon">{icon(ic, "ic ic-lg")}</div>'
        f'<h3>{e(title)}</h3><p>{e(desc)}</p></article>'
        for ic, title, desc in d["channels"]
    )
    bug_items = "".join(f'<li>{icon("shield")}<span>{e(s)}</span></li>' for s in d["bugs_steps"])
    rule_items = "".join(f'<li>{icon("check")}<span>{e(r)}</span></li>' for r in d["rules"])

    return f"""<section class="page-head">
  <div class="container">
    <h1>{e(d['h1'])}</h1>
    <p>{e(d['lead'])}</p>
  </div>
</section>

<section class="section">
  <div class="container">
    <div class="glass-panel community-strip" style="margin-bottom:32px">
      <div>
        <h2>IE Recomp · Discord</h2>
        <p>{e(d['translate_note'])}</p>
        <p style="margin-top:8px;font-size:0.88rem;color:var(--mute)">{e(d['invite_note'])}</p>
      </div>
      <div class="btn-row">
        <a class="btn btn-primary" href="{DISCORD}" rel="noopener">{icon("discord")} <span>{e(d['join_cta'])}</span></a>
      </div>
    </div>

    <div class="section-head"><div><h2>{e(d['channels_h'])}</h2></div></div>
    <div class="grid-5-balanced">{channels_html}</div>
  </div>
</section>

<section class="section section-tight">
  <div class="container">
    <div class="grid-2">
      <article class="glass-panel">
        <div class="card-icon amber">{icon("alert", "ic ic-lg")}</div>
        <h2>{e(d['bugs_h'])}</h2>
        <p>{e(d['bugs_p'])}</p>
        <ul class="check-list ok">{bug_items}</ul>
      </article>
      <article class="glass-panel">
        <div class="card-icon green">{icon("shield", "ic ic-lg")}</div>
        <h2>{e(d['rules_h'])}</h2>
        <ul class="check-list ok">{rule_items}</ul>
      </article>
    </div>
  </div>
</section>

<section class="section section-tight">
  <div class="container">
    <div class="glass-panel community-strip">
      <div>
        <h2>{e(d['contrib_h'])}</h2>
        <p>{e(d['contrib_p'])}</p>
      </div>
      <div class="btn-row">
        <a class="btn btn-secondary" href="{REPO}" rel="noopener">{icon("github")} <span>{e(d['contrib_cta'])}</span></a>
      </div>
    </div>
  </div>
</section>"""


def render_legal(lang: str, slug: str, *, absolute_root: bool, url: str) -> str:
    e = html.escape
    lg = TEXTS[lang]["legal"]
    toc = "".join(f'<a href="#{e(sec["id"])}">{e(sec["title"])}</a>' for sec in lg["sections"])
    cards = "".join(
        f'<article id="{e(sec["id"])}" class="glass-panel legal-card">'
        f'<h2>{icon(sec["icon"])} {e(sec["title"])}</h2>'
        + "".join(f"<p>{e(p)}</p>" for p in sec["paragraphs"])
        + "</article>"
        for sec in lg["sections"]
    )
    return f"""<section class="page-head">
  <div class="container">
    <h1>{e(lg['h1'])}</h1>
    <p>{e(lg['lead'])}</p>
  </div>
</section>

<section class="section">
  <div class="container">
    <nav class="legal-toc" aria-label="{e(lg['h1'])}">{toc}</nav>
    <div class="legal-stack">{cards}</div>
  </div>
</section>"""


def render_page(
    lang: str,
    page_key: str,
    slug: str,
    url: str,
    version: str,
    google: str,
    bing: str,
    *,
    absolute_root: bool = False,
    noindex: bool = False,
) -> str:
    """Assemble a complete semantic HTML5 document for (lang, page_key)."""
    e = html.escape
    t = TEXTS[lang]
    meta = t["meta"][page_key]
    canonical = url + page_rel_path(lang, slug)
    root = root_prefix(lang, slug, absolute_root=absolute_root, url=url)

    verify = ""
    if google:
        verify += f'<meta name="google-site-verification" content="{e(google)}">\n'
    if bing:
        verify += f'<meta name="msvalidate.01" content="{e(bing)}">\n'

    alternates = "".join(
        f'<link rel="alternate" hreflang="{code}" href="{url + page_rel_path(code, slug)}">\n'
        for code in TEXTS
    ) + f'<link rel="alternate" hreflang="x-default" href="{url + page_rel_path("en", slug)}">\n'

    og_alts = "".join(
        f'<meta property="og:locale:alternate" content="{TEXTS[code]["locale"]}">\n'
        for code in TEXTS
        if code != lang
    )

    robots = "noindex" if noindex else "index,follow,max-image-preview:large"

    if page_key == "home":
        body = render_home(lang, slug, version, absolute_root=absolute_root, url=url)
    elif page_key == "games":
        body = render_games(lang, slug, absolute_root=absolute_root, url=url)
    elif page_key == "download":
        body = render_download(lang, slug, version, absolute_root=absolute_root, url=url)
    elif page_key == "guide":
        body = render_guide(lang, slug, absolute_root=absolute_root, url=url)
    elif page_key == "faq":
        body = render_faq(lang, slug, absolute_root=absolute_root, url=url)
    elif page_key == "mods":
        body = render_mods(lang, slug, absolute_root=absolute_root, url=url)
    elif page_key == "discord":
        body = render_discord(lang, slug, absolute_root=absolute_root, url=url)
    elif page_key == "legal":
        body = render_legal(lang, slug, absolute_root=absolute_root, url=url)
    else:
        raise ValueError(f"Unknown page key: {page_key}")

    header = render_header(lang, page_key, slug, absolute_root=absolute_root, url=url)
    footer = render_footer(lang, slug, absolute_root=absolute_root, url=url)

    return f"""<!doctype html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{e(meta['title'])}</title>
<meta name="description" content="{e(meta['description'])}">
<meta name="robots" content="{robots}">
<link rel="canonical" href="{canonical}">
{alternates}{verify}<meta property="og:type" content="website">
<meta property="og:site_name" content="IE Recomp">
<meta property="og:title" content="{e(meta['title'])}">
<meta property="og:description" content="{e(meta['description'])}">
<meta property="og:url" content="{canonical}">
<meta property="og:locale" content="{t['locale']}">
{og_alts}<meta property="og:image" content="{url}media/og.png">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta name="twitter:card" content="summary_large_image">
<meta name="twitter:title" content="{e(meta['title'])}">
<meta name="twitter:description" content="{e(meta['description'])}">
<meta name="twitter:image" content="{url}media/og.png">
<meta name="theme-color" content="#050b1e">
<link rel="icon" type="image/svg+xml" href="{root}favicon.svg">
<link rel="icon" type="image/png" href="{root}media/logo.png">
<link rel="stylesheet" href="{root}style.css">
<script type="application/ld+json">
{structured_data(lang, page_key, slug, url, version)}
</script>
</head>
<body>
<a class="skip-link" href="#main-content">{e(t['skip_to_content'])}</a>
{header}
<main id="main-content">
{body}
</main>
{footer}
<script src="{root}site.js" defer></script>
</body>
</html>
"""


def sitemap(url: str, today: str) -> str:
    """Build sitemap.xml covering all 8 pages × 6 languages (48 URLs) with hreflang cross-links."""
    entries = []
    for _page_key, slug in PAGES:
        for lang in TEXTS:
            loc = url + page_rel_path(lang, slug)
            links = "".join(
                f'\n    <xhtml:link rel="alternate" hreflang="{other}" href="{url + page_rel_path(other, slug)}"/>'
                for other in TEXTS
            ) + f'\n    <xhtml:link rel="alternate" hreflang="x-default" href="{url + page_rel_path("en", slug)}"/>'
            entries.append(
                f"  <url>\n    <loc>{loc}</loc>\n    <lastmod>{today}</lastmod>{links}\n  </url>"
            )
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" '
        'xmlns:xhtml="http://www.w3.org/1999/xhtml">\n'
        + "\n".join(entries)
        + "\n</urlset>\n"
    )


def build_site(out: Path, url: str, version: str = "") -> int:
    """Generate the complete static site into `out` and return the count of localized pages."""
    norm_url = url if url.endswith("/") else url + "/"
    norm_version = version.strip() or "latest"

    shutil.rmtree(out, ignore_errors=True)
    (out / "media").mkdir(parents=True)

    for p in PICTURES:
        shutil.copy2(MEDIA / p, out / "media" / p)
    for p in SITE_MEDIA_FILES:
        shutil.copy2(SITE_MEDIA / p, out / "media" / p)
    og = HERE / "og.png"
    if og.exists():
        shutil.copy2(og, out / "media" / "og.png")

    shutil.copy2(HERE / "style.css", out / "style.css")
    shutil.copy2(HERE / "site.js", out / "site.js")

    fav = favicon_svg()
    (out / "favicon.svg").write_text(fav, encoding="utf-8")
    (out / "media" / "favicon.svg").write_text(fav, encoding="utf-8")

    google = os.environ.get("GOOGLE_SITE_VERIFICATION", "").strip()
    bing = os.environ.get("BING_SITE_VERIFICATION", "").strip()

    count = 0
    for lang in TEXTS:
        for page_key, slug in PAGES:
            rel_dir = page_rel_path(lang, slug)
            target_dir = out / rel_dir if rel_dir else out
            target_dir.mkdir(parents=True, exist_ok=True)
            doc = render_page(lang, page_key, slug, norm_url, norm_version, google, bing)
            (target_dir / "index.html").write_text(doc, encoding="utf-8")
            count += 1

    # 404.html can be served at any depth: absolute links + noindex.
    (out / "404.html").write_text(
        render_page("en", "home", "", norm_url, norm_version, google, bing, absolute_root=True, noindex=True),
        encoding="utf-8",
    )

    for name in ("robots.txt", "llms.txt"):
        text = (HERE / name).read_text(encoding="utf-8")
        rendered = text.replace("{{SITE_URL}}", norm_url).replace("{{VERSION}}", norm_version)
        (out / name).write_text(rendered, encoding="utf-8")

    today = datetime.date.today().isoformat()
    (out / "sitemap.xml").write_text(sitemap(norm_url, today), encoding="utf-8")

    key = os.environ.get("INDEXNOW_KEY", "").strip()
    if key:
        if not re.fullmatch(r"[A-Za-z0-9-]{8,128}", key):
            raise SystemExit("INDEXNOW_KEY: 8 to 128 letters, digits or dashes")
        (out / f"{key}.txt").write_text(key, encoding="utf-8")

    (out / ".nojekyll").write_text("", encoding="utf-8")
    return count


def main() -> None:
    ap = argparse.ArgumentParser(description="Build the 6-language static website for IE Recomp.")
    ap.add_argument("--out", default=str(DEFAULT_OUT), help="output directory (default: site/dist)")
    ap.add_argument("--url", default=DEFAULT_URL, help="site base URL ending with / (default: https://ierecomp.com/)")
    ap.add_argument("--version", default="", help="latest published launcher version (e.g. 0.1.32)")
    args = ap.parse_args()
    out = Path(args.out)
    url = args.url if args.url.endswith("/") else args.url + "/"
    version = args.version.strip() or "latest"
    count = build_site(out, url, version)
    print(f"site: {count} pages ({len(PAGES)} routes × {len(TEXTS)} languages) for {url} (version {version})")


if __name__ == "__main__":
    main()
