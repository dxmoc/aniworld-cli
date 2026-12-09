"""M16 tests: Anime4K presets, the remembered choice and the mpv switcher (offline)."""

from __future__ import annotations

import os

import pytest

from aniworld_cli import cli, player, shaders
from aniworld_cli.__main__ import build_parser
from aniworld_cli.models import Stream

MENU_ORDER = [
    "off",
    "a-fast", "b-fast", "c-fast", "aa-fast", "bb-fast", "ca-fast",
    "a-hq", "b-hq", "c-hq", "aa-hq", "bb-hq", "ca-hq",
]


def _stream() -> Stream:
    return Stream(url="https://cdn/x.m3u8", headers={"Referer": "https://ref"})


def _args(*extra: str):
    return build_parser().parse_args(["--no-menu", *extra, "frieren"])


@pytest.fixture
def state_dir(monkeypatch, tmp_path):
    path = tmp_path / "state"
    monkeypatch.setenv("ANIWORLD_STATE_DIR", str(path))
    return path


@pytest.fixture
def captured(monkeypatch, state_dir):
    """Record the argv handed to mpv instead of starting it."""
    seen: dict[str, object] = {}

    def fake_play(stream, player_path, title=None, extra=None):
        seen["extra"] = list(extra or [])
        return 0

    monkeypatch.setattr(player, "play", fake_play)
    return seen


def _remember(state_dir, value: str) -> None:
    state_dir.mkdir(parents=True, exist_ok=True)
    (state_dir / "anime4k").write_text(value + "\n", encoding="utf-8")


def _switcher(active: str, state_dir) -> list[str]:
    name = shaders.SCRIPT_NAME
    return [
        f"--scripts-append={shaders.shader_dir() / (name + '.lua')}",
        f"--script-opts-append={name}-dir={shaders.shader_dir()}",
        f"--script-opts-append={name}-state={state_dir / 'anime4k'}",
        f"--script-opts-append={name}-active={active}",
    ]


# --- the preset table -----------------------------------------------------


def test_preset_ids_in_menu_order():
    assert list(shaders.PRESETS) == MENU_ORDER
    assert list(shaders.LABELS) == MENU_ORDER


def test_labels_match_the_shim():
    assert shaders.LABELS["off"] == "None (Disabled)"
    assert shaders.LABELS["a-fast"] == "Anime4K A (Fast) - For Very Blurry/Compressed"
    assert shaders.LABELS["bb-fast"] == "Anime4K BB (Fast) - For Blurry/Ringing"
    assert shaders.LABELS["ca-hq"] == "Anime4K CA (HQ) - For Crisp/Sharp"


def test_a_fast_is_upstream_mode_a_fast():
    assert shaders.files("a-fast") == [
        "Anime4K_Clamp_Highlights.glsl",
        "Anime4K_Restore_CNN_M.glsl",
        "Anime4K_Upscale_CNN_x2_M.glsl",
        "Anime4K_AutoDownscalePre_x2.glsl",
        "Anime4K_AutoDownscalePre_x4.glsl",
        "Anime4K_Upscale_CNN_x2_S.glsl",
    ]


def test_no_preset_names_a_file_twice():
    """mpv loads a shader path only once, so a repeated file is a silent no-op."""
    for preset, names in shaders.PRESETS.items():
        assert len(names) == len(set(names)), preset


def test_every_preset_resolves_to_shipped_files():
    assert shaders.missing_files() == []


def test_every_shipped_shader_is_used_by_a_preset():
    """An unused .glsl is dead weight in every wheel and bundle."""
    shipped = {path.name for path in shaders.shader_dir().glob("*.glsl")}
    used = {name for names in shaders.PRESETS.values() for name in names}
    assert shipped - used == set()


def test_glsl_value_is_absolute_and_path_separated():
    parts = shaders.glsl_value("a-fast").split(os.pathsep)
    assert len(parts) == len(shaders.PRESETS["a-fast"])
    assert all(os.path.isabs(part) and os.path.isfile(part) for part in parts)


# --- the flag -------------------------------------------------------------


def test_flag_accepts_every_preset():
    for preset in shaders.PRESETS:
        assert _args("--anime4k", preset).anime4k == preset


def test_flag_rejects_an_unknown_preset():
    with pytest.raises(SystemExit):
        build_parser().parse_args(["--anime4k", "fast", "frieren"])


# --- which preset a playback starts with -----------------------------------


def test_nothing_remembered_starts_off(tmp_path):
    assert shaders.start_preset(None, tmp_path / "anime4k") == "off"


def test_remembered_preset_is_used(tmp_path):
    _remember(tmp_path, "a-hq")
    assert shaders.start_preset(None, tmp_path / "anime4k") == "a-hq"


def test_flag_beats_the_remembered_preset(tmp_path):
    _remember(tmp_path, "a-hq")
    assert shaders.start_preset("b-fast", tmp_path / "anime4k") == "b-fast"
    assert shaders.start_preset("off", tmp_path / "anime4k") == "off"


def test_unknown_remembered_preset_is_ignored(tmp_path):
    _remember(tmp_path, "fast")  # a 0.3.x preset name, or a hand edit
    assert shaders.start_preset(None, tmp_path / "anime4k") == "off"


# --- wiring into the mpv argv --------------------------------------------


def test_off_loads_only_the_switcher(captured, state_dir):
    assert cli.play_stream(_stream(), "mpv", None, _args()) == 0
    assert captured["extra"] == _switcher("off", state_dir)


def test_remembered_preset_starts_with_its_shaders(captured, state_dir):
    _remember(state_dir, "a-hq")
    assert cli.play_stream(_stream(), "mpv", None, _args()) == 0
    assert captured["extra"] == [
        f"--glsl-shaders={shaders.glsl_value('a-hq')}",
        *_switcher("a-hq", state_dir),
    ]


def test_flag_preset_starts_with_its_shaders(captured, state_dir):
    _remember(state_dir, "a-hq")
    assert cli.play_stream(_stream(), "mpv", None, _args("--anime4k", "b-fast")) == 0
    assert captured["extra"][0] == f"--glsl-shaders={shaders.glsl_value('b-fast')}"
    assert captured["extra"][-1].endswith("-active=b-fast")


def test_state_dir_is_created_for_the_script(captured, state_dir):
    assert not state_dir.exists()
    cli.play_stream(_stream(), "mpv", None, _args())
    assert state_dir.is_dir()


def test_user_arguments_come_last(captured, state_dir):
    """mpv's last-wins rule must leave the final say with --mpv-args."""
    args = _args("--anime4k", "c-fast", "--mpv-args=--glsl-shaders=mine.glsl")
    assert cli.play_stream(_stream(), "mpv", None, args) == 0
    assert captured["extra"][-1] == "--glsl-shaders=mine.glsl"


def test_missing_files_warn_and_load_nothing(monkeypatch, captured, capsys, tmp_path):
    """A bundle without the package data must not pretend the shaders are on."""
    monkeypatch.setattr(shaders, "shader_dir", lambda: tmp_path)
    assert cli.play_stream(_stream(), "mpv", None, _args("--anime4k", "a-fast")) == 0
    assert captured["extra"] == []
    assert "playing without them" in capsys.readouterr().out


def test_missing_files_stay_quiet_when_anime4k_is_off(monkeypatch, captured, capsys, tmp_path):
    monkeypatch.setattr(shaders, "shader_dir", lambda: tmp_path)
    assert cli.play_stream(_stream(), "mpv", None, _args()) == 0
    assert captured["extra"] == []
    assert "Anime4K" not in capsys.readouterr().out
