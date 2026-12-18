"""Six-language translation catalog for the IE Recomp static website."""

from __future__ import annotations

from .de import DATA as DE
from .en import DATA as EN
from .es import DATA as ES
from .fr import DATA as FR
from .it import DATA as IT
from .ja import DATA as JA

import re

_FR_SPACE = re.compile(r" ([?!:;»])")


def _french_typography(value):
    """French puts a non-breaking space before ? ! : ; and inside « », so a sign never starts a line."""
    if isinstance(value, str):
        return _FR_SPACE.sub("\u00a0\\1", value).replace("« ", "«\u00a0")
    if isinstance(value, dict):
        return {k: _french_typography(v) for k, v in value.items()}
    if isinstance(value, list):
        return [_french_typography(v) for v in value]
    if isinstance(value, tuple):
        return tuple(_french_typography(v) for v in value)
    return value


TEXTS: dict[str, dict] = {
    "en": EN,
    "fr": _french_typography(FR),
    "es": ES,
    "it": IT,
    "de": DE,
    "ja": JA,
}

PAGES: tuple[tuple[str, str], ...] = (
    ("home", ""),
    ("games", "games/"),
    ("download", "download/"),
    ("guide", "guide/"),
    ("faq", "faq/"),
    ("mods", "mods/"),
    ("discord", "discord/"),
    ("legal", "legal/"),
)
