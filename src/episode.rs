//! Episode -> hosters with resolved languages. Port of `aniworld_cli/episode.py`.

use crate::http::Error;
use crate::models::{Episode, Hoster};
use crate::site::Site;

/// Map a language label like "Deutsch · Untertitel" to a canonical token, "" if unknown.
pub fn classify_language(label: &str) -> &'static str {
    let _ = label;
    todo!()
}

/// The page's language-id -> token mapping (unknown labels: "lang-<id>"), in page order, deduped by id.
pub fn parse_language_map(markup: &str) -> Vec<(i64, String)> {
    let _ = markup;
    todo!()
}

/// Hoster buttons with their resolved language.
pub fn parse_hosters(markup: &str, base_url: &str) -> Vec<Hoster> {
    let _ = (markup, base_url);
    todo!()
}

impl Site {
    /// Fetch the episode page and return its hosters.
    pub fn list_hosters(&self, episode: &Episode) -> Result<Vec<Hoster>, Error> {
        let _ = episode;
        todo!()
    }
}
