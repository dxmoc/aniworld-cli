//! mpv detection and launch (argv list, no shell). Port of `aniworld_cli/player.py`.

use std::path::{Path, PathBuf};

use crate::models::Stream;

/// No usable mpv; carries the install hint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerNotFound(pub String);

/// mpv to use: `explicit` (`--player`, a path or a name on PATH) wins, then the
/// mpv bundled next to this executable (`<exe dir>/mpv/mpv.exe` in the Windows
/// zip), then `mpv` from PATH.
pub fn find_mpv(explicit: Option<&str>) -> Option<PathBuf> {
    let _ = explicit;
    todo!()
}

/// `<exe_dir>/mpv/mpv.exe` (or `mpv/mpv` off Windows) if it is a file.
pub fn bundled_mpv(exe_dir: &Path) -> Option<PathBuf> {
    let _ = exe_dir;
    todo!()
}

/// OS-appropriate install hint (`mpv_hint_windows` / `mpv_hint_linux`).
pub fn install_hint() -> String {
    todo!()
}

/// Split `--mpv-args` into argv tokens: POSIX shell rules when `posix`, else
/// Python `shlex.split(posix=False)` rules (backslashes kept); then strip one
/// layer of quotes from each token, also in the `name="value"` form.
pub fn split_args(value: Option<&str>, posix: bool) -> Vec<String> {
    let _ = (value, posix);
    todo!()
}

/// The mpv argv: path, `--no-terminal`, `--user-agent=` (pulled out of the
/// headers), `--http-header-fields=K: V,...`, `--force-media-title=`, `extra`, URL.
pub fn build_command(mpv: &Path, stream: &Stream, title: Option<&str>, extra: &[String]) -> Vec<String> {
    let _ = (mpv, stream, title, extra);
    todo!()
}

/// Launch mpv for `stream` and wait; mpv's exit code.
pub fn play(stream: &Stream, mpv_path: Option<&str>, title: Option<&str>, extra: &[String]) -> Result<i32, PlayerNotFound> {
    let _ = (stream, mpv_path, title, extra);
    todo!()
}
