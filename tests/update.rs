//! Port of the update-check tests in test_m11_update.py (no network), plus
//! install detection, which replaces the pip/pipx/PyInstaller checks.

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use aniworld_cli::update::{self, Install, RAW_URL, REPO_URL, TIMEOUT};
use common::{Reply, Server};

const SOURCE: &str = "cargo install --locked --force --git https://github.com/dxmoc/aniworld-cli --tag v9.0.0";

/// `newer_release` for a cargo install with GitHub answering through `fetch`.
fn newer(current: &str, dir: &Path, fetch: fn() -> Option<String>) -> Option<String> {
    update::newer_release_for(Install::Cargo, current, || update::latest_within_timeout(dir, TIMEOUT, fetch))
}

fn notice(current: &str, dir: &Path, fetch: fn() -> Option<String>) -> Option<String> {
    newer(current, dir, fetch).map(|tag| update::notice(&tag, current))
}

fn write_cache(dir: &Path, latest: &str) {
    std::fs::write(dir.join("update-check.json"), format!(r#"{{"checked": 1733745600.5, "latest": "{latest}"}}"#))
        .unwrap();
}

fn env_of(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let vars: Vec<(String, String)> = vars.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    move |name| vars.iter().find(|(k, v)| k == name && !v.is_empty()).map(|(_, v)| v.clone())
}

#[test]
fn parse_version() {
    assert_eq!(update::parse_version("v0.2.4"), Some(vec![0, 2, 4]));
    assert_eq!(update::parse_version("0.10.0"), Some(vec![0, 10, 0]));
    assert_eq!(update::parse_version("0.0.0.dev0"), None);
    assert_eq!(update::parse_version(""), None);
}

#[test]
fn notice_only_for_newer_release() {
    let dir = tempfile::tempdir().unwrap();
    let text = notice("0.9.1", dir.path(), || Some("v0.10.0".into())).unwrap();
    assert!(text.contains("0.10.0") && text.contains("0.9.1"), "{text}");
    assert!(text.ends_with(&format!("Run: {}", update::command("v0.10.0"))), "{text}");
    assert_eq!(notice("0.10.0", dir.path(), || Some("v0.10.0".into())), None);
    assert_eq!(notice("0.0.0.dev0", dir.path(), || Some("v0.10.0".into())), None);
}

#[test]
fn fresh_release_beats_recent_cache() {
    let dir = tempfile::tempdir().unwrap();
    write_cache(dir.path(), "v0.3.0");
    assert!(notice("0.3.1", dir.path(), || Some("v0.3.2".into())).unwrap().contains("0.3.2"));
    assert_eq!(update::cached_latest(dir.path()).as_deref(), Some("v0.3.2"));
    // The cache keeps Python's layout, so either version reads the other's.
    let cache: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.path().join("update-check.json")).unwrap()).unwrap();
    assert!(cache["checked"].is_f64());
    assert_eq!(cache.as_object().unwrap().keys().collect::<Vec<_>>(), ["checked", "latest"]);
}

#[test]
fn github_failure_falls_back_to_cache() {
    // `None` is fetch_latest's answer to a non-200 such as a 403 rate limit; a panic stands in for an exception.
    let failures: [fn() -> Option<String>; 2] = [|| None, || panic!("offline")];
    for fetch in failures {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(notice("0.2.3", dir.path(), fetch), None); // no cache yet: silent
        write_cache(dir.path(), "v1.0.0");
        assert!(notice("0.2.3", dir.path(), fetch).unwrap().contains("1.0.0"));
        assert_eq!(update::cached_latest(dir.path()).as_deref(), Some("v1.0.0")); // failure does not overwrite the cache
    }
}

#[test]
fn startup_waits_at_most_the_timeout() {
    let dir = tempfile::tempdir().unwrap();
    write_cache(dir.path(), "v1.0.0");
    let start = Instant::now();
    let slow: fn() -> Option<String> = || {
        std::thread::sleep(Duration::from_secs(3));
        None
    };
    let latest = update::latest_within_timeout(dir.path(), Duration::from_millis(200), slow);
    assert!(start.elapsed() < Duration::from_secs(1));
    assert_eq!(latest.as_deref(), Some("v1.0.0")); // slow GitHub: last known value
}

#[test]
fn upgrade_command_matches_install() {
    let shown = |install| update::upgrade_command(install, "v9.0.0", 1).0;
    assert_eq!(shown(Install::Cargo), SOURCE);
    assert_eq!(shown(Install::InstallSh), format!("curl -fsSL {RAW_URL}/install.sh | bash"));
    assert_eq!(shown(Install::WindowsZip), format!("irm {RAW_URL}/install.ps1 | iex"));
    assert_eq!(shown(Install::Archive), format!("{REPO_URL}/releases/latest"));
    assert!(update::upgrade_command(Install::Archive, "v9.0.0", 1).1.is_empty(), "nothing to run");
    assert_eq!(update::newer_release_for(Install::Nix, "0.2.3", || panic!("Nix asks no one")), None);
    assert_eq!(
        update::newer_release_for(Install::InstallSh, "0.2.3", || Some("v9.0.0".into())).as_deref(),
        Some("v9.0.0")
    );
}

#[test]
fn odd_release_json_is_silent() {
    let server = Server::start(|seen| match seen.path.as_str() {
        "/list" => Reply::new(200, r#"["not", "a", "dict"]"#),
        "/text" => Reply::new(200, r#""text""#),
        "/null" => Reply::new(200, "null"),
        "/number" => Reply::new(200, r#"{"tag_name": 5}"#),
        "/broken" => Reply::new(200, "{"),
        "/limited" => Reply::new(403, r#"{"tag_name": "v9.9.9"}"#),
        _ => Reply::new(200, r#"{"tag_name": "v1.2.3", "name": "x"}"#),
    });
    for path in ["/list", "/text", "/null", "/number", "/broken", "/limited"] {
        assert_eq!(update::fetch_tag(&format!("{}{path}", server.url)), None, "{path}");
    }
    assert_eq!(update::fetch_tag(&format!("{}/ok", server.url)).as_deref(), Some("v1.2.3"));
    assert!(server.requests().iter().all(|r| r.header("Accept") == Some("application/vnd.github+json")));
}

#[test]
fn odd_cache_entry_is_silent() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("update-check.json"), r#"{"checked": 1000.0, "latest": 5}"#).unwrap();
    assert_eq!(update::latest_version(dir.path(), &|| None), None);
    std::fs::write(dir.path().join("update-check.json"), r#"["v1.0.0"]"#).unwrap();
    assert_eq!(update::latest_version(dir.path(), &|| None), None);
}

// --- running the update --------------------------------------------------

#[test]
fn upgrade_runs_what_the_notice_shows() {
    let (command, argv) = update::upgrade_command(Install::InstallSh, "v9.0.0", 1);
    assert_eq!(command, format!("curl -fsSL {RAW_URL}/install.sh | bash"));
    assert_eq!(argv, ["bash", "-c", &format!("set -o pipefail; {command}")]);
    #[cfg(unix)]
    {
        // A failed download fails the update instead of bash running empty input.
        let failing = argv[2].replace(&command, "false | bash");
        assert_eq!(update::run(&["bash".into(), "-c".into(), failing], false), 1);
    }
    for install in [Install::Cargo, Install::Nix] {
        let (command, argv) = update::upgrade_command(install, "v9.0.0", 1);
        assert_eq!(command, SOURCE);
        assert_eq!(argv, SOURCE.split(' ').collect::<Vec<_>>());
    }
    #[cfg(unix)]
    assert_eq!(update::run(&["sh".into(), "-c".into(), "exit 0".into()], false), 0);
}

#[cfg(unix)]
#[test]
fn upgrade_reports_the_installer_exit_code() {
    assert_eq!(update::run(&["sh".into(), "-c".into(), "exit 3".into()], false), 3);
}

#[test]
fn upgrade_without_the_tool_fails_instead_of_crashing() {
    let missing = ["/nonexistent/aniworld-installer".to_string()];
    assert_eq!(update::run(&missing, false), 127);
    assert_eq!(update::run(&missing, true), 127);
    assert_eq!(update::run(&[], false), 127);
}

#[test]
fn windows_upgrade_starts_after_this_process_exits() {
    // install.ps1 replaces the folder the exe runs from, which Windows keeps locked.
    let (command, argv) = update::upgrade_command(Install::WindowsZip, "v9.0.0", 4242);
    assert_eq!(argv[..3], ["powershell", "-NoProfile", "-Command"]);
    let script = argv.last().unwrap();
    assert!(script.starts_with("Wait-Process -Id 4242 "), "{script}");
    assert!(script.ends_with(&format!("irm {RAW_URL}/install.ps1 | iex")));
    assert!(script.ends_with(&command));
    #[cfg(unix)]
    {
        // Handed off: not waited for.
        let start = Instant::now();
        assert_eq!(update::run(&["sh".into(), "-c".into(), "sleep 3".into()], true), 0);
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}

// --- how this binary was installed -------------------------------------------

#[test]
fn detects_install_sh_under_the_xdg_data_dir() {
    let home = Path::new("/home/u");
    let exe = Path::new("/home/u/.local/share/aniworld-cli/aniworld-cli");
    assert_eq!(update::detect_install(exe, false, &env_of(&[]), home), Install::InstallSh);
    let custom = Path::new("/data/aniworld-cli/bin/aniworld-cli");
    assert_eq!(update::detect_install(custom, false, &env_of(&[("XDG_DATA_HOME", "/data")]), home), Install::InstallSh);
    // A relative XDG_DATA_HOME is invalid: the default applies.
    assert_eq!(update::detect_install(exe, false, &env_of(&[("XDG_DATA_HOME", "data")]), home), Install::InstallSh);
    assert_eq!(update::detect_install(exe, false, &env_of(&[("XDG_DATA_HOME", "/data")]), home), Install::Cargo);
}

#[test]
fn detects_nix_and_cargo() {
    let (home, env) = (Path::new("/home/u"), env_of(&[]));
    let nix = Path::new("/nix/store/abc-aniworld-cli-0.5.0/bin/aniworld-cli");
    assert_eq!(update::detect_install(nix, false, &env, home), Install::Nix);
    let cargo = Path::new("/home/u/.cargo/bin/aniworld-cli");
    assert_eq!(update::detect_install(cargo, false, &env, home), Install::Cargo);
    let sibling = Path::new("/home/u/.local/share/aniworld-cli-old/aniworld-cli");
    assert_eq!(update::detect_install(sibling, false, &env, home), Install::Cargo);
}

#[cfg(unix)]
#[test]
fn detects_install_sh_through_a_symlinked_home() {
    let tmp = tempfile::tempdir().unwrap();
    let real = tmp.path().join("real");
    let app = real.join(".local/share/aniworld-cli");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(app.join("aniworld-cli"), b"").unwrap();
    let link = tmp.path().join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let exe = std::fs::canonicalize(link.join(".local/share/aniworld-cli/aniworld-cli")).unwrap();
    assert_eq!(update::detect_install(&exe, false, &env_of(&[]), &link), Install::InstallSh);
}

#[test]
fn detects_the_windows_zip_case_insensitively() {
    let home = Path::new(r"C:\Users\U");
    let env = env_of(&[("LOCALAPPDATA", r"C:\Users\U\AppData\Local")]);
    let zip = |exe: &str| update::detect_install(&PathBuf::from(exe), true, &env, home);
    assert_eq!(zip(r"C:\Users\U\AppData\Local\aniworld-cli\aniworld-cli.exe"), Install::WindowsZip);
    assert_eq!(zip(r"c:\users\u\appdata\local\ANIWORLD-CLI\aniworld-cli.exe"), Install::WindowsZip);
    assert_eq!(zip(r"\\?\C:\Users\U\AppData\Local\aniworld-cli\aniworld-cli.exe"), Install::WindowsZip);
    assert_eq!(zip(r"C:\Users\U\.cargo\bin\aniworld-cli.exe"), Install::Cargo);
    assert_eq!(zip(r"C:\Users\U\AppData\Local\aniworld-cli-old\aniworld-cli.exe"), Install::Cargo);
    let unset = update::detect_install(Path::new(r"C:\x\aniworld-cli.exe"), true, &env_of(&[]), home);
    assert_eq!(unset, Install::Cargo);
}

#[test]
fn detects_an_unpacked_release_archive_by_its_fzf() {
    let tmp = tempfile::tempdir().unwrap();
    // Canonical like the real exe path (Windows temp dirs may be 8.3 short names).
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let home = root.join("home");
    let local = root.join("Local");
    let install_sh = home.join(".local").join("share").join("aniworld-cli");
    let zip = local.join("aniworld-cli");
    let unpacked = root.join("Downloads").join("aniworld-cli-linux-x86_64");
    let bare = root.join("bin");
    for dir in [&install_sh, &zip, &unpacked, &bare] {
        std::fs::create_dir_all(dir).unwrap();
    }
    for dir in [&install_sh, &zip, &unpacked] {
        std::fs::write(dir.join("fzf"), b"").unwrap();
        std::fs::write(dir.join("fzf.exe"), b"").unwrap();
    }
    let unix = |exe: PathBuf| update::detect_install(&exe, false, &env_of(&[]), &home);
    assert_eq!(unix(unpacked.join("aniworld-cli")), Install::Archive);
    assert_eq!(unix(install_sh.join("aniworld-cli")), Install::InstallSh);
    assert_eq!(unix(bare.join("aniworld-cli")), Install::Cargo);
    let vars = [("LOCALAPPDATA", local.to_str().unwrap())];
    let env = env_of(&vars);
    let windows = |exe: PathBuf| update::detect_install(&exe, true, &env, &home);
    assert_eq!(windows(unpacked.join("aniworld-cli.exe")), Install::Archive);
    assert_eq!(windows(zip.join("aniworld-cli.exe")), Install::WindowsZip);
    assert_eq!(windows(bare.join("aniworld-cli.exe")), Install::Cargo);
    let unset = update::detect_install(&unpacked.join("aniworld-cli.exe"), true, &env_of(&[]), &home);
    assert_eq!(unset, Install::Archive);
}
