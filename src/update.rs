//! Tell the user when a newer release is out on GitHub, and run the update.
//! Port of `aniworld_cli/update.py`. Asks GitHub on every start in a background
//! thread that startup waits for at most `TIMEOUT`; the last answer is cached
//! in `update-check.json` next to the state. Failures are silent.

use std::path::Path;
use std::time::Duration;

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
    /// A Nix store path: updates go through Nix, no check at all.
    Nix,
    /// Anything else, e.g. `cargo install`.
    Cargo,
}

/// `"v0.2.4"` -> `[0, 2, 4]`; None unless every dot-separated part is digits.
pub fn parse_version(text: &str) -> Option<Vec<u64>> {
    let _ = text;
    todo!()
}

/// Classify `exe` (the canonical path of this binary) for an OS and environment
/// (`env` treats empty as unset; `home` is the user's home).
pub fn detect_install(exe: &Path, windows: bool, env: &dyn Fn(&str) -> Option<String>, home: &Path) -> Install {
    let _ = (exe, windows, env, home);
    todo!()
}

/// The install kind of the running binary.
pub fn current_install() -> Install {
    todo!()
}

/// The command to show and the argv that runs it:
/// InstallSh: `curl -fsSL {RAW_URL}/install.sh | bash`, argv `bash -c <command>`;
/// WindowsZip: `irm {RAW_URL}/install.ps1 | iex`, argv `powershell -NoProfile -Command
///   "Wait-Process -Id <pid> -ErrorAction SilentlyContinue; <command>"` (the folder is locked while we run);
/// Cargo/Nix: `cargo install --locked --force --git {REPO_URL} --tag <tag>`, argv the same words.
pub fn upgrade_command(install: Install, tag: &str, pid: u32) -> (String, Vec<String>) {
    let _ = (install, tag, pid);
    todo!()
}

/// Last release tag GitHub reported (`update-check.json`, key `latest`), or None.
pub fn cached_latest(state_dir: &Path) -> Option<String> {
    let _ = state_dir;
    todo!()
}

/// `fetch()` (newest tag or None); on success cache it with `checked` (Unix
/// seconds, float) and `latest`; on failure the cached tag.
pub fn latest_version(state_dir: &Path, fetch: &dyn Fn() -> Option<String>) -> Option<String> {
    let _ = (state_dir, fetch);
    todo!()
}

/// `tag_name` of the latest release from the GitHub API (TIMEOUT, Accept: application/vnd.github+json), or None.
pub fn fetch_latest() -> Option<String> {
    todo!()
}

/// `latest_version` in a background thread; after `timeout` give up and use the cache.
pub fn latest_within_timeout(state_dir: &Path, timeout: Duration, fetch: fn() -> Option<String>) -> Option<String> {
    let _ = (state_dir, timeout, fetch);
    todo!()
}

/// Tag of a release newer than `current`, or None (also for Nix installs and unparseable versions).
pub fn newer_release(current: &str, state_dir: &Path) -> Option<String> {
    let _ = (current, state_dir);
    todo!()
}

/// The hint for scripts and --no-menu (`update_available`).
pub fn notice(tag: &str, current: &str) -> String {
    let _ = (tag, current);
    todo!()
}

/// The update command as the user would type it, for the running binary.
pub fn command(tag: &str) -> String {
    let _ = tag;
    todo!()
}

/// Run the update for the running binary: the installer's exit code; on
/// Windows (zip install) start it detached and return 0 (it waits for us to exit);
/// 127 if the tool (bash, powershell, cargo) cannot be started.
pub fn upgrade(tag: &str) -> i32 {
    let _ = tag;
    todo!()
}

/// Whether `upgrade` hands off to a process that runs after we exit (Windows zip).
pub fn hands_off() -> bool {
    current_install() == Install::WindowsZip
}
