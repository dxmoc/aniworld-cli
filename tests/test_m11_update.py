"""M11 tests: update check (no network)."""

from __future__ import annotations

import pytest

from aniworld_cli import update


def _notice(current):
    tag = update.newer_release(current)
    return tag and update.notice(tag, current)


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
    notice = _notice("0.9.1")
    assert "0.10.0" in notice and "0.9.1" in notice
    assert "pip install -U git+https://github.com/dxmoc/aniworld-cli@v0.10.0" in notice
    assert _notice("0.10.0") is None
    assert _notice("0.0.0.dev0") is None


def _write_cache(tmp_path, latest):
    (tmp_path / "update-check.json").write_text(
        update.json.dumps({"checked": update.time.time(), "latest": latest}), encoding="utf-8"
    )


def test_fresh_release_beats_recent_cache(tmp_path, monkeypatch):
    _write_cache(tmp_path, "v0.3.0")
    monkeypatch.setattr(update, "_fetch_latest", lambda: "v0.3.2")
    assert "0.3.2" in _notice("0.3.1")
    assert update._cached_latest() == "v0.3.2"


@pytest.mark.parametrize("fails", ["raise", "none"])
def test_github_failure_falls_back_to_cache(tmp_path, monkeypatch, fails):
    def fetch():
        if fails == "raise":
            raise update.requests.ConnectionError("offline")
        # "none": _fetch_latest's answer to a non-200 such as a 403 rate limit

    monkeypatch.setattr(update, "_fetch_latest", fetch)
    assert _notice("0.2.3") is None  # no cache yet: silent
    _write_cache(tmp_path, "v1.0.0")
    assert "1.0.0" in _notice("0.2.3")
    assert update._cached_latest() == "v1.0.0"  # failure does not overwrite the cache


def test_startup_waits_at_most_the_timeout(tmp_path, monkeypatch):
    _write_cache(tmp_path, "v1.0.0")
    release = update.threading.Event()
    monkeypatch.setattr(update, "TIMEOUT", 0.2)
    monkeypatch.setattr(update, "_fetch_latest", lambda: release.wait(5) and "v2.0.0")
    start = update.time.monotonic()
    notice = _notice("0.2.3")
    elapsed = update.time.monotonic() - start
    release.set()
    assert elapsed < 1.0
    assert "1.0.0" in notice  # slow GitHub: last known value


def test_upgrade_command_matches_install(monkeypatch):
    monkeypatch.setattr(update, "_fetch_latest", lambda: "v9.0.0")
    monkeypatch.setattr(update.sys, "prefix", "/home/u/.local/share/pipx/venvs/aniworld-cli")
    assert "pipx install --force git+https://github.com/dxmoc/aniworld-cli@v9.0.0" in _notice("0.2.3")
    monkeypatch.setattr(update.sys, "prefix", "/home/u/.local/share/aniworld-cli/venv")
    assert "install.sh | bash" in _notice("0.2.3")
    monkeypatch.setattr(update.sys, "frozen", True, raising=False)
    assert "install.ps1 | iex" in _notice("0.2.3")
    monkeypatch.delattr(update.sys, "frozen")
    monkeypatch.setattr(update.sys, "prefix", "/nix/store/abc-python3")
    assert _notice("0.2.3") is None


@pytest.mark.parametrize("payload", [["not", "a", "dict"], "text", None, {"tag_name": 5}])
def test_odd_release_json_is_silent(monkeypatch, payload):
    class Resp:
        status_code = 200

        def json(self):
            return payload

    monkeypatch.setattr(update.requests, "get", lambda *_a, **_kw: Resp())
    assert _notice("0.2.3") is None


def test_odd_cache_entry_is_silent(tmp_path, monkeypatch):
    (tmp_path / "update-check.json").write_text('{"checked": 1000.0, "latest": 5}', encoding="utf-8")
    monkeypatch.setattr(update, "_fetch_latest", lambda: None)
    assert update.latest_version() is None


# --- running the update --------------------------------------------------

SOURCE = "git+https://github.com/dxmoc/aniworld-cli@v9.0.0"


@pytest.fixture
def ran(monkeypatch):
    calls: list[list[str]] = []

    def fake_run(argv):
        calls.append(argv)
        return update.subprocess.CompletedProcess(argv, 0)

    monkeypatch.setattr(update.subprocess, "run", fake_run)
    return calls


def test_upgrade_runs_what_the_notice_shows(monkeypatch, ran):
    monkeypatch.setattr(update.sys, "prefix", "/home/u/.local/share/aniworld-cli/venv")
    assert update.upgrade("v9.0.0") == 0
    assert ran[-1] == ["bash", "-c", f"curl -fsSL {update.RAW_URL}/install.sh | bash"]
    monkeypatch.setattr(update.sys, "prefix", "/home/u/.local/share/pipx/venvs/aniworld-cli")
    update.upgrade("v9.0.0")
    assert ran[-1] == ["pipx", "install", "--force", SOURCE]
    monkeypatch.setattr(update.sys, "prefix", "/usr")
    update.upgrade("v9.0.0")
    assert ran[-1] == [update.sys.executable, "-m", "pip", "install", "-U", SOURCE]


def test_upgrade_reports_the_installer_exit_code(monkeypatch):
    monkeypatch.setattr(update.subprocess, "run", lambda argv: update.subprocess.CompletedProcess(argv, 3))
    assert update.upgrade("v9.0.0") == 3


def test_upgrade_without_the_tool_fails_instead_of_crashing(monkeypatch):
    def missing(argv):
        raise FileNotFoundError(argv[0])

    monkeypatch.setattr(update.subprocess, "run", missing)
    assert update.upgrade("v9.0.0") != 0


def test_windows_upgrade_starts_after_this_process_exits(monkeypatch, ran):
    """install.ps1 replaces the folder the exe runs from, which Windows keeps locked."""
    started: list[list[str]] = []
    monkeypatch.setattr(update.sys, "frozen", True, raising=False)
    monkeypatch.setattr(update.subprocess, "Popen", lambda argv: started.append(argv))
    assert update.upgrade("v9.0.0") == 0
    assert ran == []  # not waited for
    script = started[0][-1]
    assert started[0][0] == "powershell"
    assert script.startswith(f"Wait-Process -Id {update.os.getpid()} ")
    assert script.endswith(f"irm {update.RAW_URL}/install.ps1 | iex")


# --- the question at startup ----------------------------------------------


@pytest.fixture
def startup(monkeypatch):
    """cli.run up to the search, with a newer release out and a terminal attached."""
    from aniworld_cli import cli

    seen = {"searched": 0, "upgraded": 0}

    def search(_args):
        seen["searched"] += 1

    def upgrade(_tag):
        seen["upgraded"] += 1
        return seen.get("rc", 0)

    monkeypatch.setattr(update, "newer_release", lambda: "v9.0.0")
    monkeypatch.setattr(update, "upgrade", upgrade)
    monkeypatch.setattr(cli, "_search_and_pick", search)

    def answer(text, no_menu=False, stdin_tty=True):
        # Patched here, in the test call: capsys swaps sys.stdout after fixture setup.
        monkeypatch.setattr("sys.stdin.isatty", lambda: stdin_tty)
        monkeypatch.setattr("sys.stdout.isatty", lambda: True)
        def fake_input(_prompt):
            if isinstance(text, BaseException):
                raise text
            return text

        monkeypatch.setattr("builtins.input", fake_input)
        args = cli.argparse.Namespace(debug=True, no_menu=no_menu, watchlist=False, player=None, query=None)
        return cli.run(args)

    seen["answer"] = answer
    return seen


def test_enter_updates_and_quits(startup, capsys):
    assert startup["answer"]("") == 0
    assert (startup["upgraded"], startup["searched"]) == (1, 0)
    assert "Updated to 9.0.0. Start aniworld-cli again." in capsys.readouterr().out


@pytest.mark.parametrize("text", ["n", "no", "frieren"])
def test_anything_but_yes_goes_on_without_updating(startup, text):
    startup["answer"](text)
    assert (startup["upgraded"], startup["searched"]) == (0, 1)


def test_failed_update_names_the_command_and_goes_on(startup, capsys):
    startup["rc"] = 1
    startup["answer"]("y")
    assert startup["searched"] == 1
    assert "Update failed. Run it yourself: pip install -U" in capsys.readouterr().err


def test_ctrl_c_at_the_question_quits(startup):
    assert startup["answer"](KeyboardInterrupt()) == 0
    assert (startup["upgraded"], startup["searched"]) == (0, 0)


def test_no_menu_only_prints_the_hint(startup, capsys):
    startup["answer"](AssertionError("asked"), no_menu=True)
    assert startup["upgraded"] == 0
    assert "Run: pip install -U" in capsys.readouterr().out


def test_without_a_terminal_on_stdin_only_the_hint(startup, capsys):
    startup["answer"](AssertionError("asked"), stdin_tty=False)
    assert startup["upgraded"] == 0
    assert "Update available: 9.0.0" in capsys.readouterr().out
