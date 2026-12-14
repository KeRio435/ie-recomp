#!/usr/bin/env python3
"""Builds the IE Recomp website (a few static pages for search engines and new players).

    python3 site/build.py --out _site --url https://example.org/ [--version 0.1.31]

Environment (all optional, set as repository variables in the Pages workflow):
  GOOGLE_SITE_VERIFICATION  content of Google Search Console's <meta name="google-site-verification">
  BING_SITE_VERIFICATION    content of Bing Webmaster Tools' <meta name="msvalidate.01">
  INDEXNOW_KEY              IndexNow key (8 to 128 letters, digits or dashes): written as <key>.txt

The pages are written from one table of texts per language (TEXTS), so English and French stay
the same page; robots.txt and llms.txt get the site address and the version; sitemap.xml lists
every page with its other-language twin (hreflang) and today's date.
"""

import argparse
import datetime
import html
import json
import os
import re
import shutil
from pathlib import Path

HERE = Path(__file__).resolve().parent
MEDIA = HERE.parent / "docs" / "media"
REPO = "https://github.com/NassCT/ie-recomp"
DOWNLOAD = REPO + "/releases/latest"
ENGINE = "https://github.com/NassCT/ie-recomp-engine"
DISCORD = "https://discord.gg/wWQhqh8KJU"
DECOMPBUDDY = "https://decompbuddy.com/games/inazuma-eleven-ie-recomp-nintendo-ds"
RECOMPLAUNCHER = "https://recomplauncher.com/game/ie-recomp"
LISTINGS = [
    ("RecompLauncher", RECOMPLAUNCHER),
    ("Inazuma Eleven France", "https://inazuma-eleven.fr/mods/mod.html?slug=ie-recomp-inazuma-eleven-native-on-pc"),
    ("Quiver Launcher", "https://quiverlauncher.com/apps/inazuma-eleven-2-firestorm-blizzard-inazuma-eleven-recomp"),
    ("PlayPorted", "https://playported.com/ports/3552-inazuma-eleven/"),
    ("Decomp Buddy", DECOMPBUDDY),
]
# Pictures already shown in the README (before/after comparisons and the launcher).
PICTURES = ["logo.png", "compare-field-recomp.webp", "compare-match-recomp.webp", "launcher-home.webp"]

TEXTS = {
    "en": {
        "path": "",
        "locale": "en_US",
        "title": "Inazuma Eleven Recomp: Inazuma Eleven 2 on PC (IE Recomp)",
        "description": "Play Inazuma Eleven 2 Firestorm and Blizzard natively on PC (Windows, Linux, macOS): HD 3D, widescreen, 60 fps, mods. Free and open source, from your own DS cartridge.",
        "nav": ["Download", "How it works", "FAQ", "Discord"],
        "h1": "Inazuma Eleven 2 and Inazuma Eleven, native on PC",
        "lead": "IE Recomp rebuilds the Nintendo DS games for Windows, Linux and macOS from your own cartridge: sharper 3D up to 4K, widescreen, 60 fps, a controller, mods and savestates. Free, open source and unofficial.",
        "download": "Download the launcher",
        "downloads_h": "Downloads",
        "release_label": "Release Github",
        "source": "Source code on GitHub",
        "caption": "Inazuma Eleven 2 in IE Recomp: 3D ×4, widescreen 16:9, HD text.",
        "features_h": "What you get",
        "features": [
            ("HD and widescreen", "3D drawn up to ×10 (near 4K), 16:9 and 21:9 widescreen, smoothing (SMAA, FXAA, FSR 1), sharp HD text."),
            ("Smooth play", "60 fps 3D, fast-forward, rewind, savestates, keyboard and controller with rumble."),
            ("Mods and editor", "HD texture packs, translations, and an editor for players, special moves, shops and matches."),
            ("A real launcher", "Saves with automatic backups, achievements, gallery, music player, updates, Discord Rich Presence."),
        ],
        "games_h": "Supported games",
        "games": "<b>Inazuma Eleven 2: Firestorm and Blizzard</b> (French « Tempête de Feu / Tempête de Glace » and European English cartridges) and <b>Inazuma Eleven</b> (French, English and Italian cartridges): the French versions are played to the end credits, then the post-game; the European and Italian ones run the same program and are tested. Interface in English, French, Italian and Japanese.",
        "how_h": "How it works",
        "how": [
            "Download the launcher for Windows 10/11, Linux or macOS.",
            "Give it the .nds file dumped from your own Inazuma Eleven cartridge.",
            "The launcher builds the game for your PC (a few minutes, once), then you play.",
        ],
        "legal": "IE Recomp contains no game data and never downloads any: you need your own cartridge. It is a fan project, not affiliated with LEVEL-5 or Nintendo.",
        "faq_h": "Questions",
        "faq": [
            ("Can I play Inazuma Eleven 2 on PC?", "Yes: IE Recomp runs Inazuma Eleven 2 Firestorm and Blizzard natively on Windows, Linux and macOS, from your own DS cartridge."),
            ("Is it an emulator?", "No. It is a static recompilation: the DS code is translated to native C++ and built for your PC, which is how it reaches HD, widescreen and 60 fps."),
            ("Does it include the game or a ROM?", "No. IE Recomp contains no game files. You dump your own cartridge and the launcher builds the game from it."),
            ("Is it Inazuma Eleven Re?", "No. Inazuma Eleven Re is LEVEL-5's official remake. IE Recomp is an unofficial fan port of the original DS games."),
            ("Is it free?", "Yes, free and open source (MIT), with no ads and no account."),
            ("Does it run on Linux or Mac?", "Yes, both are tested. Linux: AppImage or tar.xz, with the system's C++ compiler (tested on Fedora). macOS: a .dmg for macOS 11 or later, tested on Apple silicon; Intel Macs should work too. The player guide has a part for each."),
        ],
        "footer": "IE Recomp, an unofficial fan project by NassCT and contributors. Inazuma Eleven is a trademark of LEVEL-5. Not affiliated with LEVEL-5 or Nintendo.",
        "other": ("fr/", "Français"),
    },
    "fr": {
        "path": "fr/",
        "locale": "fr_FR",
        "title": "Inazuma Eleven Recomp : Inazuma Eleven 2 sur PC (IE Recomp)",
        "description": "Joue à Inazuma Eleven 2 Tempête de Feu et de Glace en natif sur PC (Windows, Linux, macOS) : 3D HD, écran large, 60 fps, mods. Gratuit, depuis ta cartouche DS.",
        "nav": ["Télécharger", "Comment ça marche", "Questions", "Discord"],
        "h1": "Inazuma Eleven 2 et Inazuma Eleven, en natif sur PC",
        "lead": "IE Recomp reconstruit les jeux Nintendo DS pour Windows, Linux et macOS depuis ta propre cartouche : 3D nette jusqu'en 4K, écran large, 60 fps, manette, mods et sauvegardes rapides. Gratuit, open source et non officiel.",
        "download": "Télécharger le launcher",
        "downloads_h": "Téléchargements",
        "release_label": "Release Github",
        "source": "Code source sur GitHub",
        "caption": "Inazuma Eleven 2 dans IE Recomp : 3D ×4, écran large 16:9, texte HD.",
        "features_h": "Ce que tu y gagnes",
        "features": [
            ("HD et écran large", "3D dessinée jusqu'à ×10 (presque 4K), écran large 16:9 et 21:9, lissage (SMAA, FXAA, FSR 1), texte HD net."),
            ("Confort de jeu", "3D à 60 fps, accélération, retour en arrière, sauvegardes rapides, clavier et manette avec vibrations."),
            ("Mods et éditeur", "Packs de textures HD, traductions, et un éditeur de joueurs, techniques, boutiques et matchs."),
            ("Un vrai launcher", "Sauvegardes avec copies de sécurité, succès, galerie, lecteur de musique, mises à jour, présence Discord."),
        ],
        "games_h": "Jeux pris en charge",
        "games": "<b>Inazuma Eleven 2 : Tempête de Feu et Tempête de Glace</b> (cartouches françaises et européennes anglaises « Firestorm / Blizzard ») et <b>Inazuma Eleven</b> (cartouches française, anglaise et italienne) : les versions françaises sont jouées jusqu'au générique, puis l'après-jeu ; les européennes et l'italienne font tourner le même programme et sont testées. Interface en français, anglais, italien et japonais.",
        "how_h": "Comment ça marche",
        "how": [
            "Télécharge le launcher pour Windows 10/11, Linux ou macOS.",
            "Donne-lui le fichier .nds copié depuis ta propre cartouche Inazuma Eleven.",
            "Le launcher prépare le jeu pour ton PC (quelques minutes, une seule fois), puis tu joues.",
        ],
        "legal": "IE Recomp ne contient aucune donnée du jeu et n'en télécharge jamais : il te faut ta propre cartouche. C'est un projet de fans, sans lien avec LEVEL-5 ni Nintendo.",
        "faq_h": "Questions",
        "faq": [
            ("Peut-on jouer à Inazuma Eleven 2 sur PC ?", "Oui : IE Recomp fait tourner Inazuma Eleven 2 Tempête de Feu et Tempête de Glace en natif sous Windows, Linux et macOS, depuis ta propre cartouche DS."),
            ("C'est un émulateur ?", "Non. C'est une recompilation statique : le code de la DS est traduit en C++ natif et compilé pour ton PC, ce qui permet la HD, l'écran large et le 60 fps."),
            ("Le jeu ou une ROM est-il fourni ?", "Non. IE Recomp ne contient aucun fichier du jeu. Tu copies ta propre cartouche et le launcher prépare le jeu à partir d'elle."),
            ("C'est Inazuma Eleven Re ?", "Non. Inazuma Eleven Re est le remake officiel de LEVEL-5. IE Recomp est un portage non officiel, par des fans, des jeux DS d'origine."),
            ("C'est gratuit ?", "Oui, gratuit et open source (MIT), sans publicité ni compte."),
            ("Ça marche sous Linux ou sur Mac ?", "Oui, les deux sont testés. Linux : AppImage ou tar.xz, avec le compilateur C++ du système (testé sur Fedora). macOS : un .dmg pour macOS 11 ou plus récent, testé sur Apple silicon ; les Mac Intel devraient marcher aussi. Le guide du joueur a une partie pour chacun, pas encore publié."),
        ],
        "footer": "IE Recomp, projet de fans non officiel de NassCT et ses contributeurs. Inazuma Eleven est une marque de LEVEL-5. Sans lien avec LEVEL-5 ni Nintendo.",
        "other": ("../", "English"),
    },
}


def structured_data(lang: str, t: dict, url: str, version: str) -> str:
    page = url + t["path"]
    graph = [
        {
            "@type": "WebSite",
            "@id": url + "#website",
            "url": url,
            "name": "IE Recomp",
            "alternateName": ["ie-recomp", "Inazuma Eleven Recomp"],
            "inLanguage": ["en", "fr"],
        },
        {
            "@type": "Organization",
            "@id": url + "#org",
            "name": "IE Recomp",
            "url": url,
            "logo": url + "media/logo.png",
            "sameAs": [REPO, ENGINE, DISCORD, DECOMPBUDDY, RECOMPLAUNCHER],
        },
        {
            "@type": ["SoftwareApplication", "VideoGame"],
            "@id": url + "#app",
            "name": "IE Recomp",
            "alternateName": ["ie-recomp", "Inazuma Eleven Recomp", "Inazuma Eleven 2 PC port"],
            "description": t["description"],
            "url": page,
            "applicationCategory": "GameApplication",
            "operatingSystem": "Windows 10, Windows 11, Linux, macOS",
            "softwareVersion": version,
            "downloadUrl": DOWNLOAD,
            "codeRepository": REPO,
            "license": "https://opensource.org/licenses/MIT",
            "isAccessibleForFree": True,
            "offers": {"@type": "Offer", "price": "0", "priceCurrency": "EUR"},
            "image": url + "media/compare-field-recomp.webp",
            "screenshot": [url + "media/" + p for p in PICTURES[1:]],
            "inLanguage": ["en", "fr", "it", "ja"],
            "gamePlatform": ["PC", "Windows", "Linux", "macOS"],
            "genre": ["Sports", "Role-playing game"],
            "publisher": {"@id": url + "#org"},
            "author": {"@type": "Person", "name": "NassCT", "url": "https://github.com/NassCT"},
        },
        {
            "@type": "FAQPage",
            "@id": page + "#faq",
            "inLanguage": lang,
            "mainEntity": [
                {"@type": "Question", "name": q, "acceptedAnswer": {"@type": "Answer", "text": a}}
                for q, a in t["faq"]
            ],
        },
    ]
    return json.dumps({"@context": "https://schema.org", "@graph": graph}, ensure_ascii=False, indent=1)


def page(lang: str, url: str, version: str, google: str, bing: str) -> str:
    t = TEXTS[lang]
    e = html.escape
    here = url + t["path"]
    root = "" if lang == "en" else "../"
    verify = ""
    if google:
        verify += f'<meta name="google-site-verification" content="{e(google)}">\n'
    if bing:
        verify += f'<meta name="msvalidate.01" content="{e(bing)}">\n'
    alternates = "".join(
        f'<link rel="alternate" hreflang="{l}" href="{url + TEXTS[l]["path"]}">\n' for l in TEXTS
    ) + f'<link rel="alternate" hreflang="x-default" href="{url}">\n'
    features = "".join(f'<div class="card"><h3>{e(h)}</h3><p>{e(p)}</p></div>' for h, p in t["features"])
    how = "".join(f"<li>{e(s)}</li>" for s in t["how"])
    faq = "".join(f"<details><summary>{e(q)}</summary><p>{e(a)}</p></details>" for q, a in t["faq"])
    listings = " · ".join(f'<a href="{e(href)}">{e(label)}</a>' for label, href in LISTINGS)
    nav = t["nav"]
    other_href, other_name = t["other"]
    return f"""<!doctype html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{e(t['title'])}</title>
<meta name="description" content="{e(t['description'])}">
<meta name="robots" content="index,follow,max-image-preview:large">
<link rel="canonical" href="{here}">
{alternates}{verify}<meta property="og:type" content="website">
<meta property="og:site_name" content="IE Recomp">
<meta property="og:title" content="{e(t['title'])}">
<meta property="og:description" content="{e(t['description'])}">
<meta property="og:url" content="{here}">
<meta property="og:locale" content="{t['locale']}">
<meta property="og:image" content="{url}media/og.png">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta name="twitter:card" content="summary_large_image">
<meta name="twitter:title" content="{e(t['title'])}">
<meta name="twitter:description" content="{e(t['description'])}">
<meta name="twitter:image" content="{url}media/og.png">
<meta name="theme-color" content="#06122b">
<link rel="icon" href="{root}media/logo.png">
<link rel="stylesheet" href="{root}style.css">
<script type="application/ld+json">
{structured_data(lang, t, url, version)}
</script>
</head>
<body>
<div class="wrap">
<header><img src="{root}media/logo.png" alt="IE Recomp logo"><b>IE Recomp</b>
<nav><a href="#downloads">{e(nav[0])}</a><a href="#how">{e(nav[1])}</a><a href="#faq">{e(nav[2])}</a><a href="{DISCORD}">{e(nav[3])}</a><a href="{other_href}" hreflang="{'fr' if lang == 'en' else 'en'}">{other_name}</a></nav></header>
<main>
<div class="hero">
<h1>{e(t['h1'])}</h1>
<p>{e(t['lead'])}</p>
<a class="btn" href="#downloads">{e(t['download'])} · v{e(version)}</a>
<a class="btn alt" href="{REPO}">{e(t['source'])}</a>
<img class="shot" src="{root}media/compare-field-recomp.webp" width="1280" height="720" alt="{e(t['caption'])}" fetchpriority="high">
<p class="cap">{e(t['caption'])}</p>
</div>
<section><h2>{e(t['features_h'])}</h2><div class="grid">{features}</div></section>
<section><h2>{e(t['games_h'])}</h2><p>{t['games']}</p>
<img class="shot" src="{root}media/launcher-home.webp" width="1280" height="800" alt="IE Recomp launcher" loading="lazy"></section>
<section id="how"><h2>{e(t['how_h'])}</h2><ol>{how}</ol><p class="note">{e(t['legal'])}</p></section>
<section id="downloads"><h2>{e(t['downloads_h'])}</h2>
<a class="btn" href="{DOWNLOAD}#:~:text=Assets">{e(t['release_label'])}</a>
<p>{listings}</p></section>
<section id="faq"><h2>{e(t['faq_h'])}</h2>{faq}</section>
</main>
<footer>{e(t['footer'])} · <a href="{REPO}">GitHub</a> · <a href="{ENGINE}">Engine</a> · <a href="{DISCORD}">Discord</a></footer>
</div>
</body>
</html>
"""


def sitemap(url: str, today: str) -> str:
    entries = []
    for lang, t in TEXTS.items():
        links = "".join(
            f'\n    <xhtml:link rel="alternate" hreflang="{l}" href="{url + TEXTS[l]["path"]}"/>' for l in TEXTS
        )
        entries.append(
            f"  <url>\n    <loc>{url + t['path']}</loc>\n    <lastmod>{today}</lastmod>{links}\n  </url>"
        )
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">\n'
        + "\n".join(entries)
        + "\n</urlset>\n"
    )


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--url", required=True, help="the site's address, ending with /")
    ap.add_argument("--version", default="")
    a = ap.parse_args()
    url = a.url if a.url.endswith("/") else a.url + "/"
    version = a.version or "latest"
    out = Path(a.out)
    shutil.rmtree(out, ignore_errors=True)
    (out / "media").mkdir(parents=True)
    (out / "fr").mkdir()
    for p in PICTURES:
        shutil.copy2(MEDIA / p, out / "media" / p)
    og = HERE / "og.png"
    if og.exists():
        shutil.copy2(og, out / "media" / "og.png")
    shutil.copy2(HERE / "style.css", out / "style.css")
    google = os.environ.get("GOOGLE_SITE_VERIFICATION", "").strip()
    bing = os.environ.get("BING_SITE_VERIFICATION", "").strip()
    for lang, t in TEXTS.items():
        (out / t["path"] / "index.html").write_text(page(lang, url, version, google, bing), encoding="utf-8")
    # The 404 page is served at any depth: its links point to the site's root.
    (out / "404.html").write_text(
        page("en", url, version, google, bing).replace('href="style.css"', f'href="{url}style.css"')
        .replace('src="media/', f'src="{url}media/').replace('href="media/', f'href="{url}media/')
        .replace('href="fr/"', f'href="{url}fr/"').replace('<meta name="robots" content="index,follow,max-image-preview:large">', '<meta name="robots" content="noindex">'),
        encoding="utf-8")
    for name in ("robots.txt", "llms.txt"):
        text = (HERE / name).read_text(encoding="utf-8")
        (out / name).write_text(text.replace("{{SITE_URL}}", url).replace("{{VERSION}}", version), encoding="utf-8")
    today = datetime.date.today().isoformat()
    (out / "sitemap.xml").write_text(sitemap(url, today), encoding="utf-8")
    key = os.environ.get("INDEXNOW_KEY", "").strip()
    if key:
        if not re.fullmatch(r"[A-Za-z0-9-]{8,128}", key):
            raise SystemExit("INDEXNOW_KEY: 8 to 128 letters, digits or dashes")
        (out / f"{key}.txt").write_text(key, encoding="utf-8")
    (out / ".nojekyll").write_text("", encoding="utf-8")
    print(f"site: {len(TEXTS)} pages for {url} (version {version})")


if __name__ == "__main__":
    main()
