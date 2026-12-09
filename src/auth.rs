//! Optional login with the user's own aniworld.to `remember_token` cookie.
//! Port of `aniworld_cli/auth.py`. The token is stored as `token` in the state
//! directory (0600 on POSIX); `ANIWORLD_TOKEN` overrides it. It is never
//! printed in full, only masked by `mask_token`.

use std::io::{self, Write};
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use base64::Engine;
use regex::Regex;

pub const COOKIE_NAME: &str = "remember_token";

/// Shown token: a fixed run of asterisks, then at most the last 5 characters.
const MASK: &str = "********************";
const SHOWN_CHARS: usize = 5;

fn strip_quotes(value: &str) -> &str {
    let value = value.trim();
    match value.chars().next() {
        Some(q @ ('"' | '\'')) if value.len() >= 2 && value.ends_with(q) => value[1..value.len() - 1].trim(),
        _ => value,
    }
}

/// Clean up a pasted token: line breaks, surrounding whitespace and quotes, a
/// leading `remember_token=` / `remember_token:`, anything after `;`.
/// Percent escapes like `%3D` are kept.
pub fn normalize_token(raw: &str) -> String {
    let value = raw.replace(['\r', '\n'], "");
    let prefix = Regex::new(r"(?i)^remember_token\s*[=:]\s*").expect("valid regex");
    let value = prefix.replace(strip_quotes(&value), "");
    let value = value.split(';').next().unwrap_or("");
    strip_quotes(value).to_string()
}

/// The i18n key saying why `token` is unusable (`login_empty`, `login_invalid`), or None.
pub fn validate_token(token: &str) -> Option<&'static str> {
    if token.is_empty() {
        Some("login_empty")
    } else if token.chars().any(char::is_whitespace) {
        Some("login_invalid")
    } else {
        None
    }
}

/// Python `urllib.parse.unquote` to bytes: `%XX` decoded, anything else kept.
fn percent_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes.get(i + 1..i + 3).filter(|h| bytes[i] == b'%' && h.iter().all(u8::is_ascii_hexdigit));
        match hex {
            Some(h) => {
                out.push(u8::from_str_radix(std::str::from_utf8(h).unwrap_or("0"), 16).unwrap_or(0));
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    out
}

/// The `mac` field of a Laravel encrypted cookie (URL-decoded, strict base64, JSON), or None.
pub fn laravel_mac(token: &str) -> Option<String> {
    // Every Laravel cookie ends in the same characters (base64 of `"tag":""}`); the per-token HMAC tells them apart.
    let decoded = base64::engine::general_purpose::STANDARD.decode(percent_decode(token)).ok()?;
    match serde_json::from_slice::<serde_json::Value>(&decoded).ok()?.get("mac")? {
        serde_json::Value::String(mac) => Some(mac.clone()),
        _ => None,
    }
}

/// 20 asterisks plus at most the last 5 characters of the mac (else of the token);
/// nothing shown for 5 characters or fewer.
pub fn mask_token(token: &str) -> String {
    let mac = laravel_mac(token).filter(|m| !m.is_empty());
    let chars: Vec<char> = mac.as_deref().unwrap_or(token).chars().collect();
    if chars.len() <= SHOWN_CHARS {
        return MASK.to_string();
    }
    format!("{MASK}{}", chars[chars.len() - SHOWN_CHARS..].iter().collect::<String>())
}

/// Some(true) for a logged-in page, Some(false) for an anonymous one, None if unclear.
pub fn is_logged_in(html: &str) -> Option<bool> {
    // Logged-in pages link (or post) to /logout; anonymous ones link to /login and never mention logout.
    let logout = Regex::new(r"(?i)/logout\b").expect("valid regex");
    let login = Regex::new(r#"(?i)href\s*=\s*["'][^"']*/login\b"#).expect("valid regex");
    if logout.is_match(html) {
        Some(true)
    } else if login.is_match(html) && !html.to_lowercase().contains("logout") {
        Some(false)
    } else {
        None
    }
}

/// Ask the site whether `token` logs in, with a fresh client that carries only
/// this token. None when the site is unreachable, blocked, not 200 or unclear.
pub fn check_token(base_url: &str, user_agent: &str, token: &str) -> Option<bool> {
    let resp = crate::http::Client::new(base_url, user_agent, Some(token)).get(base_url, &[]).ok()?;
    if resp.status != 200 {
        return None;
    }
    is_logged_in(&resp.text)
}

pub fn token_file(state_dir: &Path) -> PathBuf {
    state_dir.join("token")
}

/// `env_token` (the value of ANIWORLD_TOKEN, normalized) if non-empty, else the saved token.
pub fn load_token(env_token: Option<&str>, state_dir: &Path) -> Option<String> {
    let env = normalize_token(env_token.unwrap_or(""));
    if env.is_empty() { saved_token(state_dir) } else { Some(env) }
}

/// The token from the token file only (normalized), or None.
pub fn saved_token(state_dir: &Path) -> Option<String> {
    let token = normalize_token(&std::fs::read_to_string(token_file(state_dir)).ok()?);
    (!token.is_empty()).then_some(token)
}

/// Write the normalized token, created 0600 on POSIX (also fixes an existing file's mode).
pub fn save_token(state_dir: &Path, token: &str) -> io::Result<PathBuf> {
    let path = token_file(state_dir);
    std::fs::create_dir_all(state_dir)?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    // Created 0600 from the start so the token is never world-readable. On
    // Windows the file inherits the ACL of %APPDATA%, which is user-only by default.
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(&path)?;
    // An existing file keeps its old mode otherwise.
    #[cfg(unix)]
    file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    file.write_all(normalize_token(token).as_bytes())?;
    Ok(path)
}

/// Remove the token file; whether one existed.
pub fn delete_token(state_dir: &Path) -> bool {
    std::fs::remove_file(token_file(state_dir)).is_ok()
}
