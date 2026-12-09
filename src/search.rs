//! Search: query -> series. Port of `aniworld_cli/search.py`.
//!
//! `GET /suche?term=<q>&type=shows` renders `.cover-card` cards, each with an
//! `a.show-cover` link to `/anime/<slug>` and the title in `h6.show-title`.

use std::collections::HashSet;
use std::sync::LazyLock;

use scraper::{Html, Selector};

use crate::http::Error;
use crate::models::Series;
use crate::site::{Site, clean_text, is_py_space};

pub const SEARCH_PATH: &str = "/suche";

static CARD: LazyLock<Selector> = LazyLock::new(|| Selector::parse(".cover-card").unwrap());
static LINK: LazyLock<Selector> = LazyLock::new(|| Selector::parse("a.show-cover[href]").unwrap());
static TITLE: LazyLock<Selector> = LazyLock::new(|| Selector::parse(".show-title").unwrap());

/// `/anime/<slug>` -> slug; anything deeper or elsewhere -> None.
fn slug(link: &str) -> Option<&str> {
    let parts: Vec<&str> = link.split('/').filter(|p| !p.is_empty()).collect();
    (parts.len() == 2 && parts[0] == "anime").then(|| parts[1])
}

/// Turn the search page into de-duplicated series; titles containing `query`
/// first, site order otherwise. Offline-testable.
pub fn parse(markup: &str, query: &str, base_url: &str) -> Vec<Series> {
    let doc = Html::parse_document(markup);
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for card in doc.select(&CARD) {
        let Some(slug) = card.select(&LINK).next().and_then(|a| slug(a.attr("href")?)) else { continue };
        if !seen.insert(slug.to_string()) {
            continue;
        }
        let title = card.select(&TITLE).next().map_or_else(|| slug.to_string(), clean_text);
        out.push(Series { title, slug: slug.to_string(), url: format!("{base_url}/anime/{slug}") });
    }
    // The site ranks loosely: titles containing the query go first, stable otherwise.
    let needle = query.trim_matches(is_py_space).to_lowercase();
    if !needle.is_empty() {
        out.sort_by_key(|s| !s.title.to_lowercase().contains(&needle));
    }
    out
}

impl Site {
    /// Query the live search page. Empty query: no request, empty result.
    /// A page without the site's search form is a soft block: `Error::Blocked`
    /// with protection "an HTML page".
    pub fn search(&self, query: &str) -> Result<Vec<Series>, Error> {
        let query = query.trim_matches(is_py_space);
        if query.is_empty() {
            return Ok(Vec::new());
        }
        // shortcut: only the first result page (24 series); add paging if that is too few.
        let url = format!("{}{SEARCH_PATH}", self.base_url());
        let resp = self.client.get(&url, &[("term", query), ("type", "shows")])?;
        if !resp.text.contains(r#"action="/suche""#) {
            // Not the site's own page (it always carries the search form): a soft
            // block or maintenance page answered, so an empty result would be a lie.
            return Err(Error::Blocked { url, status: resp.status, protection: "an HTML page".into() });
        }
        Ok(parse(&resp.text, query, self.base_url()))
    }
}
