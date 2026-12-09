//! mpv detection and launch (argv list, no shell). Port of `aniworld_cli/player.py`.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::models::Stream;

/// No usable mpv; carries the install hint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerNotFound(pub String);

/// mpv to use: `explicit` (`--player`, a path or a name on PATH) wins, then the
/// mpv bundled next to this executable (`<exe dir>/mpv/mpv.exe` in the Windows
/// zip), then `mpv` from PATH.
pub fn find_mpv(explicit: Option<&str>) -> Option<PathBuf> {
    let exe_dir = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
    find_mpv_in(explicit, exe_dir.as_deref(), which)
}

/// `find_mpv` with this executable's directory and the PATH lookup passed in.
pub fn find_mpv_in(
    explicit: Option<&str>,
    exe_dir: Option<&Path>,
    which: impl Fn(&str) -> Option<PathBuf>,
) -> Option<PathBuf> {
    if let Some(explicit) = explicit.filter(|e| !e.is_empty()) {
        return which(explicit).or_else(|| is_executable(Path::new(explicit)).then(|| PathBuf::from(explicit)));
    }
    exe_dir.and_then(bundled_mpv).or_else(|| which("mpv"))
}

/// `<exe_dir>/mpv/mpv.exe` (or `mpv/mpv` off Windows) if it is a file.
pub fn bundled_mpv(exe_dir: &Path) -> Option<PathBuf> {
    let path = exe_dir.join("mpv").join(if cfg!(windows) { "mpv.exe" } else { "mpv" });
    path.is_file().then_some(path)
}

/// Python `shutil.which`: a name with a directory part is checked as is,
/// a bare name is searched on PATH (with PATHEXT on Windows).
pub(crate) fn which(name: &str) -> Option<PathBuf> {
    let exts: Vec<String> = if cfg!(windows) {
        let pathext = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD;.VBS;.JS;.WS;.MSC".into());
        pathext.split(';').filter(|e| !e.is_empty()).map(String::from).collect()
    } else {
        Vec::new()
    };
    which_in(name, &std::env::var_os("PATH").unwrap_or_default(), &exts)
}

fn which_in(name: &str, path: &OsStr, exts: &[String]) -> Option<PathBuf> {
    let lower = name.to_lowercase();
    let mut names = Vec::new();
    if exts.is_empty() || exts.iter().any(|e| lower.ends_with(&e.to_lowercase())) {
        names.push(name.to_string());
    }
    names.extend(exts.iter().map(|e| format!("{name}{e}")));
    let dirs: Vec<PathBuf> = if Path::new(name).parent().is_some_and(|p| !p.as_os_str().is_empty()) {
        vec![PathBuf::new()]
    } else {
        std::env::split_paths(path).collect()
    };
    dirs.iter().flat_map(|dir| names.iter().map(move |n| dir.join(n))).find(|p| is_executable(p))
}

pub(crate) fn is_executable(path: &Path) -> bool {
    let Ok(meta) = path.metadata() else { return false };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    meta.is_file()
}

/// OS-appropriate install hint (`mpv_hint_windows` / `mpv_hint_linux`).
pub fn install_hint() -> String {
    crate::t!(if cfg!(windows) { "mpv_hint_windows" } else { "mpv_hint_linux" })
}

/// Split `--mpv-args` into argv tokens: POSIX shell rules when `posix`, else
/// Python `shlex.split(posix=False)` rules (backslashes kept); then strip one
/// layer of quotes from each token, also in the `name="value"` form.
pub fn split_args(value: Option<&str>, posix: bool) -> Vec<String> {
    let Some(value) = value.filter(|v| !v.is_empty()) else { return Vec::new() };
    let tokens = if posix {
        // Python raises on an unclosed quote; hand mpv the words instead so it reports them.
        split_posix(value).unwrap_or_else(|| value.split_whitespace().map(String::from).collect())
    } else {
        split_non_posix(value)
    };
    tokens.iter().map(|t| unquote(t)).collect()
}

/// Python `shlex.split(s)`: whitespace separates, a backslash escapes the next
/// character, `'...'` is literal, inside `"..."` a backslash escapes only `"` and
/// `\`; no comments. None on an unclosed quote or a trailing backslash (Python raises).
fn split_posix(value: &str) -> Option<Vec<String>> {
    let mut tokens = Vec::new();
    // Some once a word has started, so `''` still yields an empty argument.
    let mut token: Option<String> = None;
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' | '\r' | '\n' => tokens.extend(token.take()),
            '\\' => token.get_or_insert_default().push(chars.next()?),
            '\'' => {
                let word = token.get_or_insert_default();
                loop {
                    match chars.next()? {
                        '\'' => break,
                        c => word.push(c),
                    }
                }
            }
            '"' => {
                let word = token.get_or_insert_default();
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => {
                            let next = chars.next()?;
                            if next != '"' && next != '\\' {
                                word.push('\\');
                            }
                            word.push(next);
                        }
                        c => word.push(c),
                    }
                }
            }
            c => token.get_or_insert_default().push(c),
        }
    }
    tokens.extend(token);
    Some(tokens)
}

/// Python `shlex.split(s, posix=False)`: whitespace separates, a token that
/// starts with a quote ends at the closing quote (kept), quotes inside a word
/// are plain characters, backslashes are literal. An unclosed quote runs to the end.
fn split_non_posix(value: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut token = String::new();
    let mut quote: Option<char> = None;
    for c in value.chars() {
        match quote {
            Some(q) => {
                token.push(c);
                if c == q {
                    tokens.push(std::mem::take(&mut token));
                    quote = None;
                }
            }
            None if " \t\r\n".contains(c) => {
                if !token.is_empty() {
                    tokens.push(std::mem::take(&mut token));
                }
            }
            None => {
                if token.is_empty() && (c == '"' || c == '\'') {
                    quote = Some(c);
                }
                token.push(c);
            }
        }
    }
    if !token.is_empty() {
        tokens.push(token);
    }
    tokens
}

fn quoted(s: &str) -> Option<&str> {
    let first = s.chars().next()?;
    (s.len() >= 2 && (first == '"' || first == '\'') && s.ends_with(first)).then(|| &s[1..s.len() - 1])
}

/// Strip one layer of quotes from one token. `posix=False` keeps them, and for
/// `--script-opts="a=b,c=d"` they sit inside the token, after the `=`.
fn unquote(token: &str) -> String {
    if let Some(inner) = quoted(token) {
        return inner.to_string();
    }
    if let Some((name, value)) = token.split_once('=')
        && let Some(inner) = quoted(value)
    {
        return format!("{name}={inner}");
    }
    token.to_string()
}

/// The mpv argv: path, `--no-terminal`, `--user-agent=` (pulled out of the
/// headers), `--http-header-fields=K: V,...`, `--force-media-title=`, `extra`, URL.
pub fn build_command(mpv: &Path, stream: &Stream, title: Option<&str>, extra: &[String]) -> Vec<String> {
    let mut cmd = vec![mpv.to_string_lossy().into_owned(), "--no-terminal".to_string()];
    // ffmpeg always sends a User-Agent of its own; a second one in the header list is a duplicate some CDNs reject.
    let user_agent = stream.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("user-agent"));
    if let Some((_, ua)) = user_agent.filter(|(_, v)| !v.is_empty()) {
        cmd.push(format!("--user-agent={ua}"));
    }
    let fields: Vec<String> = stream
        .headers
        .iter()
        .filter(|(k, _)| !k.eq_ignore_ascii_case("user-agent"))
        .map(|(k, v)| format!("{k}: {v}"))
        .collect();
    if !fields.is_empty() {
        cmd.push(format!("--http-header-fields={}", fields.join(",")));
    }
    if let Some(title) = title.filter(|t| !t.is_empty()) {
        cmd.push(format!("--force-media-title={title}"));
    }
    cmd.extend(extra.iter().cloned());
    cmd.push(stream.url.clone());
    cmd
}

/// Launch mpv for `stream` and wait; mpv's exit code.
pub fn play(
    stream: &Stream,
    mpv_path: Option<&str>,
    title: Option<&str>,
    extra: &[String],
) -> Result<i32, PlayerNotFound> {
    let mpv = find_mpv(mpv_path).ok_or_else(|| PlayerNotFound(install_hint()))?;
    let cmd = build_command(&mpv, stream, title, extra);
    let mut child = Command::new(&mpv).args(&cmd[1..]).spawn().map_err(|_| PlayerNotFound(install_hint()))?;
    // For the Ctrl+C handler; cleared while `child` still holds the process handle.
    *crate::term::lock(&crate::term::PLAYER) = child.id();
    let status = child.wait();
    *crate::term::lock(&crate::term::PLAYER) = 0;
    let status = status.map_err(|_| PlayerNotFound(install_hint()))?;
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        // Python's returncode: minus the signal number when mpv was killed.
        if let Some(signal) = status.signal() {
            return Ok(-signal);
        }
    }
    Ok(status.code().unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_posix_split_matches_python() {
        // Values from Python 3.13 shlex.split(s, posix=False).
        let cases: &[(&str, &[&str])] = &[
            (r#"--title="a b" x"#, &[r#"--title="a"#, r#"b""#, "x"]),
            (r#""a b"c"#, &[r#""a b""#, "c"]),
            (r#""a""b""#, &[r#""a""#, r#""b""#]),
            (r"C:\mpv\x 'q r'", &[r"C:\mpv\x", "'q r'"]),
            ("  \t a\r\nb  ", &["a", "b"]),
            (r#"x="unclosed"#, &[r#"x="unclosed"#]),
        ];
        for (input, expected) in cases {
            assert_eq!(split_non_posix(input), *expected, "{input}");
        }
    }

    #[test]
    fn posix_split_matches_python() {
        // Values from Python 3.13 shlex.split(s).
        let cases: &[(&str, &[&str])] = &[
            ("--sub-color #FFFF00 --fs", &["--sub-color", "#FFFF00", "--fs"]),
            ("#comment x", &["#comment", "x"]),
            (r"\#x", &["#x"]),
            ("a\rb", &["a", "b"]),
            ("a\r\nb\tc", &["a", "b", "c"]),
            ("a\u{a0}b a\x0bb", &["a\u{a0}b", "a\x0bb"]),
            (r#""\$HOME""#, &[r"\$HOME"]),
            (r#""a\nb""#, &[r"a\nb"]),
            (r#""\`x\`""#, &[r"\`x\`"]),
            (r#""a\"b" "a\\b""#, &[r#"a"b"#, r"a\b"]),
            (r"'a\b'", &[r"a\b"]),
            (r#"a\ b a\\b a\"b"#, &["a b", r"a\b", r#"a"b"#]),
            ("a\\\nb", &["a\nb"]),
            (r#"a '' b """#, &["a", "", "b", ""]),
            (r#"x"y z"w"#, &["xy zw"]),
            (r#""a'b" 'a"b'"#, &["a'b", r#"a"b"#]),
            (r#"--title="My Show" --fs"#, &["--title=My Show", "--fs"]),
        ];
        for (input, expected) in cases {
            assert_eq!(split_posix(input).expect(input), *expected, "{input:?}");
        }
        // Python raises ValueError for these.
        for input in [r#""unclosed"#, "a'b", "trail\\", r#""esc\"#] {
            assert_eq!(split_posix(input), None, "{input:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn which_finds_executables_on_the_given_path() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let make = |name: &str, mode: u32| {
            let p = dir.path().join(name);
            std::fs::write(&p, b"").unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
            p
        };
        let tool = make("tool", 0o755);
        make("plain", 0o644);
        let win = make("app.EXE", 0o755);
        let path = std::env::join_paths(["/nonexistent", dir.path().to_str().unwrap()]).unwrap();
        assert_eq!(which_in("tool", &path, &[]), Some(tool.clone()));
        assert_eq!(which_in("plain", &path, &[]), None);
        assert_eq!(which_in("missing", &path, &[]), None);
        assert_eq!(which_in(tool.to_str().unwrap(), OsStr::new(""), &[]), Some(tool));
        let exts = [".COM".to_string(), ".EXE".to_string()];
        assert_eq!(which_in("app", &path, &exts), Some(win.clone()));
        assert_eq!(which_in("app.EXE", &path, &exts), Some(win));
    }
}
