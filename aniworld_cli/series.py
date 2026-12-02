"""Series -> seasons/episodes.

Verified against the live site (2026-12 redesign). A series or season page has

* ``<nav id="season-nav">`` with links ``/anime/<slug>/staffel-<n>``; films and
  OVAs are season 0 (``staffel-0``),
* ``<nav id="episode-nav">`` listing only the *currently active* season's episodes
  (``/anime/<slug>/staffel-<n>/episode-<m>``), and
* ``tr.episode-row`` rows (``onclick="window.location='<episode url>'"``) whose
  ``td.episode-title-cell`` holds the German title in ``<strong>`` (empty when
  there is none) and the original one in ``<span>``.

So to enumerate a season we fetch that season's own page and read its episode list.
"""

from __future__ import annotations

import functools
import html
import re

from bs4 import BeautifulSoup

from . import config, http
from .models import Episode, Series

FILMS_SEASON = 0


@functools.lru_cache(maxsize=2)  # seasons and episodes are read off the same page
def _soup(markup: str) -> BeautifulSoup:
    return BeautifulSoup(markup, "html.parser")


_ROW_URL = re.compile(r"window\.location='([^']+)'")


def season_path(slug: str, season: int) -> str:
    return f"/anime/{slug}/staffel-{season}"


def parse_seasons(markup: str, slug: str) -> list[int]:
    """Season numbers from the season nav; 0 == films. Sorted, deduped."""
    staffel = re.compile(rf"^/anime/{re.escape(slug)}/staffel-(\d+)/?$")
    found = {
        int(m.group(1))
        for a in _soup(markup).select("nav#season-nav a[href]")
        if (m := staffel.match(a["href"]))
    }
    return sorted(found)


def _title(cell) -> str:
    """The site's main (German) episode title, else the original one."""
    for node in cell.find_all(["strong", "span"]):
        text = html.unescape(" ".join(node.get_text().split()))
        if text:
            # Site text ends up on the terminal: keep escape sequences out.
            return "".join(ch for ch in text if ch.isprintable())
    return ""


def parse_episodes(markup: str, slug: str, season: int) -> list[Episode]:
    """Episodes for ``season`` from that season page's episode nav. Deduped."""
    soup = _soup(markup)
    titles = {}
    for row in soup.select("tr.episode-row[onclick]"):
        m = _ROW_URL.search(row["onclick"])
        cell = row.select_one("td.episode-title-cell")
        if m and cell:
            titles[m.group(1)] = _title(cell)
    pat = re.compile(rf"^/anime/{re.escape(slug)}/staffel-{season}/episode-(\d+)/?$")
    seen: set[int] = set()
    episodes: list[Episode] = []
    for a in soup.select("nav#episode-nav a[href]"):
        m = pat.match(a["href"])
        if not m:
            continue
        number = int(m.group(1))
        if number in seen:
            continue
        seen.add(number)
        episodes.append(
            Episode(
                series_slug=slug,
                url=config.BASE_URL + a["href"],
                season=season,
                number=number,
                title=titles.get(a["href"], ""),
            )
        )
    episodes.sort(key=lambda e: e.number)
    return episodes


# shortcut: pages are kept for the whole run, so an episode released while the
# program is open only shows up after a restart; add an expiry if that matters.
_pages: dict[str, str] = {}


def _page(url: str) -> str:
    """Fetch a series/season page once per run; the menus revisit the same pages."""
    if url not in _pages:
        resp = http.get(url)
        if not resp.ok:
            return resp.text
        _pages[url] = resp.text
    return _pages[url]


def list_seasons(series: Series) -> list[int]:
    """Season numbers from the series page (0 == films)."""
    return parse_seasons(_page(series.url), series.slug)


def list_episodes(series: Series, season: int) -> list[Episode]:
    """Return a season's episodes, fetching its page unless already known."""
    # The series page doubles as its first season's page: no second request then.
    root = _pages.get(series.url)
    episodes = parse_episodes(root, series.slug, season) if root else []
    if not episodes:
        url = config.BASE_URL + season_path(series.slug, season)
        episodes = parse_episodes(_page(url), series.slug, season)
    return episodes
