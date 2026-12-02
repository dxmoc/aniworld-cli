"""Search: query -> list[Series].

Verified against the live site (2026-12 redesign): ``GET /suche?term=<q>&type=shows``
renders a grid of ``.cover-card`` cards, each with an ``a.show-cover`` link to the
series root (``/anime/<slug>``) and the title in ``h6.show-title``.
"""

from __future__ import annotations

import html

from bs4 import BeautifulSoup

from . import config, http
from .models import Series

SEARCH_PATH = "/suche"


def _slug(link: str) -> str | None:
    """``/anime/<slug>`` -> slug; anything deeper or elsewhere -> None."""
    parts = [p for p in link.split("/") if p]
    return parts[1] if len(parts) == 2 and parts[0] == "anime" else None


def parse(markup: str, query: str = "") -> list[Series]:
    """Turn the search page into de-duplicated series. Offline-testable.

    The site ranks loosely, so series whose title contains ``query`` are moved
    to the front, keeping the site's order otherwise.
    """
    seen: set[str] = set()
    out: list[Series] = []
    for card in BeautifulSoup(markup, "html.parser").select(".cover-card"):
        link = card.select_one("a.show-cover[href]")
        slug = _slug(link["href"]) if link else None
        if not slug or slug in seen:
            continue
        seen.add(slug)
        heading = card.select_one(".show-title")
        title = html.unescape(" ".join(heading.get_text().split())) if heading else slug
        out.append(Series(title=title, slug=slug, url=f"{config.BASE_URL}/anime/{slug}"))
    needle = query.strip().lower()
    return sorted(out, key=lambda s: needle not in s.title.lower()) if needle else out


def search(query: str) -> list[Series]:
    """Query the live search page and return matching series."""
    query = (query or "").strip()
    if not query:
        return []
    # shortcut: only the first result page (24 series); add paging if that is too few.
    url = config.BASE_URL + SEARCH_PATH
    resp = http.get(url, params={"term": query, "type": "shows"})
    if 'action="/suche"' not in resp.text:
        # Not the site's own page (it always carries the search form): a soft
        # block or maintenance page answered, so an empty result would be a lie.
        raise http.Blocked(url, resp.status_code, "an HTML page")
    return parse(resp.text, query)
