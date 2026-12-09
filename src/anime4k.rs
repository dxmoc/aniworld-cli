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
use std::sync::OnceLock;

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
    (
        "Anime4K_Upscale_Denoise_CNN_x2_M.glsl",
        include_bytes!("../assets/anime4k/Anime4K_Upscale_Denoise_CNN_x2_M.glsl"),
    ),
    (
        "Anime4K_Upscale_Denoise_CNN_x2_VL.glsl",
        include_bytes!("../assets/anime4k/Anime4K_Upscale_Denoise_CNN_x2_VL.glsl"),
    ),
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
    static TABLE: OnceLock<Vec<Preset>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let raw = include_str!("../assets/anime4k/presets.json");
        let table: Vec<serde_json::Value> = serde_json::from_str(raw).expect("embedded presets.json is valid");
        let text = |v: &serde_json::Value| v.as_str().expect("preset fields are strings").to_string();
        table
            .iter()
            .map(|p| Preset {
                id: text(&p["id"]),
                label: text(&p["label"]),
                shaders: p["shaders"].as_array().expect("shaders is a list").iter().map(text).collect(),
            })
            .collect()
    })
}

/// Preset ids in menu order (the values `--anime4k` accepts).
pub fn preset_ids() -> Vec<&'static str> {
    presets().iter().map(|p| p.id.as_str()).collect()
}

/// Shader file names of `preset` (empty for "off" and unknown ids).
pub fn files(preset: &str) -> Vec<String> {
    presets().iter().find(|p| p.id == preset).map(|p| p.shaders.clone()).unwrap_or_default()
}

/// Per-user cache directory the files are written to:
/// `%LOCALAPPDATA%\aniworld-cli\anime4k` on Windows, else
/// `$XDG_CACHE_HOME/aniworld-cli/anime4k` (absolute only) or `~/.cache/aniworld-cli/anime4k`.
pub fn default_dir() -> PathBuf {
    dir_for(cfg!(windows), &crate::config::env_var, &crate::state::home_dir())
}

fn dir_for(windows: bool, env: &dyn Fn(&str) -> Option<String>, home: &Path) -> PathBuf {
    let base = if windows {
        env("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| home.to_path_buf())
    } else {
        env("XDG_CACHE_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(".cache"))
    };
    base.join("aniworld-cli").join("anime4k")
}

/// Write every embedded file into `dir` unless an identical copy is there
/// (temp file + rename, so a second instance never sees half a file).
pub fn install(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for (name, bytes) in EMBEDDED {
        let path = dir.join(name);
        if std::fs::read(&path).is_ok_and(|have| have == *bytes) {
            continue;
        }
        let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, &path).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })?;
    }
    Ok(())
}

/// What mpv's `--glsl-shaders` wants: absolute paths joined by `:` (POSIX) or `;` (Windows).
pub fn glsl_value(dir: &Path, preset: &str) -> String {
    let sep = if cfg!(windows) { ";" } else { ":" };
    files(preset).iter().map(|name| dir.join(name).display().to_string()).collect::<Vec<_>>().join(sep)
}

/// `flag` (`--anime4k`) if given, else the preset remembered in `state_file`
/// if it is a known id, else "off".
pub fn start_preset(flag: Option<&str>, state_file: &Path) -> String {
    if let Some(flag) = flag.filter(|f| !f.is_empty()) {
        return flag.to_string();
    }
    let remembered = std::fs::read_to_string(state_file).unwrap_or_default();
    let remembered = remembered.trim();
    if preset_ids().contains(&remembered) { remembered.to_string() } else { "off".to_string() }
}

/// mpv arguments: `--glsl-shaders=` for `active` (none for "off"), then
/// `--scripts-append=<dir>/aniworld_anime4k.lua` and the script options
/// `dir`, `state`, `active` via `--script-opts-append=aniworld_anime4k-<key>=<value>`.
/// Creates the state file's directory (the script only writes the file).
pub fn mpv_args(dir: &Path, active: &str, state_file: &Path) -> Vec<String> {
    if let Some(parent) = state_file.parent() {
        // On failure the switch still works, only the choice is not kept.
        let _ = std::fs::create_dir_all(parent);
    }
    let mut args = Vec::new();
    if active != "off" {
        args.push(format!("--glsl-shaders={}", glsl_value(dir, active)));
    }
    let opt = format!("--script-opts-append={SCRIPT_NAME}");
    args.push(format!("--scripts-append={}", dir.join(format!("{SCRIPT_NAME}.lua")).display()));
    args.push(format!("{opt}-dir={}", dir.display()));
    args.push(format!("{opt}-state={}", state_file.display()));
    args.push(format!("{opt}-active={active}"));
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    // The XDG cases need Unix path rules ("/c" is not absolute on Windows).
    #[cfg(unix)]
    #[test]
    fn default_dir_per_os() {
        let home = Path::new("/home/u");
        let env = |vars: &'static [(&'static str, &'static str)]| {
            move |k: &str| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
        };
        assert_eq!(dir_for(false, &env(&[]), home), home.join(".cache/aniworld-cli/anime4k"));
        assert_eq!(dir_for(false, &env(&[("XDG_CACHE_HOME", "/c")]), home), Path::new("/c/aniworld-cli/anime4k"));
        assert_eq!(dir_for(false, &env(&[("XDG_CACHE_HOME", "rel")]), home), home.join(".cache/aniworld-cli/anime4k"));
        assert_eq!(dir_for(true, &env(&[("LOCALAPPDATA", "/l")]), home), Path::new("/l/aniworld-cli/anime4k"));
        assert_eq!(dir_for(true, &env(&[]), home), home.join("aniworld-cli/anime4k"));
    }
}
