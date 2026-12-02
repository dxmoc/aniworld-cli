"""Optional login: the user's own aniworld.to ``remember_token`` cookie.

The site skips its Turnstile captcha on ``/r`` hoster links for logged-in
users. The user copies the Laravel remember-me cookie from their own browser
session (``aniworld-cli --login``); it is stored next to the watch state in a
file named ``token`` (mode 0600 on POSIX) and sent as a cookie to the site
only. ``ANIWORLD_TOKEN`` overrides the file. The token is never printed.
"""

from __future__ import annotations

import os
from pathlib import Path

from . import state

COOKIE_NAME = "remember_token"


def token_file() -> Path:
    return state._state_dir() / "token"


def load_token() -> str | None:
    """Return the token from ``ANIWORLD_TOKEN`` or the token file, or None."""
    env = os.environ.get("ANIWORLD_TOKEN", "").strip()
    if env:
        return env
    try:
        token = token_file().read_text(encoding="utf-8").strip()
    except OSError:
        return None
    return token or None


def save_token(token: str) -> Path:
    """Write ``token`` to the token file, readable by the owner only."""
    path = token_file()
    path.parent.mkdir(parents=True, exist_ok=True)
    # Create with 0600 from the start so the token is never world-readable.
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(fd, "w", encoding="utf-8") as fh:
        fh.write(token.strip())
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
