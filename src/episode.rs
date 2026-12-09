//! Episode -> hosters with resolved languages. Port of `aniworld_cli/episode.py`.
//!
//! Each hoster is a `<button>` with `data-play-url` (`/r?t=<token>`),
//! `data-provider-name`, `data-language-id` (an integer) and
//! `data-language-label` (e.g. "Deutsch · Synchron"). The language is read off
//! the label, never hardcoded from the id.

use std::sync::LazyLock;

use scraper::{ElementRef, Html, Selector};

use crate::config::{LANG_ENG_SUB, LANG_GER_DUB, LANG_GER_SUB};
use crate::http::Error;
use crate::models::{Episode, Hoster};
use crate::site::{Site, is_py_space};

static BUTTONS: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("button[data-play-url][data-provider-name][data-language-id]").unwrap());

/// Map a language label like "Deutsch · Untertitel" to a canonical token, "" if unknown.
pub fn classify_language(label: &str) -> &'static str {
    let blob = label.to_lowercase();
    let english = blob.contains("englisch") || blob.contains("english");
    if blob.contains("untertitel") || blob.contains("sub") {
        return if english { LANG_ENG_SUB } else { LANG_GER_SUB };
    }
    if blob.contains("deutsch") || blob.contains("german") {
        return LANG_GER_DUB;
    }
    if english { LANG_ENG_SUB } else { "" }
}

/// The hoster buttons with a parseable language id.
fn buttons(doc: &Html) -> impl Iterator<Item = (ElementRef<'_>, i64)> {
    doc.select(&BUTTONS).filter_map(|b| Some((b, b.attr("data-language-id")?.trim_matches(is_py_space).parse().ok()?)))
}

fn language(button: ElementRef, key: i64) -> String {
    match classify_language(button.attr("data-language-label").unwrap_or_default()) {
        "" => format!("lang-{key}"),
        token => token.to_string(),
    }
}

/// The page's language-id -> token mapping (unknown labels: "lang-<id>"), in page order, deduped by id.
pub fn parse_language_map(markup: &str) -> Vec<(i64, String)> {
    let doc = Html::parse_document(markup);
    let mut map: Vec<(i64, String)> = Vec::new();
    for (button, key) in buttons(&doc) {
        let lang = language(button, key);
        // Python dict semantics: first position, last value.
        match map.iter_mut().find(|(k, _)| *k == key) {
            Some(entry) => entry.1 = lang,
            None => map.push((key, lang)),
        }
    }
    map
}

/// Hoster buttons with their resolved language.
pub fn parse_hosters(markup: &str, base_url: &str) -> Vec<Hoster> {
    let doc = Html::parse_document(markup);
    let mut hosters = Vec::new();
    for (button, key) in buttons(&doc) {
        let target = button.attr("data-play-url").unwrap_or_default();
        let name = button.attr("data-provider-name").unwrap_or_default().trim_matches(is_py_space);
        if !target.starts_with("/r?") || name.is_empty() {
            continue;
        }
        hosters.push(Hoster {
            name: name.to_string(),
            lang_key: key,
            lang: language(button, key),
            redirect_url: format!("{base_url}{target}"),
        });
    }
    hosters
}

impl Site {
    /// Fetch the episode page and return its hosters.
    pub fn list_hosters(&self, episode: &Episode) -> Result<Vec<Hoster>, Error> {
        Ok(parse_hosters(&self.client.get(&episode.url, &[])?.text, self.base_url()))
    }
}
