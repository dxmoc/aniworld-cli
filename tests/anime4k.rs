//! Port of test_m16_anime4k.py (the preset table, the remembered choice, the
//! mpv arguments) plus `install`, which replaces the Python package data.

use std::collections::HashSet;
use std::path::Path;
use std::time::{Duration, SystemTime};

use aniworld_cli::anime4k::{self, EMBEDDED, SCRIPT_NAME};

const MENU_ORDER: [&str; 13] = [
    "off", "a-fast", "b-fast", "c-fast", "aa-fast", "bb-fast", "ca-fast", "a-hq", "b-hq", "c-hq", "aa-hq", "bb-hq",
    "ca-hq",
];

const SEP: char = if cfg!(windows) { ';' } else { ':' };

fn label(id: &str) -> String {
    anime4k::presets().iter().find(|p| p.id == id).unwrap().label.clone()
}

fn remember(dir: &Path, value: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("anime4k"), format!("{value}\n")).unwrap();
}

fn switcher(dir: &Path, active: &str, state_file: &Path) -> Vec<String> {
    vec![
        format!("--scripts-append={}", dir.join(format!("{SCRIPT_NAME}.lua")).display()),
        format!("--script-opts-append={SCRIPT_NAME}-dir={}", dir.display()),
        format!("--script-opts-append={SCRIPT_NAME}-state={}", state_file.display()),
        format!("--script-opts-append={SCRIPT_NAME}-active={active}"),
    ]
}

fn embedded_names() -> HashSet<&'static str> {
    EMBEDDED.iter().map(|(name, _)| *name).collect()
}

// --- the preset table -----------------------------------------------------

#[test]
fn preset_ids_in_menu_order() {
    assert_eq!(anime4k::preset_ids(), MENU_ORDER);
}

#[test]
fn labels_match_the_shim() {
    assert_eq!(label("off"), "None (Disabled)");
    assert_eq!(label("a-fast"), "Anime4K A (Fast) - For Very Blurry/Compressed");
    assert_eq!(label("bb-fast"), "Anime4K BB (Fast) - For Blurry/Ringing");
    assert_eq!(label("ca-hq"), "Anime4K CA (HQ) - For Crisp/Sharp");
}

#[test]
fn a_fast_is_upstream_mode_a_fast() {
    assert_eq!(
        anime4k::files("a-fast"),
        [
            "Anime4K_Clamp_Highlights.glsl",
            "Anime4K_Restore_CNN_M.glsl",
            "Anime4K_Upscale_CNN_x2_M.glsl",
            "Anime4K_AutoDownscalePre_x2.glsl",
            "Anime4K_AutoDownscalePre_x4.glsl",
            "Anime4K_Upscale_CNN_x2_S.glsl",
        ]
    );
    assert!(anime4k::files("off").is_empty());
    assert!(anime4k::files("fast").is_empty());
}

#[test]
fn no_preset_names_a_file_twice() {
    // mpv loads a shader path only once, so a repeated file is a silent no-op.
    for preset in anime4k::presets() {
        let unique: HashSet<_> = preset.shaders.iter().collect();
        assert_eq!(unique.len(), preset.shaders.len(), "{}", preset.id);
    }
}

#[test]
fn every_preset_resolves_to_shipped_files() {
    let shipped = embedded_names();
    for preset in anime4k::presets() {
        for name in &preset.shaders {
            assert!(shipped.contains(name.as_str()), "{} needs {name}", preset.id);
        }
    }
    assert!(shipped.contains("presets.json"));
    assert!(shipped.contains(format!("{SCRIPT_NAME}.lua").as_str()));
}

#[test]
fn every_shipped_shader_is_used_by_a_preset() {
    // An unused .glsl is dead weight in every binary.
    let used: HashSet<&str> = anime4k::presets().iter().flat_map(|p| p.shaders.iter().map(String::as_str)).collect();
    let shipped: HashSet<&str> = embedded_names().into_iter().filter(|n| n.ends_with(".glsl")).collect();
    assert_eq!(shipped.difference(&used).count(), 0);
    // ...and every .glsl in the assets folder is embedded.
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/anime4k");
    for entry in std::fs::read_dir(assets).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        if name.ends_with(".glsl") {
            assert!(shipped.contains(name.as_str()), "{name} is not embedded");
        }
    }
}

#[test]
fn glsl_value_is_absolute_and_path_separated() {
    let dir = tempfile::tempdir().unwrap();
    anime4k::install(dir.path()).unwrap();
    let value = anime4k::glsl_value(dir.path(), "a-fast");
    let parts: Vec<&str> = value.split(SEP).collect();
    assert_eq!(parts.len(), anime4k::files("a-fast").len());
    assert!(parts.iter().all(|p| Path::new(p).is_absolute() && Path::new(p).is_file()));
}

// --- which preset a playback starts with -----------------------------------

#[test]
fn nothing_remembered_starts_off() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(anime4k::start_preset(None, &dir.path().join("anime4k")), "off");
}

#[test]
fn remembered_preset_is_used() {
    let dir = tempfile::tempdir().unwrap();
    remember(dir.path(), "a-hq");
    assert_eq!(anime4k::start_preset(None, &dir.path().join("anime4k")), "a-hq");
}

#[test]
fn flag_beats_the_remembered_preset() {
    let dir = tempfile::tempdir().unwrap();
    remember(dir.path(), "a-hq");
    assert_eq!(anime4k::start_preset(Some("b-fast"), &dir.path().join("anime4k")), "b-fast");
    assert_eq!(anime4k::start_preset(Some("off"), &dir.path().join("anime4k")), "off");
}

#[test]
fn unknown_remembered_preset_is_ignored() {
    let dir = tempfile::tempdir().unwrap();
    remember(dir.path(), "fast"); // a 0.3.x preset name, or a hand edit
    assert_eq!(anime4k::start_preset(None, &dir.path().join("anime4k")), "off");
}

// --- the mpv arguments ----------------------------------------------------

#[test]
fn off_loads_only_the_switcher() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, state_file) = (tmp.path().join("shaders"), tmp.path().join("state/anime4k"));
    assert_eq!(anime4k::mpv_args(&dir, "off", &state_file), switcher(&dir, "off", &state_file));
}

#[test]
fn remembered_preset_starts_with_its_shaders() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, state_file) = (tmp.path().join("shaders"), tmp.path().join("state/anime4k"));
    remember(&tmp.path().join("state"), "a-hq");
    let active = anime4k::start_preset(None, &state_file);
    let mut expected = vec![format!("--glsl-shaders={}", anime4k::glsl_value(&dir, "a-hq"))];
    expected.extend(switcher(&dir, "a-hq", &state_file));
    assert_eq!(anime4k::mpv_args(&dir, &active, &state_file), expected);
}

#[test]
fn flag_preset_starts_with_its_shaders() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, state_file) = (tmp.path().join("shaders"), tmp.path().join("state/anime4k"));
    remember(&tmp.path().join("state"), "a-hq");
    let args = anime4k::mpv_args(&dir, &anime4k::start_preset(Some("b-fast"), &state_file), &state_file);
    assert_eq!(args[0], format!("--glsl-shaders={}", anime4k::glsl_value(&dir, "b-fast")));
    assert!(args.last().unwrap().ends_with("-active=b-fast"));
}

#[test]
fn state_dir_is_created_for_the_script() {
    let tmp = tempfile::tempdir().unwrap();
    let state_dir = tmp.path().join("state");
    assert!(!state_dir.exists());
    anime4k::mpv_args(&tmp.path().join("shaders"), "off", &state_dir.join("anime4k"));
    assert!(state_dir.is_dir());
}

// --- writing the embedded files ----------------------------------------------

#[test]
fn install_writes_every_file() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("cache/aniworld-cli/anime4k");
    anime4k::install(&dir).unwrap();
    for (name, bytes) in EMBEDDED {
        assert_eq!(std::fs::read(dir.join(name)).unwrap(), *bytes, "{name}");
    }
    // No temp files left behind.
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), EMBEDDED.len());
}

#[test]
fn install_does_not_rewrite_identical_files() {
    let tmp = tempfile::tempdir().unwrap();
    anime4k::install(tmp.path()).unwrap();
    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    for (name, _) in EMBEDDED {
        std::fs::File::options().write(true).open(tmp.path().join(name)).unwrap().set_modified(old).unwrap();
    }
    anime4k::install(tmp.path()).unwrap();
    for (name, _) in EMBEDDED {
        assert_eq!(std::fs::metadata(tmp.path().join(name)).unwrap().modified().unwrap(), old, "{name}");
    }
}

#[test]
fn install_repairs_a_changed_file() {
    let tmp = tempfile::tempdir().unwrap();
    anime4k::install(tmp.path()).unwrap();
    let lua = tmp.path().join(format!("{SCRIPT_NAME}.lua"));
    std::fs::write(&lua, b"-- edited").unwrap();
    std::fs::remove_file(tmp.path().join("presets.json")).unwrap();
    anime4k::install(tmp.path()).unwrap();
    let embedded = |n: &str| EMBEDDED.iter().find(|(name, _)| *name == n).unwrap().1;
    assert_eq!(std::fs::read(&lua).unwrap(), embedded(&format!("{SCRIPT_NAME}.lua")));
    assert_eq!(std::fs::read(tmp.path().join("presets.json")).unwrap(), embedded("presets.json"));
}

#[test]
fn install_into_an_unwritable_dir_is_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let blocker = tmp.path().join("file");
    std::fs::write(&blocker, b"x").unwrap();
    assert!(anime4k::install(&blocker.join("anime4k")).is_err());
}
