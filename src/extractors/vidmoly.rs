//! Vidmoly extractor. Port of `aniworld_cli/extractors/vidmoly.py`.

use crate::http::Client;
use crate::models::Stream;

/// The jwplayer `sources: [{ file: '...' }]` URL from an embed page.
pub fn parse_embed(markup: &str) -> Option<String> {
    let _ = markup;
    todo!()
}

pub fn extract(client: &Client, embed_url: &str) -> Option<Stream> {
    let _ = (client, embed_url);
    todo!()
}
