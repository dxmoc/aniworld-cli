"""M17: login with the user's own remember_token cookie (offline, no network)."""

from __future__ import annotations

import base64
import json
import os
import stat
import webbrowser
from urllib.parse import quote

import pytest
import requests

from aniworld_cli import __main__ as main_mod
from aniworld_cli import auth, cli, config, http

TOKEN = "s3cr3t-remember-token-value"
REAL_NEW_SESSION = http.new_session


LOGGED_IN_HTML = '<a href="/account">Account</a><form action="/logout" method="post">Abmelden</form>'
ANON_HTML = '<a href="https://aniworld.to/login">Login</a>'


class FakeSite:
    """Stands in for the fresh session ``check_token`` builds: no network.

    Records the Cookie header each request would carry (prepared by a real
    ``requests.Session``) and answers with ``html`` or raises ``error``.
    """

    def __init__(self):
        self.html = LOGGED_IN_HTML
        self.status = 200
        self.error: Exception | None = None
        self.cookies_sent: list[str] = []

    def new_session(self):
        site = self

        class _Session(requests.Session):
            def get(self, url, **_kwargs):
                prepared = self.prepare_request(requests.Request("GET", url))
                site.cookies_sent.append(prepared.headers.get("Cookie", ""))
                if site.error is not None:
                    raise site.error
                resp = requests.Response()
                resp.status_code = site.status
                resp.url = url
                resp._content = site.html.encode()
                return resp

        return _Session()


@pytest.fixture(autouse=True)
def _isolate(tmp_path, monkeypatch):
    monkeypatch.setenv("ANIWORLD_STATE_DIR", str(tmp_path))
    monkeypatch.delenv("ANIWORLD_TOKEN", raising=False)
    monkeypatch.setenv("DISPLAY", ":0")
    monkeypatch.setattr(webbrowser, "open", lambda _url: True)
    monkeypatch.setattr(http, "_session", None)
    monkeypatch.setattr(http, "_throttle", lambda: None)
    return tmp_path


@pytest.fixture(autouse=True)
def site(monkeypatch):
    fake = FakeSite()
    monkeypatch.setattr(http, "new_session", fake.new_session)
    return fake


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


@pytest.mark.parametrize("reason", ["captcha", "hosters", "no_hosters"])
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
    assert "(token ********************value)" in err
    assert "--login again" in err
    assert TOKEN not in err


@pytest.mark.parametrize("reason", ["hosters", "no_hosters"])
def test_hosters_failure_with_token_has_no_login_hint(reason, capsys):
    auth.save_token(TOKEN)
    cli.open_in_browser("https://aniworld.to/x", reason=reason)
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
    out = capsys.readouterr().out
    assert "Logged out. Deleted token ********************value" in out
    assert TOKEN not in out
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


# --- Verifying the token before saving ------------------------------------------


def _login(monkeypatch, capsys, raw=TOKEN):
    monkeypatch.setattr("getpass.getpass", lambda p="": raw)
    code = main_mod.main(["--login"])
    out = capsys.readouterr()
    return code, out.out + out.err


def test_login_verified_token_is_saved(monkeypatch, capsys, tmp_path):
    code, out = _login(monkeypatch, capsys)
    assert code == 0
    assert "Checking the token with aniworld.to..." in out
    assert f"Logged in. Token ********************value verified and saved to {tmp_path / 'token'}" in out
    assert auth.load_token() == TOKEN
    assert TOKEN not in out


def test_login_rejected_token_is_not_saved(monkeypatch, capsys, site, tmp_path):
    site.html = ANON_HTML
    code, out = _login(monkeypatch, capsys)
    assert code == 1
    assert "aniworld.to rejected token ********************value" in out
    assert '"log out everywhere"' in out and "Nothing saved" in out
    assert "Copy remember_token from your browser again." in out
    assert (
        "If your browser still shows you as logged in, log out there and log in again, "
        "then copy remember_token again." in out
    )
    assert not (tmp_path / "token").exists()
    assert TOKEN not in out


def test_login_rejected_keeps_old_token(monkeypatch, capsys, site):
    auth.save_token("old-good-token")
    site.html = ANON_HTML
    assert _login(monkeypatch, capsys)[0] == 1
    assert auth.saved_token() == "old-good-token"


@pytest.mark.parametrize(
    "setup",
    [
        lambda s: setattr(s, "error", requests.ConnectionError("down")),
        lambda s: setattr(s, "error", requests.Timeout("slow")),
        lambda s: setattr(s, "error", http.Blocked("https://aniworld.to", 403, "Cloudflare")),
        lambda s: setattr(s, "status", 500),
        lambda s: setattr(s, "html", "<html>Turnstile</html>"),
    ],
    ids=["unreachable", "timeout", "blocked", "server-error", "unclear-page"],
)
def test_login_unverifiable_saves_with_warning(monkeypatch, capsys, site, tmp_path, setup):
    setup(site)
    code, out = _login(monkeypatch, capsys)
    assert code == 0
    assert "Could not verify the token with aniworld.to right now" in out
    assert f"Token ********************value saved to {tmp_path / 'token'} anyway." in out
    assert auth.load_token() == TOKEN
    assert TOKEN not in out


def test_check_sends_only_the_entered_token(monkeypatch, site):
    auth.save_token("saved-token-aaaaa")
    monkeypatch.setenv("ANIWORLD_TOKEN", "env-token-bbbbb")
    http.get_session()  # the shared session now carries the env token
    assert auth.check_token(TOKEN) is True
    assert site.cookies_sent == [f"remember_token={TOKEN}"]


def test_check_uses_fresh_session_not_shared(monkeypatch, site):
    monkeypatch.setattr(http, "get_session", lambda: pytest.fail("shared session used"))
    assert auth.check_token(TOKEN) is True


def test_new_session_has_helpers_but_no_cookie():
    """The real session check_token builds: UA and retries, no saved token."""
    auth.save_token(TOKEN)
    s = REAL_NEW_SESSION()
    assert list(s.cookies) == []
    assert s.headers["User-Agent"] == config.USER_AGENT
    assert s.get_adapter("https://aniworld.to").max_retries.total == config.MAX_RETRIES


@pytest.mark.parametrize(
    ("html", "expected"),
    [
        (LOGGED_IN_HTML, True),
        ('<a href="https://aniworld.to/logout">Logout</a>', True),
        (ANON_HTML, False),
        ("<a href='/login?redirect=/'>Login</a>", False),
        ("<html>nothing here</html>", None),
        ('<a href="/login">Login</a> <span>logout</span>', None),
    ],
)
def test_is_logged_in(html, expected):
    assert auth.is_logged_in(html) is expected


# --- Masking ------------------------------------------------------------------


@pytest.mark.parametrize(
    ("token", "shown"),
    [
        ("eyJpdiI6IkFiQyJ9n0%3D", "********************n0%3D"),
        ("x" * 300 + "abcde", "********************abcde"),
        ("abcdef", "********************bcdef"),
        ("abcde", "********************"),
        ("abc", "********************"),
        ("a", "********************"),
        ("", "********************"),
    ],
)
def test_mask_token(token, shown):
    assert auth.mask_token(token) == shown


def _laravel_cookie(mac):
    payload = {"iv": "aXZpdml2aX", "value": "dmFsdWV2YWx1ZQ==", "mac": mac, "tag": ""}
    return quote(base64.b64encode(json.dumps(payload, separators=(",", ":")).encode()).decode(), safe="")


def test_mask_laravel_cookie_shows_mac_tail():
    token = _laravel_cookie("abcdef0123")
    assert token.endswith("IiwidGFnIjoiIn0%3D")  # the tail every Laravel cookie shares
    assert auth.mask_token(token) == "********************f0123"


def test_mask_laravel_cookies_differ():
    a = auth.mask_token(_laravel_cookie("1" * 59 + "aaaaa"))
    b = auth.mask_token(_laravel_cookie("1" * 59 + "bbbbb"))
    assert a != b
    assert a.endswith("aaaaa") and b.endswith("bbbbb")


@pytest.mark.parametrize(
    "mac", ["abcde", "ab", "", None, 12345678], ids=["5-chars", "short", "empty", "null", "number"]
)
def test_mask_laravel_cookie_without_usable_mac(mac):
    """Never more than 5 characters; no usable mac falls back to the token tail."""
    token = _laravel_cookie(mac)
    shown = auth.mask_token(token)
    expected = "********************" if isinstance(mac, str) and mac else "********************" + token[-5:]
    assert shown == expected


@pytest.mark.parametrize(
    "token",
    [
        "not-base64-at-all!!",
        quote(base64.b64encode(b"not json").decode(), safe=""),
        quote(base64.b64encode(b'["a","b"]').decode(), safe=""),
        "%ZZ%E2%82",
        "\u00ff\u00fe-non-ascii-\u00e4\u00f6\u00fc",
    ],
)
def test_mask_non_laravel_falls_back_to_tail(token):
    assert auth.mask_token(token) == "********************" + token[-5:]


def test_full_token_never_printed(monkeypatch, capsys, site):
    """Login (verified, rejected, unverified), the expired hint and logout."""
    long_token = "eyJpdiI6IkFiQyJ9" * 10 + "n0%3D"
    seen = []
    for html in (LOGGED_IN_HTML, ANON_HTML, "<html></html>"):
        site.html = html
        seen.append(_login(monkeypatch, capsys, long_token)[1])
    cli.open_in_browser("https://aniworld.to/x", reason="captcha")
    main_mod.main(["--logout"])
    out = capsys.readouterr()
    seen.append(out.out + out.err)
    text = "".join(seen)
    assert long_token not in text
    assert text.count("********************n0%3D") == 5
    assert long_token[-6:] not in text


# --- After --login, start the CLI after a short countdown (terminal only) ---


@pytest.fixture
def started(monkeypatch):
    """Record cli.run calls with the token a fresh session would send."""
    calls: list[str | None] = []

    def fake_run(_args):
        calls.append(auth.load_token())
        return 0

    monkeypatch.setattr(cli, "run", fake_run)
    return calls


def _tty(monkeypatch, stdin=True, stdout=True):
    monkeypatch.setattr("sys.stdin.isatty", lambda: stdin)
    monkeypatch.setattr("sys.stdout.isatty", lambda: stdout)


def _keys(monkeypatch, *results):
    """Feed _wait_enter results one per second: False (timeout), True (Enter) or an exception."""
    seen: list[float] = []
    queue = list(results)

    def fake_wait(timeout):
        seen.append(timeout)
        result = queue.pop(0) if queue else False
        if isinstance(result, BaseException):
            raise result
        return result

    monkeypatch.setattr(main_mod, "_wait_enter", fake_wait)
    return seen


def test_login_counts_down_then_starts(monkeypatch, capsys, started):
    _tty(monkeypatch)
    seen = _keys(monkeypatch)
    code, out = _login(monkeypatch, capsys)
    assert code == 0
    assert seen == [1.0] * 5
    for left in range(5, 0, -1):
        assert f"\r\33[2KStarting aniworld-cli in {left}... (Enter: start now, Ctrl+C: quit)" in out
    assert started == [TOKEN]


def test_login_enter_starts_at_once(monkeypatch, capsys, started):
    _tty(monkeypatch)
    seen = _keys(monkeypatch, False, True)
    code, out = _login(monkeypatch, capsys)
    assert code == 0
    assert len(seen) == 2
    assert "Starting aniworld-cli in 3" not in out
    assert started == [TOKEN]


def test_login_ctrl_c_quits_cleanly(monkeypatch, capsys, started):
    _tty(monkeypatch)
    _keys(monkeypatch, False, KeyboardInterrupt())
    code, out = _login(monkeypatch, capsys)
    assert code == 0
    assert "Traceback" not in out
    assert started == []
    assert auth.load_token() == TOKEN


def test_login_unverified_also_starts(monkeypatch, capsys, site, started):
    site.error = requests.ConnectionError("down")
    _tty(monkeypatch)
    _keys(monkeypatch, True)
    code, out = _login(monkeypatch, capsys)
    assert code == 0
    assert "saved to" in out and "anyway." in out
    assert started == [TOKEN]


@pytest.mark.parametrize("stdin,stdout", [(False, True), (True, False), (False, False)])
def test_login_without_terminal_does_not_start(monkeypatch, capsys, started, stdin, stdout):
    _tty(monkeypatch, stdin, stdout)
    seen = _keys(monkeypatch)
    code, out = _login(monkeypatch, capsys)
    assert code == 0
    assert seen == [] and started == []
    assert "Starting aniworld-cli" not in out


def test_login_rejected_does_not_start(monkeypatch, capsys, site, started):
    site.html = ANON_HTML
    _tty(monkeypatch)
    seen = _keys(monkeypatch)
    assert _login(monkeypatch, capsys)[0] == 1
    assert seen == [] and started == []


@pytest.mark.skipif(os.name == "nt", reason="POSIX select path")
def test_wait_enter_posix(monkeypatch):
    import select
    import sys

    lines: list[str] = []

    class FakeStdin:
        def readline(self):
            lines.append("typed")
            return "abc\n"

    monkeypatch.setattr(sys, "stdin", FakeStdin())
    monkeypatch.setattr(select, "select", lambda r, w, x, t: (r, [], []))
    assert main_mod._wait_enter(1.0) is True
    assert lines == ["typed"]  # the line is consumed, not left for the search prompt

    clock = iter([0.0, 0.5, 2.0])
    monkeypatch.setattr("time.monotonic", lambda: next(clock))
    monkeypatch.setattr(select, "select", lambda r, w, x, t: ([], [], []))
    assert main_mod._wait_enter(1.0) is False


# --- An interactive start without a token runs the login first --------------

INTRO = "aniworld-cli needs your aniworld.to login once (it avoids the captcha)."
REQUIRED = "A login token is required. Run aniworld-cli --login to log in."


def _start(monkeypatch, capsys, getpass, argv=()):
    prompts: list[str] = []

    def fake_getpass(prompt=""):
        prompts.append(prompt)
        return getpass() if callable(getpass) else getpass

    monkeypatch.setattr("getpass.getpass", fake_getpass)
    code = main_mod.main(list(argv))
    out = capsys.readouterr()
    return code, out.out, out.err, prompts


def test_first_start_logs_in_then_searches(monkeypatch, capsys, started, tmp_path):
    _tty(monkeypatch)
    seen = _keys(monkeypatch)
    code, out, _err, prompts = _start(monkeypatch, capsys, TOKEN)
    assert code == 0
    assert out.startswith(INTRO + "\n")
    assert "Logged-in users get no captcha" in out
    assert "verified and saved to" in out
    assert len(prompts) == 1
    assert seen == []  # no countdown: straight into the normal start
    assert started == [TOKEN]


def test_first_start_unverified_token_also_starts(monkeypatch, capsys, site, started):
    site.error = requests.ConnectionError("down")
    _tty(monkeypatch)
    seen = _keys(monkeypatch)
    code, out, _err, _prompts = _start(monkeypatch, capsys, TOKEN)
    assert code == 0
    assert "anyway." in out
    assert seen == [] and started == [TOKEN]


@pytest.mark.parametrize("source", ["file", "env"])
def test_start_with_token_does_not_ask(monkeypatch, capsys, started, source):
    if source == "file":
        auth.save_token("saved-token-aaaaa")
    else:
        monkeypatch.setenv("ANIWORLD_TOKEN", "env-token-bbbbb")
    _tty(monkeypatch)
    code, out, _err, prompts = _start(monkeypatch, capsys, lambda: pytest.fail("asked"))
    assert code == 0
    assert prompts == [] and INTRO not in out
    assert len(started) == 1


@pytest.mark.parametrize("case", ["empty", "spaces", "rejected", "ctrl-c", "eof"])
def test_first_start_without_token_exits_1(monkeypatch, capsys, site, started, tmp_path, case):
    raw = {"empty": "", "spaces": "a b", "rejected": TOKEN}.get(case)
    if case == "rejected":
        site.html = ANON_HTML

    def answer():
        if case == "ctrl-c":
            raise KeyboardInterrupt
        if case == "eof":
            raise EOFError
        return raw

    _tty(monkeypatch)
    code, out, err, _prompts = _start(monkeypatch, capsys, answer)
    assert code == 1
    assert out.startswith(INTRO)
    assert REQUIRED in err
    assert started == []
    assert not (tmp_path / "token").exists()


@pytest.mark.parametrize("stdin,stdout", [(False, True), (True, False), (False, False)])
def test_start_without_terminal_is_not_blocked(monkeypatch, capsys, started, stdin, stdout):
    _tty(monkeypatch, stdin, stdout)
    code, out, err, prompts = _start(monkeypatch, capsys, lambda: pytest.fail("asked"))
    assert code == 0
    assert prompts == [] and INTRO not in out and REQUIRED not in err
    assert started == [None]


def test_logout_and_version_not_blocked(monkeypatch, capsys, started):
    _tty(monkeypatch)
    code, out, _err, prompts = _start(monkeypatch, capsys, lambda: pytest.fail("asked"), ["--logout"])
    assert code == 0 and "No saved token found." in out
    for flag in ("--version", "--help"):
        with pytest.raises(SystemExit) as exc:
            main_mod.main([flag])
        assert exc.value.code == 0
    assert prompts == [] and started == []
    assert INTRO not in capsys.readouterr().out


def test_login_flag_keeps_countdown(monkeypatch, capsys, started):
    _tty(monkeypatch)
    seen = _keys(monkeypatch)
    code, out, _err, _prompts = _start(monkeypatch, capsys, TOKEN, ["--login"])
    assert code == 0
    assert INTRO not in out
    assert seen == [1.0] * 5 and started == [TOKEN]
