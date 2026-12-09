//! Tell the user when a newer release is out on GitHub, and run the update.
//! Port of `aniworld_cli/update.py`. Asks GitHub on every start in a background
//! thread that startup waits for at most `TIMEOUT`; the last answer is cached
//! in `update-check.json` next to the state. Failures are silent.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

pub const RAW_URL: &str = "https://raw.githubusercontent.com/dxmoc/aniworld-cli/main";
pub const LATEST_URL: &str = "https://api.github.com/repos/dxmoc/aniworld-cli/releases/latest";
pub const REPO_URL: &str = "https://github.com/dxmoc/aniworld-cli";
pub const TIMEOUT: Duration = Duration::from_millis(1500);

/// How this binary was installed, which decides the update command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Install {
    /// install.sh: the binary lives in `$XDG_DATA_HOME/aniworld-cli` (or `~/.local/share/aniworld-cli`).
    InstallSh,
    /// install.ps1: the binary lives in `%LOCALAPPDATA%\aniworld-cli`.
    WindowsZip,
    /// A release archive unpacked anywhere else (fzf next to the binary): nothing to run, only the download page.
    Archive,
    /// A Nix store path: updates go through Nix, no check at all.
    Nix,
    /// Anything else, e.g. `cargo install`.
    Cargo,
}

/// `"v0.2.4"` -> `[0, 2, 4]`; None unless every dot-separated part is digits.
pub fn parse_version(text: &str) -> Option<Vec<u64>> {
    let digits = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
    text.trim().trim_start_matches('v').split('.').map(|p| if digits(p) { p.parse().ok() } else { None }).collect()
}

/// Classify `exe` (the canonical path of this binary) for an OS and environment
/// (`env` treats empty as unset; `home` is the user's home).
pub fn detect_install(exe: &Path, windows: bool, env: &dyn Fn(&str) -> Option<String>, home: &Path) -> Install {
    // Release archives ship fzf next to the binary; the installers' folders have it too, so they are checked first.
    let fzf = if windows { "fzf.exe" } else { "fzf" };
    let other =
        || if exe.parent().is_some_and(|dir| dir.join(fzf).is_file()) { Install::Archive } else { Install::Cargo };
    if windows {
        let Some(base) = env("LOCALAPPDATA") else { return other() };
        let base = PathBuf::from(base).join("aniworld-cli");
        let base = std::fs::canonicalize(&base).unwrap_or(base);
        // Windows paths compare case-insensitively, and canonicalize() adds a \\?\ prefix.
        let norm = |p: &Path| {
            let p = p.to_string_lossy().replace('/', "\\").to_lowercase();
            p.strip_prefix(r"\\?\").unwrap_or(&p).trim_end_matches('\\').to_string()
        };
        return if norm(exe).starts_with(&(norm(&base) + "\\")) { Install::WindowsZip } else { other() };
    }
    if exe.starts_with("/nix/store") {
        return Install::Nix;
    }
    // has_root, not is_absolute: the same on Unix, and on a Windows host "/x" still counts (tests).
    let data = env("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.has_root());
    let base = data.unwrap_or_else(|| home.join(".local").join("share")).join("aniworld-cli");
    // The exe path is canonical, so a symlinked home must be resolved too.
    let base = std::fs::canonicalize(&base).unwrap_or(base);
    if exe.starts_with(&base) { Install::InstallSh } else { other() }
}

/// The install kind of the running binary.
pub fn current_install() -> Install {
    let exe = std::env::current_exe().and_then(std::fs::canonicalize).unwrap_or_default();
    detect_install(&exe, cfg!(windows), &crate::config::env_var, &crate::state::home_dir())
}

/// The command to show and the argv that runs it:
/// InstallSh: `curl -fsSL {RAW_URL}/install.sh | bash`, argv `bash -c "set -o pipefail; <command>"`;
/// WindowsZip: `irm {RAW_URL}/install.ps1 | iex`, argv `powershell -NoProfile -Command
///   "Wait-Process -Id <pid> -ErrorAction SilentlyContinue; <command>"` (the folder is locked while we run);
/// Archive: `{REPO_URL}/releases/latest` to download by hand, argv empty;
/// Cargo/Nix: `cargo install --locked --force --git {REPO_URL} --tag <tag>`, argv the same words.
pub fn upgrade_command(install: Install, tag: &str, pid: u32) -> (String, Vec<String>) {
    match install {
        Install::InstallSh => {
            let command = format!("curl -fsSL {RAW_URL}/install.sh | bash");
            // Without pipefail a failed download exits 0: bash runs the empty input.
            let script = format!("set -o pipefail; {command}");
            (command, vec!["bash".into(), "-c".into(), script])
        }
        Install::WindowsZip => {
            let command = format!("irm {RAW_URL}/install.ps1 | iex");
            let script = format!("Wait-Process -Id {pid} -ErrorAction SilentlyContinue; {command}");
            (command, vec!["powershell".into(), "-NoProfile".into(), "-Command".into(), script])
        }
        Install::Archive => (format!("{REPO_URL}/releases/latest"), Vec::new()),
        Install::Cargo | Install::Nix => {
            let argv: Vec<String> =
                ["cargo", "install", "--locked", "--force", "--git", REPO_URL, "--tag", tag].map(String::from).into();
            (argv.join(" "), argv)
        }
    }
}

fn cache_path(state_dir: &Path) -> PathBuf {
    state_dir.join("update-check.json")
}

/// Last release tag GitHub reported (`update-check.json`, key `latest`), or None.
pub fn cached_latest(state_dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(cache_path(state_dir)).ok()?;
    serde_json::from_str::<Value>(&text).ok()?.get("latest")?.as_str().map(String::from)
}

/// `fetch()` (newest tag or None); on success cache it with `checked` (Unix
/// seconds, float) and `latest`; on failure the cached tag.
pub fn latest_version(state_dir: &Path, fetch: &dyn Fn() -> Option<String>) -> Option<String> {
    let Some(latest) = fetch() else { return cached_latest(state_dir) };
    let checked = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    // Spelled like Python's json.dumps so either version reads the other's cache.
    let text = format!("{{\"checked\": {}, \"latest\": {}}}", json!(checked), json!(latest));
    let _ = std::fs::create_dir_all(state_dir).and_then(|_| std::fs::write(cache_path(state_dir), text));
    Some(latest)
}

/// `tag_name` of the latest release from the GitHub API (TIMEOUT, Accept: application/vnd.github+json), or None.
pub fn fetch_latest() -> Option<String> {
    fetch_tag(LATEST_URL)
}

/// `tag_name` from a GitHub release JSON at `url`; None for anything odd.
pub fn fetch_tag(url: &str) -> Option<String> {
    let agent: ureq::Agent =
        ureq::Agent::config_builder().timeout_global(Some(TIMEOUT)).http_status_as_error(false).build().into();
    let mut resp = agent.get(url).header("Accept", "application/vnd.github+json").call().ok()?;
    if resp.status() != 200 {
        return None;
    }
    let text = resp.body_mut().read_to_string().ok()?;
    serde_json::from_str::<Value>(&text).ok()?.get("tag_name")?.as_str().map(String::from)
}

/// `latest_version` in a background thread; after `timeout` give up and use the cache.
pub fn latest_within_timeout(state_dir: &Path, timeout: Duration, fetch: fn() -> Option<String>) -> Option<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let dir = state_dir.to_path_buf();
    std::thread::spawn(move || {
        let _ = tx.send(latest_version(&dir, &fetch));
    });
    rx.recv_timeout(timeout).unwrap_or_else(|_| cached_latest(state_dir))
}

/// Tag of a release newer than `current`, or None (also for Nix installs and unparseable versions).
pub fn newer_release(current: &str, state_dir: &Path) -> Option<String> {
    newer_release_for(current_install(), current, || latest_within_timeout(state_dir, TIMEOUT, fetch_latest))
}

/// `newer_release` with the install kind and the lookup of the latest tag given;
/// `latest` is not called for Nix installs or an unparseable `current`.
pub fn newer_release_for(install: Install, current: &str, latest: impl FnOnce() -> Option<String>) -> Option<String> {
    let mine = parse_version(current)?;
    if install == Install::Nix {
        return None;
    }
    let latest = latest()?;
    (parse_version(&latest)? > mine).then_some(latest)
}

/// The hint for scripts and --no-menu (`update_available`).
pub fn notice(tag: &str, current: &str) -> String {
    crate::t!("update_available", tag.trim_start_matches('v'), current, command(tag))
}

/// The update command as the user would type it, for the running binary.
pub fn command(tag: &str) -> String {
    upgrade_command(current_install(), tag, std::process::id()).0
}

/// Run the update for the running binary: the installer's exit code; on
/// Windows (zip install) start it detached and return 0 (it waits for us to exit);
/// 127 if the tool (bash, powershell, cargo) cannot be started.
pub fn upgrade(tag: &str) -> i32 {
    let install = current_install();
    run(&upgrade_command(install, tag, std::process::id()).1, install == Install::WindowsZip)
}

/// Run `argv` and return its exit code, or 0 as soon as it started when
/// `detached` (it outlives us); 127 if it cannot be started.
pub fn run(argv: &[String], detached: bool) -> i32 {
    let Some((program, args)) = argv.split_first() else { return 127 };
    let mut cmd = Command::new(program);
    cmd.args(args);
    if detached {
        return if cmd.spawn().is_ok() { 0 } else { 127 };
    }
    cmd.status().map(|status| status.code().unwrap_or(1)).unwrap_or(127)
}

/// Whether `upgrade` can update the running binary (not an unpacked release archive).
pub fn can_upgrade() -> bool {
    current_install() != Install::Archive
}

/// Whether `upgrade` hands off to a process that runs after we exit (Windows zip).
pub fn hands_off() -> bool {
    current_install() == Install::WindowsZip
}
