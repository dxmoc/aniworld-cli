"""Tell the user when a newer release is out on GitHub, and run the update.

Asks the GitHub API on every start, in a background thread that startup waits
for at most TIMEOUT seconds. The last answer is cached next to the watch state
and used when GitHub is slow, unreachable or rate-limited. Any failure is
silent: an update hint is never worth breaking a start for.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import threading
import time
from pathlib import Path

import requests

from . import __version__, i18n
from .state import _state_dir

RAW_URL = "https://raw.githubusercontent.com/dxmoc/aniworld-cli/main"
LATEST_URL = "https://api.github.com/repos/dxmoc/aniworld-cli/releases/latest"
TIMEOUT = 1.5  # seconds; also the longest startup waits for the answer


def parse_version(text: str) -> tuple[int, ...] | None:
    """``"v0.2.4"`` -> ``(0, 2, 4)``; None for anything that is not plain digits."""
    parts = text.strip().lstrip("v").split(".")
    if not all(p.isdigit() for p in parts):
        return None
    return tuple(int(p) for p in parts)


def _fetch_latest() -> str | None:
    resp = requests.get(
        LATEST_URL, timeout=TIMEOUT, headers={"Accept": "application/vnd.github+json"}
    )
    if resp.status_code != 200:
        return None
    tag = resp.json().get("tag_name")
    return tag if isinstance(tag, str) else None


def _cache_path() -> Path:
    return _state_dir() / "update-check.json"


def _cached_latest() -> str | None:
    """Last release tag GitHub reported, or None."""
    try:
        latest = json.loads(_cache_path().read_text(encoding="utf-8")).get("latest")
    except (OSError, ValueError, AttributeError):
        return None
    return latest if isinstance(latest, str) else None


def latest_version() -> str | None:
    """Newest release tag from GitHub, or the cached one if GitHub fails."""
    try:
        latest = _fetch_latest()
    except Exception:  # noqa: BLE001 - odd responses must not break a start
        latest = None
    if latest is None:
        return _cached_latest()
    try:
        cache = _cache_path()
        cache.parent.mkdir(parents=True, exist_ok=True)
        cache.write_text(json.dumps({"checked": time.time(), "latest": latest}), encoding="utf-8")
    except OSError:
        pass
    return latest


def _latest_within_timeout() -> str | None:
    """latest_version(), but give up after TIMEOUT and use the cache instead."""
    result: list[str | None] = []
    thread = threading.Thread(target=lambda: result.append(latest_version()), daemon=True)
    thread.start()
    thread.join(TIMEOUT)
    return result[0] if result else _cached_latest()


def _upgrade(tag: str) -> tuple[str, list[str]]:
    """The command to show and the argv that runs it: the installer that was
    used, or a reinstall from the release tag.

    ``pipx upgrade`` keeps a git install unchanged, and the package is not on
    PyPI, so both commands point straight at the tag.
    """
    prefix = sys.prefix.replace("\\", "/")
    if getattr(sys, "frozen", False):
        command = f"irm {RAW_URL}/install.ps1 | iex"
        # install.ps1 replaces the folder this exe runs from, which Windows keeps
        # locked while it runs: start the installer once this process is gone.
        wait = f"Wait-Process -Id {os.getpid()} -ErrorAction SilentlyContinue; "
        return command, ["powershell", "-NoProfile", "-Command", wait + command]
    if prefix.endswith("aniworld-cli/venv"):
        command = f"curl -fsSL {RAW_URL}/install.sh | bash"
        return command, ["bash", "-c", command]
    source = f"git+https://github.com/dxmoc/aniworld-cli@{tag}"
    if "pipx" in prefix:
        return f"pipx install --force {source}", ["pipx", "install", "--force", source]
    return f"pip install -U {source}", [sys.executable, "-m", "pip", "install", "-U", source]


def newer_release(current: str = __version__) -> str | None:
    """Tag of a release newer than ``current``, or None (also for dev and Nix installs)."""
    mine = parse_version(current)
    # Dev checkouts have no real version; Nix installs update through Nix.
    if mine is None or sys.prefix.startswith("/nix/store"):
        return None
    latest = _latest_within_timeout()
    theirs = parse_version(latest) if latest else None
    return latest if theirs is not None and theirs > mine else None


def notice(tag: str, current: str = __version__) -> str:
    """The hint for scripts and --no-menu, where nobody answers a question."""
    return i18n.t("update_available", tag.lstrip("v"), current, _upgrade(tag)[0])


def command(tag: str) -> str:
    """The update command as the user would type it."""
    return _upgrade(tag)[0]


def upgrade(tag: str) -> int:
    """Run the update; the installer's exit code, 0 once it is handed off on Windows."""
    argv = _upgrade(tag)[1]
    try:
        if getattr(sys, "frozen", False):
            subprocess.Popen(argv)  # noqa: S603 - argv list, no shell; runs after we exit
            return 0
        return subprocess.run(argv).returncode  # noqa: S603 - argv list, no shell
    except OSError:  # bash, pipx or powershell missing
        return 127
