//! Search: query -> series. Port of `aniworld_cli/search.py`.
//!
//! `GET /suche?term=<q>&type=shows` renders `.cover-card` cards, each with an
//! `a.show-cover` link to `/anime/<slug>` and the title in `h6.show-title`.

use crate::http::Error;
use crate::models::Series;
use crate::site::Site;

pub const SEARCH_PATH: &str = "/suche";

/// Turn the search page into de-duplicated series; titles containing `query`
/// first, site order otherwise. Offline-testable.
pub fn parse(markup: &str, query: &str, base_url: &str) -> Vec<Series> {
    let _ = (markup, query, base_url);
    todo!("port search.parse")
}

impl Site {
    /// Query the live search page. Empty query: no request, empty result.
    /// A page without the site's search form is a soft block: `Error::Blocked`
    /// with protection "an HTML page".
    pub fn search(&self, query: &str) -> Result<Vec<Series>, Error> {
        let _ = query;
        todo!("port search.search")
    }
}
