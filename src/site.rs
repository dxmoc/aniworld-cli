//! The site as one object: the HTTP client plus the per-run page cache.
//! `search`, `series` and `episode` add their methods in their own files.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::http::Client;

pub struct Site {
    pub client: Client,
    /// Series/season pages fetched this run, by URL (Python `series._pages`).
    pub(crate) pages: RefCell<HashMap<String, String>>,
}

impl Site {
    pub fn new(client: Client) -> Site {
        Site { client, pages: RefCell::new(HashMap::new()) }
    }

    pub fn base_url(&self) -> &str {
        self.client.base_url()
    }
}
