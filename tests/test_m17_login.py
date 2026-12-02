"""M17: login with the user's own remember_token cookie (offline, no network)."""

from __future__ import annotations

import os
import stat
import webbrowser

import pytest
import requests

from aniworld_cli import __main__ as main_mod
from aniworld_cli import auth, cli, config, http

TOKEN = "s3cr3t-remember-token-value"


@pytest.fixture(autouse=True)
def _isolate(tmp_path, monkeypatch):
    monkeypatch.setenv("ANIWORLD_STATE_DIR", str(tmp_path))
    monkeypatch.delenv("ANIWORLD_TOKEN", raising=False)
    monkeypatch.setenv("DISPLAY", ":0")
    monkeypatch.setattr(webbrowser, "open", lambda _url: True)
    monkeypatch.setattr(http, "_session", None)
    return tmp_path


def test_save_load_delete(tmp_path):
    assert auth.load_token() is None
    path = auth.save_token(TOKEN + "\n")
    assert path == tmp_path / "token"
    assert auth.load_token() == TOKEN
    assert auth.delete_token() is True
    assert auth.load_token() is None
    assert auth.delete_token() is False


@pytest.mark.skipif(os.name != "posix", reason="POSIX file modes")
def test_token_file_is_0600(tmp_path):
    (tmp_path / "token").write_text("old")
    os.chmod(tmp_path / "token", 0o644)
    auth.save_token(TOKEN)
    assert stat.S_IMODE(os.stat(tmp_path / "token").st_mode) == 0o600


def test_env_var_wins(monkeypatch):
    auth.save_token("from-file")
    monkeypatch.setenv("ANIWORLD_TOKEN", "from-env")
    assert auth.load_token() == "from-env"


def _cookies(session):
    return [(c.name, c.value, c.domain) for c in session.cookies]


def test_session_sends_cookie_to_site_host():
    auth.save_token(TOKEN)
    assert _cookies(http.get_session()) == [("remember_token", TOKEN, "aniworld.to")]


def test_session_respects_base_url_host(monkeypatch):
    monkeypatch.setattr(config, "BASE_URL", "https://mirror.example.org:8443")
    monkeypatch.setenv("ANIWORLD_TOKEN", TOKEN)
    assert _cookies(http.get_session()) == [("remember_token", TOKEN, "mirror.example.org")]


def test_session_without_token_has_no_cookie():
    assert _cookies(http.get_session()) == []


def test_cookie_not_sent_to_other_hosts():
    auth.save_token(TOKEN)
    s = http.get_session()
    site = s.prepare_request(requests.Request("GET", "https://aniworld.to/r?t=1"))
    other = s.prepare_request(requests.Request("GET", "https://voe.sx/e/x"))
    assert "remember_token=" in site.headers.get("Cookie", "")
    assert "Cookie" not in other.headers


@pytest.mark.parametrize("reason", ["captcha", "hosters"])
def test_hint_without_token(reason, capsys):
    cli.open_in_browser("https://aniworld.to/x", reason=reason)
    err = capsys.readouterr().err
    assert "Log in to avoid this: aniworld-cli --login" in err
    assert "expired" not in err


def test_expired_hint_with_token(capsys):
    auth.save_token(TOKEN)
    cli.open_in_browser("https://aniworld.to/x", reason="captcha")
    err = capsys.readouterr().err
    assert "token has probably expired" in err
    assert "--login again" in err
    assert TOKEN not in err


def test_hosters_failure_with_token_has_no_login_hint(capsys):
    auth.save_token(TOKEN)
    cli.open_in_browser("https://aniworld.to/x", reason="hosters")
    err = capsys.readouterr().err
    assert "--login" not in err


def test_login_reads_with_getpass_and_saves(monkeypatch, capsys, tmp_path):
    prompts: list[str] = []
    monkeypatch.setattr("getpass.getpass", lambda p="": prompts.append(p) or TOKEN)
    assert main_mod.main(["--login"]) == 0
    out = capsys.readouterr()
    assert "remember_token" in out.out and "F12" in out.out
    assert prompts and "hidden" in prompts[0]
    assert TOKEN not in out.out + out.err
    assert auth.load_token() == TOKEN
    assert (tmp_path / "token").exists()


def test_login_empty_input_saves_nothing(monkeypatch, tmp_path):
    monkeypatch.setattr("getpass.getpass", lambda p="": "  ")
    assert main_mod.main(["--login"]) == 1
    assert not (tmp_path / "token").exists()


def test_logout(capsys, tmp_path):
    auth.save_token(TOKEN)
    assert main_mod.main(["--logout"]) == 0
    assert "Logged out" in capsys.readouterr().out
    assert not (tmp_path / "token").exists()
    assert main_mod.main(["--logout"]) == 0
    assert "No saved token" in capsys.readouterr().out


def test_token_not_in_debug_output(monkeypatch, capsys):
    """A --debug run that fails unexpectedly re-raises; the token stays out of it."""
    monkeypatch.setenv("ANIWORLD_TOKEN", TOKEN)

    def run(_args):
        http.get_session()
        raise http.CaptchaRequired("https://aniworld.to/r?t=x")

    monkeypatch.setattr(cli, "run", run)
    assert main_mod.main(["--debug", "frieren"]) == 1
    out = capsys.readouterr()
    assert TOKEN not in out.out + out.err
    assert "token has probably expired" in out.err
