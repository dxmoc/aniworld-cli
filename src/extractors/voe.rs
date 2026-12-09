//! VOE extractor. Port of `aniworld_cli/extractors/voe.py` (see its docstring
//! for the JS bounce and the obfuscation pipeline).

use crate::http::Client;
use crate::models::Stream;

/// Apply VOE's reversible obfuscation to one JSON-array string; the decoded object.
pub fn decode_blob(blob: &str) -> Option<serde_json::Map<String, serde_json::Value>> {
    let _ = blob;
    todo!()
}

/// The stream URL from a VOE embed page: `source`, else `direct_access_url`.
pub fn parse_embed(markup: &str) -> Option<String> {
    let _ = markup;
    todo!()
}

pub fn extract(client: &Client, embed_url: &str) -> Option<Stream> {
    let _ = (client, embed_url);
    todo!()
}
