"""M16: a captcha-gated episode is handed to the user's browser.

Since the 2026-12 redesign the site's ``/r`` hoster link only resolves after a
Cloudflare Turnstile check in a real browser. The captcha is not automated:
the episode page is opened in the default browser (or its URL printed when no
browser is usable), and auto mode stops after the first hand-off.

Offline: ``webbrowser`` and the resolver are stubbed, no network.
"""

from __future__ import annotations

import argparse
import os
import webbrowser

import pytest

from aniworld_cli import cli, http
from aniworld_cli import episode as episode_mod
from aniworld_cli import resolve as resolve_mod
from aniworld_cli.models import Episode, Series

URL = "https://aniworld.to/anime/stream/t/staffel-1/episode-{}"


def _episodes(count: int) -> list[Episode]:
    return [Episode("t", URL.format(n), 1, n) for n in range(1, count + 1)]


@pytest.fixture
def gated(monkeypatch):
    """Every episode has hosters, and resolving them hits the captcha gate."""
    monkeypatch.setattr(episode_mod, "list_hosters", lambda _ep: ["hoster"])
    monkeypatch.setattr(cli, "_choose_language", lambda *_a: None)

    def raise_captcha(*_a, **_kw):
        raise http.CaptchaRequired("https://aniworld.to/r?t=x")

    monkeypatch.setattr(resolve_mod, "resolve_stream", raise_captcha)


@pytest.fixture(autouse=True)
def display(monkeypatch):
    """Pretend a graphical session exists unless a test removes it."""
    monkeypatch.setenv("DISPLAY", ":0")


@pytest.fixture
def opened(monkeypatch):
    urls: list[str] = []
    monkeypatch.setattr(webbrowser, "open", lambda url: urls.append(url) or True)
    return urls


def _args(**kw) -> argparse.Namespace:
    base = dict(debug=False, auto=False, no_menu=True, player=None, mpv_args=None)
    base.update(kw)
    return argparse.Namespace(**base)


def test_captcha_opens_episode_page_in_browser(gated, opened, capsys):
    rc, _lang = cli.resolve_and_play(_episodes(2)[1], _args())
    assert rc == 1
    assert opened == [URL.format(2)]
    err = capsys.readouterr().err
    assert "Opened the episode in your browser: " + URL.format(2) in err


def test_headless_only_prints_url(gated, monkeypatch, capsys):
    monkeypatch.setattr(webbrowser, "open", lambda _url: False)
    rc, _lang = cli.resolve_and_play(_episodes(1)[0], _args())
    assert rc == 1
    err = capsys.readouterr().err
    assert "Watch the episode in a browser: " + URL.format(1) in err
    assert "Opened" not in err


def test_browser_error_falls_back_to_printing(gated, monkeypatch, capsys):
    def boom(_url):
        raise webbrowser.Error("no runnable browser")

    monkeypatch.setattr(webbrowser, "open", boom)
    cli.resolve_and_play(_episodes(1)[0], _args())
    assert "Watch the episode in a browser: " + URL.format(1) in capsys.readouterr().err


def test_auto_mode_opens_browser_once_and_stops(gated, opened, monkeypatch):
    recorded = []
    monkeypatch.setattr("aniworld_cli.state.record", lambda *a: recorded.append(a))
    args = _args(auto=True, no_menu=False)
    assert cli._playback_loop(Series("T", "t", "/t"), (1, _episodes(3), 0), args) == 1
    assert opened == [URL.format(1)]
    assert recorded == []


def test_linux_without_display_skips_browser(gated, opened, monkeypatch, capsys):
    monkeypatch.setattr(cli.sys, "platform", "linux")
    monkeypatch.delenv("DISPLAY", raising=False)
    monkeypatch.delenv("WAYLAND_DISPLAY", raising=False)
    cli.resolve_and_play(_episodes(1)[0], _args())
    assert opened == []
    assert "Watch the episode in a browser: " + URL.format(1) in capsys.readouterr().err


def test_linux_wayland_counts_as_display(gated, opened, monkeypatch):
    monkeypatch.setattr(cli.sys, "platform", "linux")
    monkeypatch.delenv("DISPLAY", raising=False)
    monkeypatch.setenv("WAYLAND_DISPLAY", "wayland-0")
    cli.resolve_and_play(_episodes(1)[0], _args())
    assert opened == [URL.format(1)]


@pytest.fixture
def all_failed(monkeypatch):
    """Every episode has hosters, but none of them yields a playable stream."""
    monkeypatch.setattr(episode_mod, "list_hosters", lambda _ep: ["hoster"])
    monkeypatch.setattr(cli, "_choose_language", lambda *_a: None)
    monkeypatch.setattr(resolve_mod, "resolve_stream", lambda *_a, **_kw: (None, None))


def test_all_hosters_failed_opens_episode_page(all_failed, opened, capsys):
    rc, _lang = cli.resolve_and_play(_episodes(2)[1], _args())
    assert rc == 1
    assert opened == [URL.format(2)]
    err = capsys.readouterr().err
    assert "All hosters failed to return a playable stream." in err
    assert "Opened the episode in your browser: " + URL.format(2) in err
    assert "captcha" not in err


def test_all_hosters_failed_headless_only_prints_url(all_failed, opened, monkeypatch, capsys):
    monkeypatch.setattr(cli.sys, "platform", "linux")
    monkeypatch.delenv("DISPLAY", raising=False)
    monkeypatch.delenv("WAYLAND_DISPLAY", raising=False)
    rc, _lang = cli.resolve_and_play(_episodes(1)[0], _args())
    assert rc == 1
    assert opened == []
    err = capsys.readouterr().err
    assert "Watch the episode in a browser: " + URL.format(1) in err
    assert "Opened" not in err


def test_all_hosters_failed_auto_mode_opens_once(all_failed, opened, monkeypatch):
    recorded = []
    monkeypatch.setattr("aniworld_cli.state.record", lambda *a: recorded.append(a))
    args = _args(auto=True, no_menu=False)
    assert cli._playback_loop(Series("T", "t", "/t"), (1, _episodes(3), 0), args) == 1
    assert opened == [URL.format(1)]
    assert recorded == []


@pytest.fixture
def no_hosters(monkeypatch):
    """Every episode has no matching hoster at all (e.g. none for the language)."""
    monkeypatch.setattr(episode_mod, "list_hosters", lambda _ep: [])


def test_no_hosters_opens_episode_page(no_hosters, opened, capsys):
    rc, _lang = cli.resolve_and_play(_episodes(2)[1], _args())
    assert rc == 1
    assert opened == [URL.format(2)]
    err = capsys.readouterr().err
    assert "No matching hosters found!" in err
    assert "Opened the episode in your browser: " + URL.format(2) in err
    assert "captcha" not in err


def test_no_hosters_headless_only_prints_url(no_hosters, opened, monkeypatch, capsys):
    monkeypatch.setattr(cli.sys, "platform", "linux")
    monkeypatch.delenv("DISPLAY", raising=False)
    monkeypatch.delenv("WAYLAND_DISPLAY", raising=False)
    rc, _lang = cli.resolve_and_play(_episodes(1)[0], _args())
    assert rc == 1
    assert opened == []
    err = capsys.readouterr().err
    assert "Watch the episode in a browser: " + URL.format(1) in err
    assert "Opened" not in err


def test_no_hosters_auto_mode_opens_once(no_hosters, opened, monkeypatch):
    recorded = []
    monkeypatch.setattr("aniworld_cli.state.record", lambda *a: recorded.append(a))
    args = _args(auto=True, no_menu=False)
    assert cli._playback_loop(Series("T", "t", "/t"), (1, _episodes(3), 0), args) == 1
    assert opened == [URL.format(1)]
    assert recorded == []


@pytest.fixture
def menu(monkeypatch):
    """Fake fzf for the post-playback menu: records each header, then picks by label."""
    headers: list[str] = []
    picks = iter(["next", "quit"])

    def fake_fzf(lines, header="", **_kw):
        headers.append(header)
        label = next(picks)
        return next(line for line in lines if line.split("\t", 1)[1].startswith(label))

    monkeypatch.setattr(cli, "iterfzf", fake_fzf)
    monkeypatch.setattr("aniworld_cli.state.record", lambda *_a: None)
    return headers


def test_menu_header_shows_captcha_reason(gated, opened, menu):
    cli._playback_loop(Series("T", "t", "/t"), (1, _episodes(3), 0), _args(no_menu=False))
    assert "Opened the episode in your browser: " + URL.format(1) in menu[0].replace("\n", " ")
    assert "Cloudflare captcha" in menu[0]


def test_menu_header_shows_hosters_reason(all_failed, opened, menu):
    cli._playback_loop(Series("T", "t", "/t"), (1, _episodes(3), 0), _args(no_menu=False))
    assert "All hosters failed to return a playable stream." in menu[0].replace("\n", " ")


def test_menu_header_shows_no_hosters_reason(no_hosters, opened, menu):
    cli._playback_loop(Series("T", "t", "/t"), (1, _episodes(3), 0), _args(no_menu=False))
    header = menu[0].replace("\n", " ")
    assert "No matching hosters found!" in header
    assert "Opened the episode in your browser: " + URL.format(1) in header


def test_menu_header_only_for_the_failed_episode(opened, menu, monkeypatch):
    # Episode 1 fails (no stream), episode 2 plays: only the first menu has a header.
    streams = iter([None, object()])
    monkeypatch.setattr(episode_mod, "list_hosters", lambda _ep: ["hoster"])
    monkeypatch.setattr(cli, "_choose_language", lambda *_a: None)
    monkeypatch.setattr(resolve_mod, "resolve_stream", lambda *_a, **_kw: (next(streams), None))
    monkeypatch.setattr(cli, "play_stream", lambda *_a: 0)
    cli._playback_loop(Series("T", "t", "/t"), (1, _episodes(3), 0), _args(no_menu=False))
    assert "All hosters failed" in menu[0]
    assert menu[1] == ""


def test_menu_header_wraps_to_terminal_width(monkeypatch):
    monkeypatch.setattr(cli.shutil, "get_terminal_size", lambda: os.terminal_size((40, 24)))
    url = "https://aniworld.to/anime/stream/some-very-long-series-name/staffel-1/episode-1"
    header = cli._menu_header(["Watch the episode in a browser: " + url])
    assert header.split("\n") == ["Watch the episode in a browser:", url]
