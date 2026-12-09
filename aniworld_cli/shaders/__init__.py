"""Anime4K presets and the mpv switcher script, shipped with the package.

``presets.json`` is the one preset table: this module reads it for
``--anime4k`` and the start preset, ``aniworld_anime4k.lua`` reads it inside
mpv for Ctrl+a. Chains and labels follow bloc97/Anime4K's mpv instructions and
Jellyfin MPV Shim. Nothing touches the user's own mpv config: the script comes
in through ``--scripts-append`` and its key bindings yield to the user's.

The ``.glsl`` files next to this file are unmodified [bloc97/Anime4K] (MIT) --
see ``THIRD-PARTY.md``. They are read straight from the installed package, so a
wheel and a PyInstaller bundle need them as package data.
"""

from __future__ import annotations

import json
import os
from pathlib import Path

SCRIPT_NAME = "aniworld_anime4k"


def shader_dir() -> Path:
    """Directory holding the shipped ``.glsl`` files, the table and the script."""
    return Path(__file__).parent


def _load_table() -> list[dict]:
    try:
        return json.loads((shader_dir() / "presets.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        # A bundle without the package data: keep the CLI usable, missing_files() reports it.
        return [{"id": "off", "label": "None (Disabled)", "shaders": []}]


_TABLE = _load_table()
#: Preset id -> shader file names, in menu order.
PRESETS: dict[str, list[str]] = {p["id"]: p["shaders"] for p in _TABLE}
#: Preset id -> label shown in mpv.
LABELS: dict[str, str] = {p["id"]: p["label"] for p in _TABLE}


def files(preset: str) -> list[str]:
    """The shader file names of ``preset`` (empty for ``off``)."""
    return list(PRESETS[preset])


def glsl_value(preset: str) -> str:
    """What mpv's ``--glsl-shaders`` wants: absolute paths, PATH-separated.

    mpv splits the value on ``:`` on POSIX and on ``;`` on Windows, which is
    exactly :data:`os.pathsep`, so a Windows drive letter stays intact.
    """
    base = shader_dir()
    return os.pathsep.join(str(base / name) for name in files(preset))


def missing_files() -> list[str]:
    """Shipped files that are not there: a frozen build can lose its package data."""
    names = {"presets.json", f"{SCRIPT_NAME}.lua"}
    names.update(name for chain in PRESETS.values() for name in chain)
    base = shader_dir()
    return sorted(name for name in names if not (base / name).is_file())


def start_preset(flag: str | None, state_file: Path) -> str:
    """``--anime4k`` if given, else the preset last picked in mpv, else ``off``."""
    if flag:
        return flag
    try:
        remembered = state_file.read_text(encoding="utf-8").strip()
    except OSError:
        return "off"
    return remembered if remembered in PRESETS else "off"


def mpv_args(active: str, state_file: Path) -> list[str]:
    """Start with ``active``'s shaders and load the switcher that writes ``state_file``."""
    try:
        state_file.parent.mkdir(parents=True, exist_ok=True)  # the script only writes the file
    except OSError:
        pass  # the switch still works, only the choice is not kept
    args = [f"--glsl-shaders={glsl_value(active)}"] if active != "off" else []
    base = shader_dir()
    opt = f"--script-opts-append={SCRIPT_NAME}"
    return args + [
        f"--scripts-append={base / (SCRIPT_NAME + '.lua')}",
        f"{opt}-dir={base}",
        f"{opt}-state={state_file}",
        f"{opt}-active={active}",
    ]
