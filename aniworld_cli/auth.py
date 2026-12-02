"""Optional login: the user's own aniworld.to ``remember_token`` cookie.

The site skips its Turnstile captcha on ``/r`` hoster links for logged-in
users. The user copies the Laravel remember-me cookie from their own browser
session (``aniworld-cli --login``); it is stored next to the watch state in a
file named ``token`` (mode 0600 on POSIX) and sent as a cookie to the site
only. ``ANIWORLD_TOKEN`` overrides the file. The token is never printed in full:
messages show it masked by :func:`mask_token`.
"""

from __future__ import annotations

import base64
import binascii
import json
import os
import re
from pathlib import Path
from urllib.parse import unquote, urlparse

import requests

from . import config, http, state

COOKIE_NAME = "remember_token"

# Shown token: a fixed run of asterisks, then at most the last 5 characters.
_MASK = "*" * 20
_SHOWN_CHARS = 5

# Logged-in pages link (or post) to /logout; anonymous ones link to /login and
# never mention logout.
_LOGOUT_LINK = re.compile(r"/logout\b", re.IGNORECASE)
_LOGIN_LINK = re.compile(r"""href\s*=\s*["'][^"']*/login\b""", re.IGNORECASE)


_PREFIX = re.compile(r"^remember_token\s*[=:]\s*", re.IGNORECASE)


def _strip_quotes(value: str) -> str:
    value = value.strip()
    if len(value) >= 2 and value[0] == value[-1] and value[0] in "\"'":
        value = value[1:-1].strip()
    return value


def normalize_token(raw: str) -> str:
    """Clean up a pasted token: the shapes browsers and users copy it in.

    Drops line breaks and surrounding whitespace, surrounding quotes, a leading
    ``remember_token=`` or ``remember_token:``, and anything after a ``;``.
    Percent escapes like ``%3D`` are kept: the site expects the value exactly as
    the browser shows it.
    """
    value = _strip_quotes(raw.replace("\r", "").replace("\n", ""))
    value = _PREFIX.sub("", value)
    value = value.split(";", 1)[0]
    return _strip_quotes(value)


def validate_token(token: str) -> str | None:
    """Return an i18n key describing why ``token`` is unusable, or None."""
    if not token:
        return "login_empty"
    if any(ch.isspace() for ch in token):
        return "login_invalid"
    return None


def _laravel_mac(token: str) -> str | None:
    """The ``mac`` field of a Laravel encrypted cookie, or None if not one.

    Every Laravel cookie ends in the same characters (the base64 of
    ``"tag":""}``), so its tail cannot tell tokens apart; the per-token HMAC can.
    """
    try:
        payload = json.loads(base64.b64decode(unquote(token), validate=True))
    except (ValueError, binascii.Error):  # includes JSON and Unicode errors
        return None
    mac = payload.get("mac") if isinstance(payload, dict) else None
    return mac if isinstance(mac, str) else None


def mask_token(token: str) -> str:
    """Show at most 5 characters: the tail of a Laravel cookie's ``mac``, else of
    the token itself. Anything 5 characters or shorter is not shown at all."""
    shown = _laravel_mac(token) or token
    if len(shown) <= _SHOWN_CHARS:
        return _MASK
    return _MASK + shown[-_SHOWN_CHARS:]


def is_logged_in(html: str) -> bool | None:
    """True for a logged-in page, False for an anonymous one, None if unclear."""
    if _LOGOUT_LINK.search(html):
        return True
    if _LOGIN_LINK.search(html) and "logout" not in html.lower():
        return False
    return None


def check_token(token: str) -> bool | None:
    """Ask the site whether ``token`` logs in.

    Fetches the home page with a fresh session that carries only ``token``, so a
    saved token or ``ANIWORLD_TOKEN`` cannot make a bad one look valid. Returns
    True (logged in), False (rejected) or None (site unreachable, blocked, or an
    unexpected page: could not tell).
    """
    session = http.new_session()
    host = urlparse(config.BASE_URL).hostname
    if host:
        session.cookies.set(COOKIE_NAME, token, domain=host, path="/")
    try:
        resp = http.get(config.BASE_URL, session=session)
    except (requests.RequestException, http.Blocked):
        return None
    finally:
        session.close()
    if resp.status_code != 200:
        return None
    return is_logged_in(resp.text)


def token_file() -> Path:
    return state._state_dir() / "token"


def load_token() -> str | None:
    """Return the token from ``ANIWORLD_TOKEN`` or the token file, or None."""
    env = normalize_token(os.environ.get("ANIWORLD_TOKEN", ""))
    if env:
        return env
    return saved_token()


def saved_token() -> str | None:
    """Return the token from the token file only, or None."""
    try:
        token = normalize_token(token_file().read_text(encoding="utf-8"))
    except OSError:
        return None
    return token or None


def save_token(token: str) -> Path:
    """Write ``token`` to the token file, readable by the owner only.

    On Windows the mode is ignored; the file inherits the ACL of %APPDATA%,
    which is user-only by default.
    """
    path = token_file()
    path.parent.mkdir(parents=True, exist_ok=True)
    # Create with 0600 from the start so the token is never world-readable.
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(fd, "w", encoding="utf-8") as fh:
        fh.write(normalize_token(token))
    if os.name == "posix":
        os.chmod(path, 0o600)  # an existing file keeps its old mode otherwise
    return path


def delete_token() -> bool:
    """Remove the token file; return whether one existed."""
    try:
        token_file().unlink()
    except FileNotFoundError:
        return False
    return True
