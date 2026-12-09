//! Persistent watch state: resume points and the implicit watchlist, in one
//! JSON file. Port of `aniworld_cli/state.py`; the file format is unchanged so
//! existing Python-era state keeps working.

use std::path::{Path, PathBuf};

use crate::models::{Episode, Series};

pub const STATE_VERSION: i64 = 1;

/// State directory for an OS and environment:
/// `ANIWORLD_STATE_DIR` (with `~/` expanded) wins; Windows `%APPDATA%\aniworld-cli`
/// (home if APPDATA is unset); elsewhere `$XDG_CONFIG_HOME/aniworld-cli` if that
/// is absolute, else `~/.config/aniworld-cli`. `env` treats empty as unset.
pub fn state_dir_for(windows: bool, env: &dyn Fn(&str) -> Option<String>, home: &Path) -> PathBuf {
    let _ = (windows, env, home);
    todo!()
}

/// `state_dir_for` with this OS, the process environment and the user's home.
pub fn state_dir_from_env() -> PathBuf {
    todo!()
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
    pub fn load(&self) -> serde_json::Map<String, serde_json::Value> {
        todo!()
    }

    /// Write via a temp file + rename, UTF-8, indent 2; never fails loudly.
    pub fn save(&self, data: &serde_json::Map<String, serde_json::Value>) {
        let _ = data;
        todo!()
    }

    /// Remember `episode` as the resume point for `series` (title, url, season,
    /// number, label, updated = local time `YYYY-MM-DDTHH:MM:SS`).
    pub fn record(&self, series: &Series, episode: &Episode) {
        let _ = (series, episode);
        todo!()
    }

    pub fn get_progress(&self, slug: &str) -> Option<Entry> {
        let _ = slug;
        todo!()
    }

    /// All watched series, most recently watched first.
    pub fn list_entries(&self) -> Vec<Entry> {
        todo!()
    }
}
