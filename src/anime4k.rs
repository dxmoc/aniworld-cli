//! Anime4K presets and the mpv switcher script. Port of
//! `aniworld_cli/shaders/__init__.py`.
//!
//! The shader files, `presets.json` (the one preset table, also read by the
//! Lua script inside mpv) and `aniworld_anime4k.lua` are compiled into the
//! binary and written to a per-user cache directory before mpv starts, since
//! mpv needs them as files. The `.glsl` files are unmodified bloc97/Anime4K
//! (MIT), see `assets/anime4k/THIRD-PARTY.md`.

use std::io;
use std::path::{Path, PathBuf};

pub const SCRIPT_NAME: &str = "aniworld_anime4k";

/// Every file mpv needs, by file name.
pub const EMBEDDED: &[(&str, &[u8])] = &[
    ("Anime4K_AutoDownscalePre_x2.glsl", include_bytes!("../assets/anime4k/Anime4K_AutoDownscalePre_x2.glsl")),
    ("Anime4K_AutoDownscalePre_x4.glsl", include_bytes!("../assets/anime4k/Anime4K_AutoDownscalePre_x4.glsl")),
    ("Anime4K_Clamp_Highlights.glsl", include_bytes!("../assets/anime4k/Anime4K_Clamp_Highlights.glsl")),
    ("Anime4K_Restore_CNN_M.glsl", include_bytes!("../assets/anime4k/Anime4K_Restore_CNN_M.glsl")),
    ("Anime4K_Restore_CNN_S.glsl", include_bytes!("../assets/anime4k/Anime4K_Restore_CNN_S.glsl")),
    ("Anime4K_Restore_CNN_Soft_M.glsl", include_bytes!("../assets/anime4k/Anime4K_Restore_CNN_Soft_M.glsl")),
    ("Anime4K_Restore_CNN_Soft_S.glsl", include_bytes!("../assets/anime4k/Anime4K_Restore_CNN_Soft_S.glsl")),
    ("Anime4K_Restore_CNN_Soft_VL.glsl", include_bytes!("../assets/anime4k/Anime4K_Restore_CNN_Soft_VL.glsl")),
    ("Anime4K_Restore_CNN_VL.glsl", include_bytes!("../assets/anime4k/Anime4K_Restore_CNN_VL.glsl")),
    ("Anime4K_Upscale_CNN_x2_M.glsl", include_bytes!("../assets/anime4k/Anime4K_Upscale_CNN_x2_M.glsl")),
    ("Anime4K_Upscale_CNN_x2_S.glsl", include_bytes!("../assets/anime4k/Anime4K_Upscale_CNN_x2_S.glsl")),
    ("Anime4K_Upscale_CNN_x2_VL.glsl", include_bytes!("../assets/anime4k/Anime4K_Upscale_CNN_x2_VL.glsl")),
    ("Anime4K_Upscale_Denoise_CNN_x2_M.glsl", include_bytes!("../assets/anime4k/Anime4K_Upscale_Denoise_CNN_x2_M.glsl")),
    ("Anime4K_Upscale_Denoise_CNN_x2_VL.glsl", include_bytes!("../assets/anime4k/Anime4K_Upscale_Denoise_CNN_x2_VL.glsl")),
    ("presets.json", include_bytes!("../assets/anime4k/presets.json")),
    ("aniworld_anime4k.lua", include_bytes!("../assets/anime4k/aniworld_anime4k.lua")),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preset {
    pub id: String,
    pub label: String,
    pub shaders: Vec<String>,
}

/// The preset table from the embedded `presets.json`, in menu order.
pub fn presets() -> &'static [Preset] {
    todo!()
}

/// Preset ids in menu order (the values `--anime4k` accepts).
pub fn preset_ids() -> Vec<&'static str> {
    presets().iter().map(|p| p.id.as_str()).collect()
}

/// Shader file names of `preset` (empty for "off" and unknown ids).
pub fn files(preset: &str) -> Vec<String> {
    let _ = preset;
    todo!()
}

/// Per-user cache directory the files are written to:
/// `%LOCALAPPDATA%\aniworld-cli\anime4k` on Windows, else
/// `$XDG_CACHE_HOME/aniworld-cli/anime4k` (absolute only) or `~/.cache/aniworld-cli/anime4k`.
pub fn default_dir() -> PathBuf {
    todo!()
}

/// Write every embedded file into `dir` unless an identical copy is there
/// (temp file + rename, so a second instance never sees half a file).
pub fn install(dir: &Path) -> io::Result<()> {
    let _ = dir;
    todo!()
}

/// What mpv's `--glsl-shaders` wants: absolute paths joined by `:` (POSIX) or `;` (Windows).
pub fn glsl_value(dir: &Path, preset: &str) -> String {
    let _ = (dir, preset);
    todo!()
}

/// `flag` (`--anime4k`) if given, else the preset remembered in `state_file`
/// if it is a known id, else "off".
pub fn start_preset(flag: Option<&str>, state_file: &Path) -> String {
    let _ = (flag, state_file);
    todo!()
}

/// mpv arguments: `--glsl-shaders=` for `active` (none for "off"), then
/// `--scripts-append=<dir>/aniworld_anime4k.lua` and the script options
/// `dir`, `state`, `active` via `--script-opts-append=aniworld_anime4k-<key>=<value>`.
/// Creates the state file's directory (the script only writes the file).
pub fn mpv_args(dir: &Path, active: &str, state_file: &Path) -> Vec<String> {
    let _ = (dir, active, state_file);
    todo!()
}
