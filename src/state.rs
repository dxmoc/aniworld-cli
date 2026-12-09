//! Persistent watch state: resume points and the implicit watchlist, in one
//! JSON file. Port of `aniworld_cli/state.py`; the file format is unchanged so
//! existing Python-era state keeps working.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::models::{Episode, Series};

pub const STATE_VERSION: i64 = 1;

/// State directory for an OS and environment:
/// `ANIWORLD_STATE_DIR` (with `~/` expanded) wins; Windows `%APPDATA%\aniworld-cli`
/// (home if APPDATA is unset); elsewhere `$XDG_CONFIG_HOME/aniworld-cli` if that
/// is absolute, else `~/.config/aniworld-cli`. `env` treats empty as unset.
pub fn state_dir_for(windows: bool, env: &dyn Fn(&str) -> Option<String>, home: &Path) -> PathBuf {
    if let Some(dir) = env("ANIWORLD_STATE_DIR").map(|v| v.trim().to_string()).filter(|v| !v.is_empty()) {
        // Expand a quoted "~/..." that the shell left alone.
        let rest =
            dir.strip_prefix('~').filter(|r| r.is_empty() || r.starts_with('/') || (windows && r.starts_with('\\')));
        return match rest {
            Some(rest) => home.join(rest.trim_start_matches(['/', '\\'])),
            None => PathBuf::from(dir),
        };
    }
    if windows {
        // %APPDATA% (Roaming) is per-user and its default ACL grants access to the user, SYSTEM and Administrators only.
        return env("APPDATA").map(PathBuf::from).unwrap_or_else(|| home.to_path_buf()).join("aniworld-cli");
    }
    // A relative $XDG_CONFIG_HOME is invalid and would write into the current directory.
    // has_root equals is_absolute on Unix and lets these rules be tested on Windows too.
    let base = env("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.has_root());
    base.unwrap_or_else(|| home.join(".config")).join("aniworld-cli")
}

/// `state_dir_for` with this OS, the process environment and the user's home.
pub fn state_dir_from_env() -> PathBuf {
    state_dir_for(cfg!(windows), &crate::config::env_var, &home_dir())
}

/// The user's home directory (`$HOME`, `%USERPROFILE%`), empty if unknown.
pub fn home_dir() -> PathBuf {
    std::env::home_dir().unwrap_or_default()
}

/// One watched series, as stored (fields optional: the file may be old or hand-edited).
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub slug: String,
    pub title: Option<String>,
    pub url: Option<String>,
    pub season: Option<u32>,
    pub number: Option<u32>,
    pub label: Option<String>,
    pub updated: String,
}

impl Entry {
    fn from_json(slug: &str, info: &Map<String, Value>) -> Entry {
        let text = |key: &str| info.get(key).and_then(Value::as_str).map(String::from);
        let int = |key: &str| info.get(key).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok());
        Entry {
            slug: slug.to_string(),
            title: text("title"),
            url: text("url"),
            season: int("season"),
            number: int("number"),
            label: text("label"),
            updated: text("updated").unwrap_or_default(),
        }
    }
}

pub struct Store {
    pub dir: PathBuf,
}

impl Store {
    pub fn new(dir: PathBuf) -> Store {
        Store { dir }
    }

    pub fn file(&self) -> PathBuf {
        self.dir.join("state.json")
    }

    /// Parsed state, or `{"version": 1, "series": {}}` if absent, unreadable or malformed.
    pub fn load(&self) -> Map<String, Value> {
        let parsed =
            std::fs::read_to_string(self.file()).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok());
        match parsed {
            Some(Value::Object(data)) if data.get("series").is_some_and(Value::is_object) => data,
            _ => Map::from_iter([("version".to_string(), json!(STATE_VERSION)), ("series".to_string(), json!({}))]),
        }
    }

    /// Write via a temp file + rename, UTF-8, indent 2; never fails loudly.
    pub fn save(&self, data: &Map<String, Value>) {
        let tmp = self.dir.join("state.json.tmp");
        let _ = std::fs::create_dir_all(&self.dir)
            .and_then(|_| std::fs::write(&tmp, serde_json::to_string_pretty(data).unwrap_or_default()))
            .and_then(|_| std::fs::rename(&tmp, self.file()));
    }

    /// Remember `episode` as the resume point for `series` (title, url, season,
    /// number, label, updated = local time `YYYY-MM-DDTHH:MM:SS`).
    pub fn record(&self, series: &Series, episode: &Episode) {
        let mut data = self.load();
        let entry = json!({
            "title": series.title,
            "url": series.url,
            "season": episode.season,
            "number": episode.number,
            "label": episode.label(),
            "updated": chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        });
        if let Some(Value::Object(all)) = data.get_mut("series") {
            all.insert(series.slug.clone(), entry);
        }
        self.save(&data);
    }

    pub fn get_progress(&self, slug: &str) -> Option<Entry> {
        match self.load().get("series")?.get(slug)? {
            Value::Object(info) => Some(Entry::from_json(slug, info)),
            _ => None,
        }
    }

    /// All watched series, most recently watched first.
    pub fn list_entries(&self) -> Vec<Entry> {
        let data = self.load();
        let Some(Value::Object(all)) = data.get("series") else { return Vec::new() };
        let mut entries: Vec<Entry> =
            all.iter().filter_map(|(slug, info)| info.as_object().map(|info| Entry::from_json(slug, info))).collect();
        entries.sort_by(|a, b| b.updated.cmp(&a.updated));
        entries
    }
}
