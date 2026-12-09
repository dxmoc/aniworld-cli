//! Vidmoly extractor. Port of `aniworld_cli/extractors/vidmoly.py`.

use std::sync::LazyLock;

use regex::Regex;
use url::{Position, Url};

use crate::http::Client;
use crate::models::Stream;

static SOURCES_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"sources\s*:\s*\[\s*\{\s*file\s*:\s*["']([^"']+)["']"#).unwrap());

/// The jwplayer `sources: [{ file: '...' }]` URL from an embed page.
pub fn parse_embed(markup: &str) -> Option<String> {
    SOURCES_RE.captures(markup).map(|c| c[1].to_string())
}

/// `scheme://netloc` of a URL.
fn origin(url: &str) -> String {
    Url::parse(url)
        .map(|u| u[..Position::BeforePath].to_string())
        .unwrap_or_default()
}

pub fn extract(client: &Client, embed_url: &str) -> Option<Stream> {
    let resp = client
        .fetch(
            embed_url,
            &[("Referer", &format!("{}/", client.base_url()))],
        )
        .ok()?;
    let url = parse_embed(&resp.text)?;
    Some(Stream {
        url,
        headers: vec![
            ("Referer".into(), format!("{}/", origin(&resp.url))),
            ("User-Agent".into(), client.user_agent().to_string()),
        ],
    })
}
