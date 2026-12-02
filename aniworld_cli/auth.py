"""Optional login: the user's own aniworld.to ``remember_token`` cookie.

The site skips its Turnstile captcha on ``/r`` hoster links for logged-in
users. The user copies the Laravel remember-me cookie from their own browser
session (``aniworld-cli --login``); it is stored next to the watch state in a
file named ``token`` (mode 0600 on POSIX) and sent as a cookie to the site
only. ``ANIWORLD_TOKEN`` overrides the file. The token is never printed.
"""

from __future__ import annotations

import os
import re
from pathlib import Path

from . import state

COOKIE_NAME = "remember_token"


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


def token_file() -> Path:
    return state._state_dir() / "token"


def load_token() -> str | None:
    """Return the token from ``ANIWORLD_TOKEN`` or the token file, or None."""
    env = normalize_token(os.environ.get("ANIWORLD_TOKEN", ""))
    if env:
        return env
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
