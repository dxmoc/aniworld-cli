"""Episode -> list[Hoster] with resolved languages.

Verified against the live site (2026-12 redesign). Each hoster of an episode page
is a ``<button>`` carrying ``data-play-url`` (``/r?t=<token>``),
``data-provider-name``, ``data-language-id`` (an integer) and
``data-language-label`` (e.g. "Deutsch · Synchron", "Englisch · Untertitel").
The language is read off the label here, never hardcoded from the id.
"""

from __future__ import annotations

from bs4 import BeautifulSoup

from . import config, http
from .models import Episode, Hoster

_BUTTONS = "button[data-play-url][data-provider-name][data-language-id]"


def _classify_language(label: str) -> str:
    """Map a language label like "Deutsch · Untertitel" to a canonical token."""
    blob = label.lower()
    english = "englisch" in blob or "english" in blob
    if "untertitel" in blob or "sub" in blob:
        return config.LANG_ENG_SUB if english else config.LANG_GER_SUB
    if "deutsch" in blob or "german" in blob:
        return config.LANG_GER_DUB
    return config.LANG_ENG_SUB if english else ""


def _buttons(markup: str):
    for button in BeautifulSoup(markup, "html.parser").select(_BUTTONS):
        try:
            key = int(button["data-language-id"])
        except (TypeError, ValueError):
            continue
        yield button, key


def parse_language_map(markup: str) -> dict[int, str]:
    """Discover the page's language-id -> canonical-token mapping."""
    return {
        key: _classify_language(b.get("data-language-label", "")) or f"lang-{key}"
        for b, key in _buttons(markup)
    }


def parse_hosters(markup: str) -> list[Hoster]:
    """Parse the hoster buttons, attaching the resolved language to each entry."""
    hosters: list[Hoster] = []
    for button, key in _buttons(markup):
        target = button["data-play-url"]
        name = button["data-provider-name"].strip()
        if not target.startswith("/r?") or not name:
            continue
        lang = _classify_language(button.get("data-language-label", ""))
        hosters.append(
            Hoster(
                name=name,
                lang_key=key,
                lang=lang or f"lang-{key}",
                redirect_url=config.BASE_URL + target,
            )
        )
    return hosters


def list_hosters(episode: Episode) -> list[Hoster]:
    """Fetch the episode page and return its hoster entries with languages."""
    return parse_hosters(http.get(episode.url).text)
