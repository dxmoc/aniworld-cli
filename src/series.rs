//! Series -> seasons/episodes. Port of `aniworld_cli/series.py`.

use crate::http::Error;
use crate::models::{Episode, Series};
use crate::site::Site;

pub const FILMS_SEASON: u32 = 0;

pub fn season_path(slug: &str, season: u32) -> String {
    format!("/anime/{slug}/staffel-{season}")
}

/// Season numbers from `nav#season-nav`; 0 == films. Sorted, deduped.
pub fn parse_seasons(markup: &str, slug: &str) -> Vec<u32> {
    let _ = (markup, slug);
    todo!("port series.parse_seasons")
}

/// Episodes of `season` from that season page's `nav#episode-nav`, titles from
/// the `tr.episode-row` table. Deduped, sorted by number.
pub fn parse_episodes(markup: &str, slug: &str, season: u32, base_url: &str) -> Vec<Episode> {
    let _ = (markup, slug, season, base_url);
    todo!("port series.parse_episodes")
}

impl Site {
    /// Season numbers from the series page (0 == films).
    pub fn list_seasons(&self, series: &Series) -> Result<Vec<u32>, Error> {
        let _ = series;
        todo!()
    }

    /// A season's episodes; the series page doubles as its first season's page.
    pub fn list_episodes(&self, series: &Series, season: u32) -> Result<Vec<Episode>, Error> {
        let _ = (series, season);
        todo!()
    }
}
