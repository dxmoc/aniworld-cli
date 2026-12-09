//! Series -> seasons/episodes. Port of `aniworld_cli/series.py`.
//!
//! A series or season page has `nav#season-nav` with links
//! `/anime/<slug>/staffel-<n>` (films and OVAs are season 0), `nav#episode-nav`
//! listing only the active season's episodes, and `tr.episode-row` rows
//! (`onclick="window.location='<episode url>'"`) whose `td.episode-title-cell`
//! holds the German title in `<strong>` (may be empty) and the original in `<span>`.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use scraper::{ElementRef, Html, Selector};

use crate::http::Error;
use crate::models::{Episode, Series};
use crate::site::{Site, clean_text, printable};

pub const FILMS_SEASON: u32 = 0;

static SEASON_LINK: LazyLock<Selector> = LazyLock::new(|| Selector::parse("nav#season-nav a[href]").unwrap());
static EPISODE_LINK: LazyLock<Selector> = LazyLock::new(|| Selector::parse("nav#episode-nav a[href]").unwrap());
static ROW: LazyLock<Selector> = LazyLock::new(|| Selector::parse("tr.episode-row[onclick]").unwrap());
static TITLE_CELL: LazyLock<Selector> = LazyLock::new(|| Selector::parse("td.episode-title-cell").unwrap());
static TITLE_NODE: LazyLock<Selector> = LazyLock::new(|| Selector::parse("strong, span").unwrap());
static ROW_URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"window\.location='([^']+)'").unwrap());

pub fn season_path(slug: &str, season: u32) -> String {
    format!("/anime/{slug}/staffel-{season}")
}

/// `^<prefix>(digits)/?$` with Python's `$`, which also matches before a final newline.
fn numbered(prefix: &str) -> Regex {
    Regex::new(&format!(r"^{}([0-9]+)/?\n?$", regex::escape(prefix))).unwrap()
}

/// Season numbers from `nav#season-nav`; 0 == films. Sorted, deduped.
pub fn parse_seasons(markup: &str, slug: &str) -> Vec<u32> {
    let staffel = numbered(&format!("/anime/{slug}/staffel-"));
    let doc = Html::parse_document(markup);
    let mut found: Vec<u32> =
        doc.select(&SEASON_LINK).filter_map(|a| staffel.captures(a.attr("href")?)?[1].parse().ok()).collect();
    found.sort_unstable();
    found.dedup();
    found
}

/// The site's main (German) episode title, else the original one.
fn title(cell: ElementRef) -> String {
    for node in cell.select(&TITLE_NODE) {
        let text = clean_text(node);
        if !text.is_empty() {
            // Site text ends up on the terminal: keep escape sequences out.
            return printable(&text);
        }
    }
    String::new()
}

/// Episodes of `season` from that season page's `nav#episode-nav`, titles from
/// the `tr.episode-row` table. Deduped, sorted by number.
pub fn parse_episodes(markup: &str, slug: &str, season: u32, base_url: &str) -> Vec<Episode> {
    let doc = Html::parse_document(markup);
    let mut titles = HashMap::new();
    for row in doc.select(&ROW) {
        let url = row.attr("onclick").and_then(|js| ROW_URL.captures(js));
        if let (Some(url), Some(cell)) = (url, row.select(&TITLE_CELL).next()) {
            titles.insert(url[1].to_string(), title(cell));
        }
    }
    let pat = numbered(&format!("/anime/{slug}/staffel-{season}/episode-"));
    let mut seen = HashSet::new();
    let mut episodes = Vec::new();
    for a in doc.select(&EPISODE_LINK) {
        let href = a.attr("href").unwrap_or_default();
        let Some(number) = pat.captures(href).and_then(|m| m[1].parse::<u32>().ok()) else { continue };
        if !seen.insert(number) {
            continue;
        }
        episodes.push(Episode {
            series_slug: slug.to_string(),
            url: format!("{base_url}{href}"),
            season,
            number,
            title: titles.get(href).cloned().unwrap_or_default(),
        });
    }
    episodes.sort_by_key(|e| e.number);
    episodes
}

impl Site {
    /// Fetch a series/season page once per run; the menus revisit the same pages.
    /// A failed page is returned but not cached.
    // shortcut: pages are kept for the whole run, so an episode released while the
    // program is open only shows up after a restart; add an expiry if that matters.
    fn page(&self, url: &str) -> Result<String, Error> {
        if let Some(text) = self.pages.borrow().get(url) {
            return Ok(text.clone());
        }
        let resp = self.client.get(url, &[])?;
        if resp.ok() {
            self.pages.borrow_mut().insert(url.to_string(), resp.text.clone());
        }
        Ok(resp.text)
    }

    /// Season numbers from the series page (0 == films).
    pub fn list_seasons(&self, series: &Series) -> Result<Vec<u32>, Error> {
        Ok(parse_seasons(&self.page(&series.url)?, &series.slug))
    }

    /// A season's episodes; the series page doubles as its first season's page.
    pub fn list_episodes(&self, series: &Series, season: u32) -> Result<Vec<Episode>, Error> {
        let root = self.pages.borrow().get(&series.url).cloned();
        let episodes = root.map(|r| parse_episodes(&r, &series.slug, season, self.base_url())).unwrap_or_default();
        if !episodes.is_empty() {
            return Ok(episodes);
        }
        let url = format!("{}{}", self.base_url(), season_path(&series.slug, season));
        Ok(parse_episodes(&self.page(&url)?, &series.slug, season, self.base_url()))
    }
}
