"""M2 search parser tests — offline against a saved fixture (no network)."""

from __future__ import annotations

from pathlib import Path

from aniworld_cli import config
from aniworld_cli.search import parse

FIXTURE = Path(__file__).parent / "fixtures" / "search_naruto.html"


def _markup():
    return FIXTURE.read_text(encoding="utf-8")


def _card(slug: str, title: str) -> str:
    return (
        f'<div class="card cover-card"><a href="/anime/{slug}" class="show-cover"></a>'
        f'<h6 class="show-title">{title}</h6></div>'
    )


def test_parse_keeps_only_series_roots():
    series = parse(_markup())
    assert series, "expected at least one series"
    for s in series:
        assert s.url == f"{config.BASE_URL}/anime/{s.slug}"


def test_parse_dedupes_and_reads_titles():
    series = parse(_markup())
    slugs = [s.slug for s in series]
    assert len(slugs) == len(set(slugs)), "slugs must be unique"
    assert next(s for s in series if s.slug == "naruto").title == "Naruto"


def test_parse_decodes_entities_in_title():
    series = parse(_markup())
    spinoff = next(s for s in series if s.slug == "naruto-spin-off-rock-lee-his-ninja-pals")
    assert spinoff.title == "Naruto Spin-Off: Rock Lee & His Ninja Pals"


def test_parse_handles_garbage():
    assert parse("") == []
    assert parse('<a href="/anime/x" class="show-cover"></a>') == []  # outside a card
    assert parse(_card("x/staffel-1", "x")) == []


def test_parse_moves_title_matches_first_keeping_site_order():
    markup = "".join(
        _card(slug, title)
        for slug, title in [
            ("toradora", "Toradora!"),
            ("frieren", "Frieren: Beyond"),
            ("berghof", "Die Kinder vom Berghof"),
            ("frieren-2", "Frieren 2"),
        ]
    )
    assert [s.slug for s in parse(markup, "frieren")] == [
        "frieren", "frieren-2", "toradora", "berghof"
    ]
    assert [s.slug for s in parse(markup)][0] == "toradora"
