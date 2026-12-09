//! Port of the token tests in test_m17_login.py: storage, normalization,
//! where the file lives, the check against the site and masking.

mod common;

use std::path::{Path, PathBuf};

use aniworld_cli::auth;
use aniworld_cli::state::state_dir_for;
use base64::Engine;
use common::{Reply, Server};

const TOKEN: &str = "s3cr3t-remember-token-value";
const ENC: &str = "eyJpdiI6IkFiQyJ9%3D%3D";
const MASK: &str = "********************";
const LOGGED_IN_HTML: &str = r#"<a href="/account">Account</a><form action="/logout" method="post">Abmelden</form>"#;
const ANON_HTML: &str = r#"<a href="https://aniworld.to/login">Login</a>"#;

fn env_of(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let vars: Vec<(String, String)> = vars.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    move |name| vars.iter().find(|(k, v)| k == name && !v.is_empty()).map(|(_, v)| v.clone())
}

fn token_path(windows: bool, vars: &[(&str, &str)], home: &Path) -> PathBuf {
    auth::token_file(&state_dir_for(windows, &env_of(vars), home))
}

#[test]
fn save_load_delete() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(auth::load_token(None, dir.path()), None);
    let path = auth::save_token(dir.path(), &format!("{TOKEN}\n")).unwrap();
    assert_eq!(path, dir.path().join("token"));
    assert_eq!(auth::load_token(None, dir.path()).as_deref(), Some(TOKEN));
    assert!(auth::delete_token(dir.path()));
    assert_eq!(auth::load_token(None, dir.path()), None);
    assert!(!auth::delete_token(dir.path()));
}

#[cfg(unix)]
#[test]
fn token_file_is_0600() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("token");
    std::fs::write(&file, "old").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    auth::save_token(dir.path(), TOKEN).unwrap();
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    std::fs::remove_file(&file).unwrap();
    auth::save_token(dir.path(), TOKEN).unwrap();
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
}

#[test]
fn env_var_wins() {
    let dir = tempfile::tempdir().unwrap();
    auth::save_token(dir.path(), "from-file").unwrap();
    assert_eq!(auth::load_token(Some("from-env"), dir.path()).as_deref(), Some("from-env"));
    assert_eq!(auth::load_token(Some(""), dir.path()).as_deref(), Some("from-file"));
}

// --- token normalization -----------------------------------------------------

#[test]
fn normalize_token_shapes() {
    let shapes = [
        ENC.to_string(),
        format!("  {ENC}\n"),
        format!("{ENC}\r\n"),
        format!("\"{ENC}\""),
        format!("'{ENC}'"),
        format!("remember_token={ENC}"),
        format!("remember_token: {ENC}"),
        format!("Remember_Token={ENC}"),
        format!("remember_token={ENC}; path=/; secure; HttpOnly"),
        format!("remember_token=\"{ENC}\";"),
        format!("{ENC};"),
        format!("\"remember_token={ENC}\""),
        "eyJpdiI6\nIkFiQyJ9%3D%3D".to_string(),
    ];
    for raw in shapes {
        assert_eq!(auth::normalize_token(&raw), ENC, "{raw:?}");
    }
}

#[test]
fn normalize_keeps_percent_escapes() {
    assert_eq!(auth::normalize_token("a%3Db%7C%2F"), "a%3Db%7C%2F");
}

#[test]
fn validate_rejects() {
    let cases = [
        ("", "login_empty"),
        ("   ", "login_empty"),
        ("\"\"", "login_empty"),
        ("remember_token=", "login_empty"),
        (";foo", "login_empty"),
        ("remember_token aniworld.to / 2027", "login_invalid"),
        ("abc def", "login_invalid"),
        ("abc\tdef", "login_invalid"),
    ];
    for (raw, problem) in cases {
        assert_eq!(auth::validate_token(&auth::normalize_token(raw)), Some(problem), "{raw:?}");
    }
}

#[test]
fn validate_accepts() {
    assert_eq!(auth::validate_token(ENC), None);
}

#[test]
fn env_token_is_normalized() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(auth::load_token(Some(&format!("remember_token={ENC};")), dir.path()).as_deref(), Some(ENC));
}

// --- where the token is stored --------------------------------------------------

#[test]
fn path_linux_default() {
    let home = Path::new("/home/u");
    assert_eq!(token_path(false, &[], home), home.join(".config/aniworld-cli/token"));
}

#[test]
fn path_linux_xdg_config_home() {
    // Data/state dirs (install.sh puts its files under XDG_DATA_HOME) are not used.
    let vars = [("XDG_CONFIG_HOME", "/x/cfg"), ("XDG_DATA_HOME", "/x/data"), ("XDG_STATE_HOME", "/x/state")];
    assert_eq!(token_path(false, &vars, Path::new("/home/u")), Path::new("/x/cfg/aniworld-cli/token"));
}

#[test]
fn path_linux_ignores_empty_or_relative_xdg() {
    let home = Path::new("/home/u");
    for value in ["", "relative/cfg"] {
        assert_eq!(token_path(false, &[("XDG_CONFIG_HOME", value)], home), home.join(".config/aniworld-cli/token"));
    }
}

#[test]
fn path_macos() {
    let home = Path::new("/Users/u");
    assert_eq!(token_path(false, &[], home), home.join(".config/aniworld-cli/token"));
}

#[test]
fn path_windows_appdata() {
    let roaming = Path::new("/x/Roaming");
    let vars = [("APPDATA", roaming.to_str().unwrap()), ("XDG_CONFIG_HOME", "/x/cfg")];
    assert_eq!(token_path(true, &vars, Path::new("/home/u")), roaming.join("aniworld-cli").join("token"));
}

#[test]
fn path_windows_without_appdata() {
    let home = Path::new("/home/u");
    assert_eq!(token_path(true, &[], home), home.join("aniworld-cli").join("token"));
}

#[test]
fn path_override() {
    let vars = [("APPDATA", "/x/Roaming"), ("XDG_CONFIG_HOME", "/x/cfg"), ("ANIWORLD_STATE_DIR", "/x/custom")];
    for windows in [false, true] {
        assert_eq!(token_path(windows, &vars, Path::new("/home/u")), Path::new("/x/custom").join("token"));
    }
    // Surrounding whitespace is ignored; blank means unset.
    assert_eq!(
        token_path(false, &[("ANIWORLD_STATE_DIR", " /x/custom ")], Path::new("/h")),
        Path::new("/x/custom/token")
    );
    assert_eq!(
        token_path(false, &[("ANIWORLD_STATE_DIR", "  ")], Path::new("/h")),
        Path::new("/h/.config/aniworld-cli/token")
    );
}

#[test]
fn path_override_expands_tilde() {
    let home = Path::new("/home/u");
    assert_eq!(token_path(false, &[("ANIWORLD_STATE_DIR", "~/aw")], home), home.join("aw").join("token"));
    assert_eq!(token_path(false, &[("ANIWORLD_STATE_DIR", "~")], home), home.join("token"));
    assert_eq!(token_path(false, &[("ANIWORLD_STATE_DIR", "~aw")], home), Path::new("~aw/token"));
}

#[test]
fn path_independent_of_install_prefix() {
    // Nix and cargo installs: the token goes to the user dir, never next to the binary.
    let home = Path::new("/home/u");
    let path = token_path(false, &[("XDG_DATA_HOME", "/nix/store/abc-aniworld-cli")], home);
    assert_eq!(path, home.join(".config/aniworld-cli/token"));
}

#[test]
fn save_and_load_in_default_location() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let dir = state_dir_for(false, &env_of(&[]), &home);
    let path = auth::save_token(&dir, &format!("remember_token={TOKEN}")).unwrap();
    assert!(path.starts_with(&home));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), TOKEN);
    assert_eq!(auth::load_token(None, &dir).as_deref(), Some(TOKEN));
}

// --- verifying the token with the site ---------------------------------------------

fn site(html: &'static str) -> Server {
    Server::start(move |_| Reply::html(html))
}

#[test]
fn check_sends_only_the_entered_token() {
    let server = site(LOGGED_IN_HTML);
    assert_eq!(auth::check_token(&server.url, "UA", TOKEN), Some(true));
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].header("Cookie"), Some(format!("remember_token={TOKEN}").as_str()));
    assert_eq!(requests[0].header("User-Agent"), Some("UA"));
}

#[test]
fn check_uses_fresh_session_not_shared() {
    let server = site(LOGGED_IN_HTML);
    assert_eq!(auth::check_token(&server.url, "UA", "first-token"), Some(true));
    assert_eq!(auth::check_token(&server.url, "UA", TOKEN), Some(true));
    let cookies: Vec<String> = server.requests().iter().map(|r| r.header("Cookie").unwrap_or("").to_string()).collect();
    assert_eq!(cookies, ["remember_token=first-token".to_string(), format!("remember_token={TOKEN}")]);
}

#[test]
fn check_cannot_tell_for_odd_answers() {
    assert_eq!(auth::check_token(&site(ANON_HTML).url, "UA", TOKEN), Some(false));
    assert_eq!(auth::check_token(&site("<html>Turnstile</html>").url, "UA", TOKEN), None);
    let blocked = Server::start(|_| {
        Reply::new(403, "<title>Just a moment...</title>")
            .header("Server", "cloudflare")
            .header("Content-Type", "text/html")
    });
    assert_eq!(auth::check_token(&blocked.url, "UA", TOKEN), None);
    let missing = Server::start(|_| Reply::new(404, LOGGED_IN_HTML));
    assert_eq!(auth::check_token(&missing.url, "UA", TOKEN), None);
}

#[test]
fn is_logged_in() {
    let cases = [
        (LOGGED_IN_HTML, Some(true)),
        (r#"<a href="https://aniworld.to/logout">Logout</a>"#, Some(true)),
        (ANON_HTML, Some(false)),
        ("<a href='/login?redirect=/'>Login</a>", Some(false)),
        ("<html>nothing here</html>", None),
        (r#"<a href="/login">Login</a> <span>logout</span>"#, None),
    ];
    for (html, expected) in cases {
        assert_eq!(auth::is_logged_in(html), expected, "{html}");
    }
}

// --- masking ------------------------------------------------------------------

#[test]
fn mask_token() {
    let long = format!("{}abcde", "x".repeat(300));
    let cases = [
        ("eyJpdiI6IkFiQyJ9n0%3D", "********************n0%3D"),
        (long.as_str(), "********************abcde"),
        ("abcdef", "********************bcdef"),
        ("abcde", MASK),
        ("abc", MASK),
        ("a", MASK),
        ("", MASK),
    ];
    for (token, shown) in cases {
        assert_eq!(auth::mask_token(token), shown, "{token}");
    }
}

/// Python `quote(..., safe="")` of base64 text: only `+`, `/` and `=` need escaping.
fn quote_b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes).replace('+', "%2B").replace('/', "%2F").replace('=', "%3D")
}

fn laravel_cookie(mac: serde_json::Value) -> String {
    let payload = serde_json::json!({"iv": "aXZpdml2aX", "value": "dmFsdWV2YWx1ZQ==", "mac": mac, "tag": ""});
    quote_b64(payload.to_string().as_bytes())
}

fn tail(token: &str, n: usize) -> String {
    let chars: Vec<char> = token.chars().collect();
    chars[chars.len() - n..].iter().collect()
}

#[test]
fn mask_laravel_cookie_shows_mac_tail() {
    let token = laravel_cookie("abcdef0123".into());
    assert!(token.ends_with("IiwidGFnIjoiIn0%3D")); // the tail every Laravel cookie shares
    assert_eq!(auth::mask_token(&token), "********************f0123");
}

#[test]
fn mask_laravel_cookies_differ() {
    let a = auth::mask_token(&laravel_cookie(format!("{}aaaaa", "1".repeat(59)).into()));
    let b = auth::mask_token(&laravel_cookie(format!("{}bbbbb", "1".repeat(59)).into()));
    assert_ne!(a, b);
    assert!(a.ends_with("aaaaa") && b.ends_with("bbbbb"));
}

#[test]
fn mask_laravel_cookie_without_usable_mac() {
    // Never more than 5 characters; no usable mac falls back to the token tail.
    for mac in [serde_json::json!("abcde"), "ab".into(), "".into(), serde_json::Value::Null, 12345678.into()] {
        let token = laravel_cookie(mac.clone());
        let usable = mac.as_str().is_some_and(|m| !m.is_empty());
        let expected = if usable { MASK.to_string() } else { format!("{MASK}{}", tail(&token, 5)) };
        assert_eq!(auth::mask_token(&token), expected, "{mac}");
    }
}

#[test]
fn mask_non_laravel_falls_back_to_tail() {
    let tokens = [
        "not-base64-at-all!!".to_string(),
        quote_b64(b"not json"),
        quote_b64(br#"["a","b"]"#),
        "%ZZ%E2%82".to_string(),
        "\u{ff}\u{fe}-non-ascii-\u{e4}\u{f6}\u{fc}".to_string(),
    ];
    for token in tokens {
        assert_eq!(auth::mask_token(&token), format!("{MASK}{}", tail(&token, 5)), "{token}");
    }
}
