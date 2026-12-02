"""M11 tests: update check (no network)."""

from __future__ import annotations

import pytest

from aniworld_cli import update


@pytest.fixture(autouse=True)
def _isolate_state(tmp_path, monkeypatch):
    monkeypatch.setenv("ANIWORLD_STATE_DIR", str(tmp_path))
    monkeypatch.setattr(update.sys, "prefix", "/usr")


def test_parse_version():
    assert update.parse_version("v0.2.4") == (0, 2, 4)
    assert update.parse_version("0.10.0") == (0, 10, 0)
    assert update.parse_version("0.0.0.dev0") is None
    assert update.parse_version("") is None


def test_notice_only_for_newer_release(monkeypatch):
    monkeypatch.setattr(update, "_fetch_latest", lambda: "v0.10.0")
    notice = update.update_notice("0.9.1")
    assert "0.10.0" in notice and "0.9.1" in notice
    assert "pip install -U git+https://github.com/dxmoc/aniworld-cli@v0.10.0" in notice
    assert update.update_notice("0.10.0") is None
    assert update.update_notice("0.0.0.dev0") is None


def _write_cache(tmp_path, latest):
    (tmp_path / "update-check.json").write_text(
        update.json.dumps({"checked": update.time.time(), "latest": latest}), encoding="utf-8"
    )


def test_fresh_release_beats_recent_cache(tmp_path, monkeypatch):
    _write_cache(tmp_path, "v0.3.0")
    monkeypatch.setattr(update, "_fetch_latest", lambda: "v0.3.2")
    assert "0.3.2" in update.update_notice("0.3.1")
    assert update._cached_latest() == "v0.3.2"


@pytest.mark.parametrize("fails", ["raise", "none"])
def test_github_failure_falls_back_to_cache(tmp_path, monkeypatch, fails):
    def fetch():
        if fails == "raise":
            raise update.requests.ConnectionError("offline")
        # "none": _fetch_latest's answer to a non-200 such as a 403 rate limit

    monkeypatch.setattr(update, "_fetch_latest", fetch)
    assert update.update_notice("0.2.3") is None  # no cache yet: silent
    _write_cache(tmp_path, "v1.0.0")
    assert "1.0.0" in update.update_notice("0.2.3")
    assert update._cached_latest() == "v1.0.0"  # failure does not overwrite the cache


def test_startup_waits_at_most_the_timeout(tmp_path, monkeypatch):
    _write_cache(tmp_path, "v1.0.0")
    release = update.threading.Event()
    monkeypatch.setattr(update, "TIMEOUT", 0.2)
    monkeypatch.setattr(update, "_fetch_latest", lambda: release.wait(5) and "v2.0.0")
    start = update.time.monotonic()
    notice = update.update_notice("0.2.3")
    elapsed = update.time.monotonic() - start
    release.set()
    assert elapsed < 1.0
    assert "1.0.0" in notice  # slow GitHub: last known value


def test_upgrade_command_matches_install(monkeypatch):
    monkeypatch.setattr(update, "_fetch_latest", lambda: "v9.0.0")
    monkeypatch.setattr(update.sys, "prefix", "/home/u/.local/share/pipx/venvs/aniworld-cli")
    assert "pipx install --force git+https://github.com/dxmoc/aniworld-cli@v9.0.0" in update.update_notice("0.2.3")
    monkeypatch.setattr(update.sys, "prefix", "/home/u/.local/share/aniworld-cli/venv")
    assert "install.sh | bash" in update.update_notice("0.2.3")
    monkeypatch.setattr(update.sys, "frozen", True, raising=False)
    assert "install.ps1 | iex" in update.update_notice("0.2.3")
    monkeypatch.delattr(update.sys, "frozen")
    monkeypatch.setattr(update.sys, "prefix", "/nix/store/abc-python3")
    assert update.update_notice("0.2.3") is None


@pytest.mark.parametrize("payload", [["not", "a", "dict"], "text", None, {"tag_name": 5}])
def test_odd_release_json_is_silent(monkeypatch, payload):
    class Resp:
        status_code = 200

        def json(self):
            return payload

    monkeypatch.setattr(update.requests, "get", lambda *_a, **_kw: Resp())
    assert update.update_notice("0.2.3") is None


def test_odd_cache_entry_is_silent(tmp_path, monkeypatch):
    (tmp_path / "update-check.json").write_text('{"checked": 1000.0, "latest": 5}', encoding="utf-8")
    monkeypatch.setattr(update, "_fetch_latest", lambda: None)
    assert update.latest_version() is None
