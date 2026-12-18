"""Original SVG artwork, favicon, diagrams, and UI icons for the IE Recomp website.

All graphics in this module are 100% original vector art (zero third-party or copyrighted assets).
"""

from __future__ import annotations

import html

# Crisp 24x24 stroke-based UI icons (no external icon CDN).
ICONS: dict[str, str] = {
    "download": '<path d="M12 3v12m0 0l-4.5-4.5M12 15l4.5-4.5M4 18.5h16"/>',
    "github": '<path d="M9 19c-4.5 1.4-4.5-2.3-6.3-2.8m12.6 5.6v-3.5a3 3 0 0 0-.8-2.3c2.8-.3 5.8-1.4 5.8-6.3a4.9 4.9 0 0 0-1.3-3.4 4.6 4.6 0 0 0-.1-3.4s-1.1-.3-3.5 1.3a12.1 12.1 0 0 0-6.4 0C6.6 2.6 5.5 2.9 5.5 2.9a4.6 4.6 0 0 0-.1 3.4 4.9 4.9 0 0 0-1.3 3.4c0 4.9 3 6 5.8 6.3a3 3 0 0 0-.8 2.3v3.5"/>',
    "discord": '<path d="M9 11.5a1 1 0 1 0 0 2 1 1 0 0 0 0-2zm6 0a1 1 0 1 0 0 2 1 1 0 0 0 0-2z"/><path d="M7.5 6.5c1.5-.7 3-.9 4.5-.9s3 .2 4.5.9l1.2 1.1c1.1 2.2 1.6 4.8 1.3 7.5-1.4 1.1-2.9 1.8-4.5 2.2l-.9-1.5c.8-.3 1.5-.7 2.1-1.2m-7.4 0c.6.5 1.3.9 2.1 1.2l-.9 1.5c-1.6-.4-3.1-1.1-4.5-2.2-.3-2.7.2-5.3 1.3-7.5l1.2-1.1z"/>',
    "book": '<path d="M4 5.5A2.5 2.5 0 0 1 6.5 3H20v16H6.5A2.5 2.5 0 0 0 4 21.5z"/><path d="M4 18.5A2.5 2.5 0 0 1 6.5 16H20"/>',
    "gamepad": '<rect x="2.5" y="7" width="19" height="10.5" rx="4.5"/><path d="M7 10.5v4M5 12.5h4M15.5 11.2h.01M17.8 13.5h.01"/>',
    "monitor": '<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/>',
    "widescreen": '<rect x="2" y="5.5" width="20" height="13" rx="2"/><path d="M6 12l2.5-2.5M6 12l2.5 2.5M18 12l-2.5-2.5M18 12l-2.5 2.5"/>',
    "bolt": '<path d="M13 2L4.5 13.5H12L11 22l8.5-11.5H12L13 2z"/>',
    "sliders": '<path d="M4 7h4m4 0h8M4 12h10m4 0h2M4 17h6m4 0h6"/><circle cx="10" cy="7" r="2"/><circle cx="16" cy="12" r="2"/><circle cx="12" cy="17" r="2"/>',
    "trophy": '<path d="M8 4h8v5a4 4 0 0 1-8 0V4zM8 6H5a2 2 0 0 0 0 4h3M16 6h3a2 2 0 0 1 0 4h-3M12 13v4M9 20h6M10 17h4"/>',
    "globe": '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a13 13 0 0 1 0 18M12 3a13 13 0 0 0 0 18"/>',
    "shield": '<path d="M12 3l7.5 3v6c0 4.6-3.2 8.2-7.5 9.5-4.3-1.3-7.5-4.9-7.5-9.5V6L12 3z"/><path d="M9.2 12.2l2 2 3.8-4"/>',
    "cpu": '<rect x="6" y="6" width="12" height="12" rx="2"/><rect x="9.5" y="9.5" width="5" height="5" rx="0.5"/><path d="M9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4"/>',
    "layers": '<path d="M12 3l9 4.8-9 4.8-9-4.8L12 3z"/><path d="M3 12.5l9 4.8 9-4.8M3 17l9 4.8 9-4.8"/>',
    "puzzle": '<path d="M10 3.5a2 2 0 1 1 4 0V6h4a2 2 0 0 1 2 2v3.5h-2a2 2 0 1 0 0 4h2V19a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-3.5h2a2 2 0 1 0 0-4H4V8a2 2 0 0 1 2-2h4V3.5z"/>',
    "windows": '<path d="M3.5 5.5l7.5-1.2v7.2H3.5zm8.8-1.4L20.5 3v8.5h-8.2zM3.5 12.8H11v7.2l-7.5-1.2zm8.8 0h8.2V21l-8.2-1.1z"/>',
    "terminal": '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M7.5 9.5l3 2.5-3 2.5M12.5 14.5h4"/>',
    "apple": '<path d="M15.5 12.6c0-2 1.6-3 1.7-3.1a3.6 3.6 0 0 0-2.9-1.5c-1.2-.1-2.4.7-3 .7-.6 0-1.6-.7-2.6-.7a3.9 3.9 0 0 0-3.3 2c-1.4 2.4-.4 6 1 8 .7 1 1.5 2 2.5 2 1 0 1.4-.6 2.6-.6 1.2 0 1.5.6 2.6.6 1.1 0 1.8-1 2.4-2a8.4 8.4 0 0 0 1.1-2.3 3.4 3.4 0 0 1-2.1-3.1z"/><path d="M14 5.8a3.2 3.2 0 0 0 .8-2.3 3.3 3.3 0 0 0-2.2 1.1 3.1 3.1 0 0 0-.8 2.2 2.8 2.8 0 0 0 2.2-1z"/>',
    "smartphone": '<rect x="6.5" y="2.5" width="11" height="19" rx="2.5"/><path d="M10.5 18.5h3"/>',
    "check": '<path d="M5 12.5l4.2 4.2L19 7"/>',
    "clock": '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.5 2"/>',
    "wrench": '<path d="M14.7 6.3a4 4 0 0 0-5.4 5.4L4 17l3 3 5.3-5.3a4 4 0 0 0 5.4-5.4l-2.3 2.3-2.1-.7-.7-2.1 2.1-2.5z"/>',
    "menu": '<path d="M4 7h16M4 12h16M4 17h16"/>',
    "close": '<path d="M6 6l12 12M18 6L6 18"/>',
    "chevron": '<path d="M6.5 9.5L12 15l5.5-5.5"/>',
    "external": '<path d="M14 4h6v6M10 14L20 4M18 13v6a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h6"/>',
    "alert": '<path d="M12 3.5L2.8 19.5h18.4L12 3.5z"/><path d="M12 9.5v4.5M12 17h.01"/>',
    "lock": '<rect x="5" y="10.5" width="14" height="10" rx="2"/><path d="M8 10.5V7.5a4 4 0 0 1 8 0v3"/>',
    "copy": '<rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1"/>',
    "scale": '<path d="M12 3v17M5 20h14M6 7h12M6 7l-2.5 6h5L6 7zm12 0l-2.5 6h5L18 7z"/>',
    "heart": '<path d="M12 20.5s-7.5-4.7-7.5-10.2A4.3 4.3 0 0 1 12 7.5a4.3 4.3 0 0 1 7.5 2.8c0 5.5-7.5 10.2-7.5 10.2z"/>',
    "arrow-right": '<path d="M5 12h14m-5-5l5 5-5 5"/>',
    "cartridge": '<path d="M5 4h11l3 3v13a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V4z"/><rect x="8" y="10" width="8" height="7" rx="1"/>',
}


def icon(name: str, cls: str = "ic") -> str:
    """Return an inline SVG icon with aria-hidden."""
    body = ICONS[name]
    return (
        f'<svg class="{cls}" viewBox="0 0 24 24" fill="none" stroke="currentColor" '
        f'stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" '
        f'aria-hidden="true" focusable="false">{body}</svg>'
    )


def favicon_svg() -> str:
    """Generate a crisp original SVG favicon matching the IE Recomp ball + lightning brand."""
    return """<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#0d2252"/>
      <stop offset="100%" stop-color="#050b1e"/>
    </linearGradient>
    <linearGradient id="bolt" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#ffd34d"/>
      <stop offset="55%" stop-color="#ff9a1f"/>
      <stop offset="100%" stop-color="#ff6200"/>
    </linearGradient>
    <linearGradient id="ball" x1="0.2" y1="0.1" x2="0.85" y2="0.9">
      <stop offset="0%" stop-color="#69e2ff"/>
      <stop offset="50%" stop-color="#2a8bff"/>
      <stop offset="100%" stop-color="#1348c2"/>
    </linearGradient>
  </defs>
  <rect x="2" y="2" width="60" height="60" rx="14" fill="url(#bg)" stroke="#3ad0ff" stroke-opacity="0.45" stroke-width="2"/>
  <path d="M47 9L28 31h11L17 55l18-23H24L47 9z" fill="url(#bolt)" stroke="#fff3c4" stroke-width="1.2" stroke-linejoin="round"/>
  <circle cx="32" cy="32" r="14.5" fill="url(#ball)" stroke="#e8f6ff" stroke-width="1.8"/>
  <polygon points="32,24.2 38.2,28.8 35.8,36.2 28.2,36.2 25.8,28.8" fill="#ffffff" fill-opacity="0.92"/>
  <path d="M32 17.5v6.7M38.2 28.8l6.2-2.2M35.8 36.2l3.8 5.2M28.2 36.2l-3.8 5.2M25.8 28.8l-6.2-2.2" stroke="#ffffff" stroke-opacity="0.82" stroke-width="1.6" stroke-linecap="round"/>
</svg>
"""


def hero_backdrop_svg() -> str:
    """Custom layered geometric lightning-pitch SVG backdrop for the Home hero."""
    return """<svg class="hero-pitch-svg" viewBox="0 0 1440 700" preserveAspectRatio="xMidYMid slice" aria-hidden="true" focusable="false">
  <defs>
    <radialGradient id="pitchGlow" cx="50%" cy="46%" r="55%">
      <stop offset="0%" stop-color="#2a6bff" stop-opacity="0.28"/>
      <stop offset="52%" stop-color="#3ad0ff" stop-opacity="0.08"/>
      <stop offset="100%" stop-color="#050b1e" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="boltBeam" x1="0%" y1="100%" x2="100%" y2="0%">
      <stop offset="0%" stop-color="#ff7a14" stop-opacity="0"/>
      <stop offset="35%" stop-color="#ffae2e" stop-opacity="0.22"/>
      <stop offset="60%" stop-color="#ffd34d" stop-opacity="0.34"/>
      <stop offset="100%" stop-color="#3ad0ff" stop-opacity="0"/>
    </linearGradient>
    <linearGradient id="pitchFade" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#3ad0ff" stop-opacity="0.03"/>
      <stop offset="45%" stop-color="#3ad0ff" stop-opacity="0.20"/>
      <stop offset="100%" stop-color="#2a6bff" stop-opacity="0.04"/>
    </linearGradient>
    <pattern id="hexMesh" width="48" height="83.14" patternUnits="userSpaceOnUse">
      <path d="M24 0L48 13.86V41.57L24 55.43L0 41.57V13.86Z M24 55.43V83.14" fill="none" stroke="#8ec8ff" stroke-opacity="0.065" stroke-width="1"/>
    </pattern>
  </defs>
  <rect width="1440" height="700" fill="url(#hexMesh)"/>
  <ellipse cx="720" cy="310" rx="680" ry="320" fill="url(#pitchGlow)"/>
  <!-- Perspective football pitch architecture -->
  <g stroke="url(#pitchFade)" stroke-width="1.35" fill="none">
    <polygon points="160,640 340,260 1100,260 1280,640"/>
    <line x1="250" y1="450" x2="1190" y2="450"/>
    <line x1="720" y1="260" x2="720" y2="640" stroke-dasharray="6 8" stroke-opacity="0.5"/>
    <ellipse cx="720" cy="450" rx="165" ry="62"/>
    <circle cx="720" cy="450" r="5" fill="#3ad0ff" fill-opacity="0.45"/>
    <path d="M475 260 L440 345 L1000 345 L965 260"/>
    <path d="M565 260 L548 302 L892 302 L875 260"/>
    <path d="M350 640 L395 545 L1045 545 L1090 640"/>
  </g>
  <!-- Dynamic Inazuma-inspired geometric energy slash -->
  <g class="hero-bolt-layer">
    <polygon points="1050,55 1295,12 1030,270 1155,270 795,585 955,340 845,340" fill="url(#boltBeam)"/>
    <polyline points="1220,38 975,276 1085,276 850,505" fill="none" stroke="#ffd34d" stroke-opacity="0.34" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>
    <polyline points="200,560 415,320 335,320 530,130" fill="none" stroke="#3ad0ff" stroke-opacity="0.22" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>
  </g>
</svg>"""


def compare_before_svg(labels: dict[str, str]) -> str:
    """Original custom SVG depicting original DS 4:3 dual-screen output (Before)."""
    e = html.escape
    tag_ds = e(labels["ds_badge"])
    sub_ds = e(labels["ds_res"])
    top_lbl = e(labels["top_screen"])
    bot_lbl = e(labels["bottom_screen"])
    return f"""<svg class="cmp-svg" viewBox="0 0 960 540" xmlns="http://www.w3.org/2000/svg" role="img" aria-label="{tag_ds}">
  <defs>
    <pattern id="dsPx" width="12" height="12" patternUnits="userSpaceOnUse">
      <rect width="12" height="12" fill="none" stroke="#0b1730" stroke-opacity="0.45" stroke-width="1"/>
    </pattern>
    <linearGradient id="dsBg" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#070e22"/>
      <stop offset="100%" stop-color="#040814"/>
    </linearGradient>
    <linearGradient id="dsGrass" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#19443a"/>
      <stop offset="100%" stop-color="#11312a"/>
    </linearGradient>
  </defs>
  <rect width="960" height="540" fill="url(#dsBg)"/>
  <!-- Pillarboxed dark bars symbolizing 4:3 limits -->
  <rect x="0" y="0" width="240" height="540" fill="#030713" fill-opacity="0.82"/>
  <rect x="720" y="0" width="240" height="540" fill="#030713" fill-opacity="0.82"/>
  <line x1="240" y1="0" x2="240" y2="540" stroke="#2c4373" stroke-dasharray="6 6" stroke-width="1.5"/>
  <line x1="720" y1="0" x2="720" y2="540" stroke="#2c4373" stroke-dasharray="6 6" stroke-width="1.5"/>

  <!-- Original DS dual stacked viewport centered -->
  <g transform="translate(328, 38)">
    <!-- Shell silhouette -->
    <rect x="-14" y="-12" width="332" height="488" rx="18" fill="#0d1b3b" stroke="#2d4c85" stroke-width="2"/>
    <!-- Top DS 4:3 screen (256x192 scaled) -->
    <rect x="12" y="10" width="280" height="210" rx="4" fill="#0b2435" stroke="#45679e" stroke-width="1.5"/>
    <rect x="12" y="10" width="280" height="72" fill="#183862"/>
    <rect x="12" y="82" width="280" height="138" fill="url(#dsGrass)"/>
    <!-- Chunky low-res pixelated pitch lines -->
    <rect x="52" y="104" width="200" height="92" fill="none" stroke="#8cc7a8" stroke-width="4"/>
    <line x1="152" y1="104" x2="152" y2="196" stroke="#8cc7a8" stroke-width="4"/>
    <rect x="130" y="130" width="44" height="40" fill="none" stroke="#8cc7a8" stroke-width="4"/>
    <!-- Blocky pixel players -->
    <rect x="96" y="134" width="14" height="18" fill="#ffd34d"/>
    <rect x="184" y="146" width="14" height="18" fill="#6ab5ff"/>
    <rect x="148" y="144" width="10" height="10" fill="#eef6ff"/>
    <!-- Pixel grid overlay -->
    <rect x="12" y="10" width="280" height="210" fill="url(#dsPx)"/>
    <text x="24" y="34" fill="#a8c3ea" font-family="ui-monospace, monospace" font-size="12" font-weight="700">{top_lbl}</text>

    <!-- Hinge separator -->
    <rect x="12" y="232" width="280" height="12" rx="4" fill="#172c59"/>

    <!-- Bottom DS 4:3 touch screen -->
    <rect x="12" y="256" width="280" height="204" rx="4" fill="#0d2830" stroke="#45679e" stroke-width="1.5"/>
    <rect x="28" y="278" width="248" height="160" fill="#154037" stroke="#5c9883" stroke-width="2"/>
    <line x1="152" y1="278" x2="152" y2="438" stroke="#5c9883" stroke-width="2"/>
    <circle cx="152" cy="358" r="24" fill="none" stroke="#5c9883" stroke-width="2"/>
    <rect x="12" y="256" width="280" height="204" fill="url(#dsPx)"/>
    <text x="24" y="278" fill="#a8c3ea" font-family="ui-monospace, monospace" font-size="12" font-weight="700">{bot_lbl}</text>
  </g>

  <!-- Corner label -->
  <g transform="translate(26, 26)">
    <rect width="202" height="58" rx="8" fill="#071330" fill-opacity="0.92" stroke="#45679e" stroke-width="1.2"/>
    <text x="14" y="26" fill="#d9e7ff" font-family="system-ui, sans-serif" font-size="14" font-weight="700">{tag_ds}</text>
    <text x="14" y="46" fill="#8ea7d4" font-family="ui-monospace, monospace" font-size="12">{sub_ds}</text>
  </g>
</svg>"""


def compare_after_svg(labels: dict[str, str]) -> str:
    """Original custom SVG depicting native PC Widescreen HD + 60 FPS + PiP output (After)."""
    e = html.escape
    tag_hd = e(labels["hd_badge"])
    sub_hd = e(labels["hd_res"])
    pip_lbl = e(labels["pip_label"])
    fps_lbl = e(labels["fps_badge"])
    return f"""<svg class="cmp-svg" viewBox="0 0 960 540" xmlns="http://www.w3.org/2000/svg" role="img" aria-label="{tag_hd}">
  <defs>
    <linearGradient id="skyHd" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#07193f"/>
      <stop offset="60%" stop-color="#0e3375"/>
      <stop offset="100%" stop-color="#19529e"/>
    </linearGradient>
    <linearGradient id="turfHd" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#0c5e4b"/>
      <stop offset="50%" stop-color="#0f7c5e"/>
      <stop offset="100%" stop-color="#094a3c"/>
    </linearGradient>
    <radialGradient id="floodL" cx="18%" cy="18%" r="42%">
      <stop offset="0%" stop-color="#3ad0ff" stop-opacity="0.45"/>
      <stop offset="100%" stop-color="#3ad0ff" stop-opacity="0"/>
    </radialGradient>
    <radialGradient id="floodR" cx="84%" cy="14%" r="44%">
      <stop offset="0%" stop-color="#ffd34d" stop-opacity="0.34"/>
      <stop offset="100%" stop-color="#ffd34d" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="kickArc" x1="0%" y1="100%" x2="100%" y2="0%">
      <stop offset="0%" stop-color="#3ad0ff" stop-opacity="0.1"/>
      <stop offset="45%" stop-color="#ff9a1f" stop-opacity="0.88"/>
      <stop offset="100%" stop-color="#ffd34d" stop-opacity="0.98"/>
    </linearGradient>
  </defs>

  <!-- Full 16:9 widescreen stadium sky -->
  <rect width="960" height="540" fill="url(#skyHd)"/>
  <rect width="960" height="310" fill="url(#floodL)"/>
  <rect width="960" height="310" fill="url(#floodR)"/>

  <!-- Stadium upper bowl geometric silhouette (100% original architecture) -->
  <path d="M0 198 Q480 124 960 198 L960 255 L0 255 Z" fill="#091d46" stroke="#3ad0ff" stroke-opacity="0.35" stroke-width="1.5"/>
  <path d="M0 226 Q480 166 960 226" fill="none" stroke="#58b8ff" stroke-opacity="0.32" stroke-width="1.2"/>
  <!-- Floodlight towers -->
  <g stroke="#7fd8ff" stroke-opacity="0.55" stroke-width="2" fill="none">
    <path d="M132 195 L156 96 L192 96"/>
    <rect x="148" y="84" width="52" height="16" rx="4" fill="#d8f5ff" stroke="none"/>
    <path d="M624 178 L602 96 L568 96"/>
    <rect x="560" y="84" width="52" height="16" rx="4" fill="#fff1c2" stroke="none"/>
  </g>

  <!-- Wide crisp HD perspective pitch -->
  <rect x="0" y="232" width="960" height="308" fill="url(#turfHd)"/>
  <!-- Alternating mowed turf stripes -->
  <g fill="#ffffff" fill-opacity="0.045">
    <polygon points="80,232 190,232 100,540 -40,540"/>
    <polygon points="300,232 415,232 385,540 245,540"/>
    <polygon points="545,232 660,232 715,540 575,540"/>
    <polygon points="770,232 880,232 1000,540 860,540"/>
  </g>
  <!-- Razor-sharp pitch markings -->
  <g stroke="#d8fff0" stroke-opacity="0.82" stroke-width="2.6" fill="none">
    <polygon points="-40,515 110,248 850,248 1000,515"/>
    <line x1="480" y1="248" x2="480" y2="515"/>
    <ellipse cx="480" cy="368" rx="135" ry="44"/>
    <circle cx="480" cy="368" r="5" fill="#e8fff6"/>
    <!-- Penalty box left & right -->
    <polygon points="48,325 186,325 144,442 -12,442"/>
    <polygon points="912,325 774,325 816,442 972,442"/>
    <!-- Goal frame -->
    <path d="M402 248 L412 204 L548 204 L558 248" stroke="#eaf6ff" stroke-width="2.4"/>
  </g>

  <!-- Crisp vector dynamic ball + lightning trajectory -->
  <path d="M235 425 Q395 275 568 318" fill="none" stroke="url(#kickArc)" stroke-width="6" stroke-linecap="round"/>
  <path d="M265 435 Q410 302 555 332" fill="none" stroke="#3ad0ff" stroke-opacity="0.65" stroke-width="2" stroke-dasharray="10 8" stroke-linecap="round"/>
  <g transform="translate(572, 318)">
    <circle r="24" fill="#ffd34d" fill-opacity="0.22"/>
    <circle r="15" fill="#2a8bff" stroke="#ffffff" stroke-width="2"/>
    <polygon points="0,-7 6.5,-2 4,6 -4,6 -6.5,-2" fill="#ffffff"/>
  </g>

  <!-- Sleek floating Picture-in-Picture / Second Window tactical card -->
  <g transform="translate(682, 344)">
    <rect width="250" height="168" rx="10" fill="#06122c" fill-opacity="0.90" stroke="#3ad0ff" stroke-opacity="0.72" stroke-width="1.6"/>
    <rect x="0" y="0" width="150" height="3" fill="#3ad0ff"/>
    <text x="14" y="24" fill="#ffd34d" font-family="system-ui, sans-serif" font-size="11.5" font-weight="700" letter-spacing="0.4">{pip_lbl}</text>
    <!-- Crisp tactical radar -->
    <rect x="14" y="34" width="222" height="118" rx="5" fill="#0b3634" stroke="#3ad0ff" stroke-opacity="0.4" stroke-width="1.2"/>
    <line x1="125" y1="34" x2="125" y2="152" stroke="#6ce0c5" stroke-opacity="0.55" stroke-width="1.2"/>
    <circle cx="125" cy="93" r="20" fill="none" stroke="#6ce0c5" stroke-opacity="0.55" stroke-width="1.2"/>
    <!-- Team formation markers -->
    <circle cx="52" cy="93" r="4.5" fill="#3ad0ff"/>
    <circle cx="88" cy="64" r="4.5" fill="#3ad0ff"/>
    <circle cx="88" cy="122" r="4.5" fill="#3ad0ff"/>
    <circle cx="136" cy="84" r="5" fill="#ffd34d"/>
    <circle cx="176" cy="70" r="4.5" fill="#ff7a14"/>
    <circle cx="176" cy="116" r="4.5" fill="#ff7a14"/>
    <path d="M88 64 L136 84" stroke="#ffd34d" stroke-width="1.5" stroke-dasharray="4 3"/>
  </g>

  <!-- Top-right HD badge -->
  <g transform="translate(682, 26)">
    <rect width="252" height="58" rx="8" fill="#071535" fill-opacity="0.90" stroke="#3ad0ff" stroke-opacity="0.6" stroke-width="1.4"/>
    <rect x="0" y="0" width="142" height="3" rx="1.5" fill="#ff9a1f"/>
    <text x="14" y="26" fill="#eef4ff" font-family="system-ui, sans-serif" font-size="14" font-weight="700">{tag_hd}</text>
    <text x="14" y="46" fill="#3ad0ff" font-family="ui-monospace, monospace" font-size="12" font-weight="700">{sub_hd}</text>
  </g>

  <!-- Bottom-left performance chip -->
  <g transform="translate(26, 474)">
    <rect width="230" height="38" rx="7" fill="#071535" fill-opacity="0.88" stroke="#ffd34d" stroke-opacity="0.55" stroke-width="1.2"/>
    <text x="14" y="24" fill="#ffd34d" font-family="ui-monospace, monospace" font-size="12.5" font-weight="700">{fps_lbl}</text>
  </g>
</svg>"""


def pipeline_diagram_svg(steps: tuple[str, str, str], subs: tuple[str, str, str], aria: str) -> str:
    """Custom 3-step static recompilation pipeline diagram SVG (Cartridge -> Recompiler -> Native PC)."""
    e = html.escape
    s1, s2, s3 = (e(s) for s in steps)
    d1, d2, d3 = (e(s) for s in subs)
    return f"""<svg class="diagram-svg" viewBox="0 0 920 190" xmlns="http://www.w3.org/2000/svg" role="img" aria-label="{e(aria)}">
  <defs>
    <linearGradient id="cardGrad" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#0d2252" stop-opacity="0.92"/>
      <stop offset="100%" stop-color="#071330" stop-opacity="0.96"/>
    </linearGradient>
    <linearGradient id="arrowGrad" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0%" stop-color="#3ad0ff"/>
      <stop offset="100%" stop-color="#ffd34d"/>
    </linearGradient>
  </defs>
  <!-- Step 1 -->
  <g transform="translate(10, 18)">
    <rect width="260" height="154" rx="12" fill="url(#cardGrad)" stroke="#3ad0ff" stroke-opacity="0.35" stroke-width="1.4"/>
    <rect x="0" y="0" width="150" height="3.5" rx="1.5" fill="#3ad0ff"/>
    <circle cx="38" cy="44" r="18" fill="#102b66" stroke="#3ad0ff" stroke-width="1.5"/>
    <text x="38" y="50" text-anchor="middle" fill="#3ad0ff" font-family="system-ui, sans-serif" font-size="15" font-weight="800">1</text>
    <text x="20" y="95" fill="#eef4ff" font-family="system-ui, sans-serif" font-size="16" font-weight="700">{s1}</text>
    <text x="20" y="122" fill="#9fb4dc" font-family="ui-monospace, monospace" font-size="12.5">{d1}</text>
  </g>
  <!-- Arrow 1->2 -->
  <path d="M280 95 H318 M308 85 L320 95 L308 105" fill="none" stroke="url(#arrowGrad)" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"/>
  <!-- Step 2 -->
  <g transform="translate(330, 18)">
    <rect width="260" height="154" rx="12" fill="url(#cardGrad)" stroke="#ffae2e" stroke-opacity="0.45" stroke-width="1.4"/>
    <rect x="0" y="0" width="150" height="3.5" rx="1.5" fill="#ff9a1f"/>
    <circle cx="38" cy="44" r="18" fill="#2d1e0a" stroke="#ffae2e" stroke-width="1.5"/>
    <text x="38" y="50" text-anchor="middle" fill="#ffd34d" font-family="system-ui, sans-serif" font-size="15" font-weight="800">2</text>
    <text x="20" y="95" fill="#eef4ff" font-family="system-ui, sans-serif" font-size="16" font-weight="700">{s2}</text>
    <text x="20" y="122" fill="#ffd34d" font-family="ui-monospace, monospace" font-size="12.5">{d2}</text>
  </g>
  <!-- Arrow 2->3 -->
  <path d="M600 95 H638 M628 85 L640 95 L628 105" fill="none" stroke="url(#arrowGrad)" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"/>
  <!-- Step 3 -->
  <g transform="translate(650, 18)">
    <rect width="260" height="154" rx="12" fill="url(#cardGrad)" stroke="#34d399" stroke-opacity="0.45" stroke-width="1.4"/>
    <rect x="0" y="0" width="150" height="3.5" rx="1.5" fill="#34d399"/>
    <circle cx="38" cy="44" r="18" fill="#0c2f28" stroke="#34d399" stroke-width="1.5"/>
    <text x="38" y="50" text-anchor="middle" fill="#34d399" font-family="system-ui, sans-serif" font-size="15" font-weight="800">3</text>
    <text x="20" y="95" fill="#eef4ff" font-family="system-ui, sans-serif" font-size="16" font-weight="700">{s3}</text>
    <text x="20" y="122" fill="#9be7c7" font-family="ui-monospace, monospace" font-size="12.5">{d3}</text>
  </g>
</svg>"""
