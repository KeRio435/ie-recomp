"""Six-language translation catalog for the IE Recomp static website."""

from __future__ import annotations

from .de import DATA as DE
from .en import DATA as EN
from .es import DATA as ES
from .fr import DATA as FR
from .it import DATA as IT
from .ja import DATA as JA

TEXTS: dict[str, dict] = {
    "en": EN,
    "fr": FR,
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
