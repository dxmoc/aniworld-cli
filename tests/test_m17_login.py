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


# --- Token normalization -----------------------------------------------------

ENC = "eyJpdiI6IkFiQyJ9%3D%3D"


@pytest.mark.parametrize(
    "raw",
    [
        ENC,
        f"  {ENC}\n",
        f"{ENC}\r\n",
        f'"{ENC}"',
        f"'{ENC}'",
        f"remember_token={ENC}",
        f"remember_token: {ENC}",
        f"Remember_Token={ENC}",
        f"remember_token={ENC}; path=/; secure; HttpOnly",
        f'remember_token="{ENC}";',
        f"{ENC};",
        f'"remember_token={ENC}"',
        f"eyJpdiI6\nIkFiQyJ9%3D%3D",
    ],
)
def test_normalize_token_shapes(raw):
    assert auth.normalize_token(raw) == ENC


def test_normalize_keeps_percent_escapes():
    assert auth.normalize_token("a%3Db%7C%2F") == "a%3Db%7C%2F"


@pytest.mark.parametrize(
    ("raw", "problem"),
    [
        ("", "login_empty"),
        ("   ", "login_empty"),
        ('""', "login_empty"),
        ("remember_token=", "login_empty"),
        (";foo", "login_empty"),
        ("remember_token aniworld.to / 2027", "login_invalid"),
        ("abc def", "login_invalid"),
        ("abc\tdef", "login_invalid"),
    ],
)
def test_validate_rejects(raw, problem):
    assert auth.validate_token(auth.normalize_token(raw)) == problem


def test_validate_accepts():
    assert auth.validate_token(ENC) is None


def test_login_saves_normalized(monkeypatch, tmp_path):
    monkeypatch.setattr("getpass.getpass", lambda p="": f'  remember_token="{ENC}"; path=/\n')
    assert main_mod.main(["--login"]) == 0
    assert (tmp_path / "token").read_text(encoding="utf-8") == ENC
    assert auth.load_token() == ENC


def test_login_rejects_spaces(monkeypatch, capsys, tmp_path):
    monkeypatch.setattr("getpass.getpass", lambda p="": "remember_token\tabc def\taniworld.to")
    assert main_mod.main(["--login"]) == 1
    assert "contains spaces" in capsys.readouterr().out
    assert not (tmp_path / "token").exists()


def test_login_save_failure_is_reported(monkeypatch, capsys, tmp_path):
    blocker = tmp_path / "file"
    blocker.write_text("x")
    monkeypatch.setenv("ANIWORLD_STATE_DIR", str(blocker / "sub"))
    monkeypatch.setattr("getpass.getpass", lambda p="": ENC)
    assert main_mod.main(["--login"]) == 1
    out = capsys.readouterr().out
    assert "Could not save the token" in out
    assert ENC not in out


def test_env_token_is_normalized(monkeypatch):
    monkeypatch.setenv("ANIWORLD_TOKEN", f"remember_token={ENC};")
    assert auth.load_token() == ENC


def test_login_text_mentions_german_names_and_readme(monkeypatch, capsys):
    monkeypatch.setattr("getpass.getpass", lambda p="": "")
    main_mod.main(["--login"])
    out = capsys.readouterr().out
    assert "Application (Anwendung)" in out
    assert "Storage (Web-Speicher)" in out
    assert "Value (Wert)" in out
    assert "#log-in-fixes-the-captcha" in out


# --- Where the token is stored ------------------------------------------------


@pytest.fixture
def platform_env(monkeypatch, tmp_path):
    """Clear the env vars _state_dir reads and fake the home directory."""
    from aniworld_cli import state

    home = tmp_path / "home"
    for var in ("ANIWORLD_STATE_DIR", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "APPDATA"):
        monkeypatch.delenv(var, raising=False)
    monkeypatch.setenv("HOME", str(home))
    monkeypatch.setenv("USERPROFILE", str(home))

    def use(platform):
        monkeypatch.setattr(state.sys, "platform", platform)

    return home, use


def _token_path():
    return auth.token_file()


def test_path_linux_default(platform_env):
    home, use = platform_env
    use("linux")
    assert _token_path() == home / ".config" / "aniworld-cli" / "token"


def test_path_linux_xdg_config_home(platform_env, monkeypatch, tmp_path):
    _home, use = platform_env
    use("linux")
    monkeypatch.setenv("XDG_CONFIG_HOME", str(tmp_path / "cfg"))
    # Data/state dirs (install.sh puts its venv under XDG_DATA_HOME) are not used.
    monkeypatch.setenv("XDG_DATA_HOME", str(tmp_path / "data"))
    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path / "state"))
    assert _token_path() == tmp_path / "cfg" / "aniworld-cli" / "token"


@pytest.mark.parametrize("value", ["", "relative/cfg"])
def test_path_linux_ignores_empty_or_relative_xdg(platform_env, monkeypatch, value):
    home, use = platform_env
    use("linux")
    monkeypatch.setenv("XDG_CONFIG_HOME", value)
    assert _token_path() == home / ".config" / "aniworld-cli" / "token"


def test_path_macos(platform_env):
    home, use = platform_env
    use("darwin")
    assert _token_path() == home / ".config" / "aniworld-cli" / "token"


def test_path_windows_appdata(platform_env, monkeypatch, tmp_path):
    _home, use = platform_env
    use("win32")
    monkeypatch.setenv("APPDATA", str(tmp_path / "Roaming"))
    assert _token_path() == tmp_path / "Roaming" / "aniworld-cli" / "token"


def test_path_windows_without_appdata(platform_env):
    home, use = platform_env
    use("win32")
    assert _token_path() == home / "aniworld-cli" / "token"


@pytest.mark.parametrize("platform", ["linux", "darwin", "win32"])
def test_path_override(platform_env, monkeypatch, tmp_path, platform):
    _home, use = platform_env
    use(platform)
    monkeypatch.setenv("APPDATA", str(tmp_path / "Roaming"))
    monkeypatch.setenv("XDG_CONFIG_HOME", str(tmp_path / "cfg"))
    monkeypatch.setenv("ANIWORLD_STATE_DIR", str(tmp_path / "custom"))
    assert _token_path() == tmp_path / "custom" / "token"


def test_path_override_expands_tilde(platform_env, monkeypatch):
    home, use = platform_env
    use("linux")
    monkeypatch.setenv("ANIWORLD_STATE_DIR", "~/aw")
    assert _token_path() == home / "aw" / "token"


@pytest.mark.parametrize(
    "prefix",
    ["/nix/store/abc-python3-3.13-env", "/home/u/.local/pipx/venvs/aniworld-cli"],
)
def test_path_independent_of_install_prefix(platform_env, monkeypatch, prefix):
    """Nix and pipx installs: the token goes to the user dir, never the install prefix."""
    home, use = platform_env
    use("linux")
    monkeypatch.setattr("sys.prefix", prefix)
    monkeypatch.setattr("sys.exec_prefix", prefix)
    path = _token_path()
    assert path == home / ".config" / "aniworld-cli" / "token"
    assert not str(path).startswith(prefix)
    assert not str(path).startswith(os.path.dirname(auth.__file__))


def test_save_and_load_in_default_location(platform_env):
    home, use = platform_env
    use("linux")
    path = auth.save_token(f"remember_token={TOKEN}")
    assert path.is_relative_to(home)
    assert path.read_text(encoding="utf-8") == TOKEN
    assert auth.load_token() == TOKEN
