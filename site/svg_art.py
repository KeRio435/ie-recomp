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
