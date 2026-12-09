//! Central configuration. Values are read once at start (`Settings::from_env`)
//! and passed down; nothing reads the environment later, so tests can build
//! their own `Settings` without touching process-wide state.

use std::path::PathBuf;
use std::time::Duration;

pub const DEFAULT_BASE_URL: &str = "https://aniworld.to";

/// A realistic desktop browser User-Agent; the site is behind anti-bot tooling.
pub const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
     (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
pub const READ_TIMEOUT: Duration = Duration::from_secs(20);
/// Retries for 429/500/502/503/504 and transport errors (GET and POST).
pub const MAX_RETRIES: u32 = 3;
/// Seconds; grows per retry like urllib3's Retry(backoff_factor=0.6).
pub const BACKOFF_FACTOR: f64 = 0.6;
/// Polite minimum gap between requests to the site.
pub const REQUEST_DELAY: Duration = Duration::from_millis(400);

pub const LANG_GER_DUB: &str = "ger-dub";
pub const LANG_GER_SUB: &str = "ger-sub";
pub const LANG_ENG_SUB: &str = "eng-sub";

pub const DEFAULT_LANGUAGE_PRIORITY: [&str; 3] = [LANG_GER_DUB, LANG_GER_SUB, LANG_ENG_SUB];

/// Matched case-insensitively against the hoster names on the episode page.
/// Only hosters with a working extractor are listed.
pub const DEFAULT_HOSTER_PRIORITY: [&str; 2] = ["VOE", "Vidmoly"];

/// Comma-separated list, whitespace around entries stripped, empty entries dropped.
pub fn parse_list(value: &str) -> Vec<String> {
    value.split(',').map(str::trim).filter(|t| !t.is_empty()).map(String::from).collect()
}

/// Language and hoster priority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prefs {
    pub languages: Vec<String>,
    pub hosters: Vec<String>,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            languages: DEFAULT_LANGUAGE_PRIORITY.iter().map(|s| s.to_string()).collect(),
            hosters: DEFAULT_HOSTER_PRIORITY.iter().map(|s| s.to_string()).collect(),
        }
    }
}

impl Prefs {
    /// `--lang` beats `ANIWORLD_LANG`, `--hoster` beats `ANIWORLD_HOSTER`; a set,
    /// non-empty value replaces the default list (even if it parses to nothing).
    pub fn from(lang: Option<&str>, hoster: Option<&str>, env: &dyn Fn(&str) -> Option<String>) -> Prefs {
        let pick = |flag: Option<&str>, var: &str| -> Option<String> {
            flag.filter(|v| !v.is_empty()).map(String::from).or_else(|| env(var).filter(|v| !v.is_empty()))
        };
        let mut prefs = Prefs::default();
        if let Some(v) = pick(lang, "ANIWORLD_LANG") {
            prefs.languages = parse_list(&v);
        }
        if let Some(v) = pick(hoster, "ANIWORLD_HOSTER") {
            prefs.hosters = parse_list(&v);
        }
        prefs
    }
}

/// Everything read from the environment at start.
#[derive(Debug, Clone)]
pub struct Settings {
    /// `ANIWORLD_BASE_URL`, default `https://aniworld.to`.
    pub base_url: String,
    /// `ANIWORLD_UA`, default `DEFAULT_USER_AGENT`.
    pub user_agent: String,
    pub prefs: Prefs,
    /// Where state.json, token, anime4k and update-check.json live.
    pub state_dir: PathBuf,
}

/// Environment lookup that treats empty values as unset.
pub fn env_var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

impl Settings {
    pub fn from_env(lang: Option<&str>, hoster: Option<&str>) -> Settings {
        Settings {
            base_url: env_var("ANIWORLD_BASE_URL").unwrap_or_else(|| DEFAULT_BASE_URL.to_string()),
            user_agent: env_var("ANIWORLD_UA").unwrap_or_else(|| DEFAULT_USER_AGENT.to_string()),
            prefs: Prefs::from(lang, hoster, &env_var),
            state_dir: crate::state::state_dir_from_env(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_overrides() {
        let env = |name: &str| match name {
            "ANIWORLD_LANG" => Some("eng-sub, ger-dub".to_string()),
            "ANIWORLD_HOSTER" => Some("VOE,Vidmoly".to_string()),
            _ => None,
        };
        let prefs = Prefs::from(None, None, &env);
        assert_eq!(prefs.languages, ["eng-sub", "ger-dub"]);
        assert_eq!(prefs.hosters, ["VOE", "Vidmoly"]);
    }

    #[test]
    fn default_priorities() {
        assert_eq!(DEFAULT_LANGUAGE_PRIORITY[0], "ger-dub");
        assert_eq!(DEFAULT_HOSTER_PRIORITY[0], "VOE");
    }
}
