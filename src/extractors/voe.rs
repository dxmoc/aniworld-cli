//! VOE extractor. Port of `aniworld_cli/extractors/voe.py` (see its docstring
//! for the JS bounce and the obfuscation pipeline).

use std::sync::LazyLock;

use base64::Engine;
use base64::engine::general_purpose::{GeneralPurpose, PAD};
use regex::Regex;
use url::{Position, Url};

use crate::http::Client;
use crate::models::Stream;

static JSON_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)<script[^>]+type="application/json"[^>]*>(.*?)</script>"#).unwrap()
});
static REDIRECT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"window\.location\.href\s*=\s*['"]([^'"]+)['"]"#).unwrap());
const JUNK_PAIRS: [&str; 7] = ["@$", "^^", "~@", "%?", "*~", "!!", "#&"];

// Python's b64decode tolerates non-canonical trailing bits.
const B64: GeneralPurpose = GeneralPurpose::new(
    &base64::alphabet::STANDARD,
    PAD.with_decode_allow_trailing_bits(true),
);

/// Python `base64.b64decode(s).decode("utf-8")`, which drops characters outside the alphabet first.
fn b64_text(s: &str) -> Option<String> {
    let clean: String = s
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '='))
        .collect();
    String::from_utf8(B64.decode(clean).ok()?).ok()
}

fn rot13(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'a'..='z' => ((c as u8 - b'a' + 13) % 26 + b'a') as char,
            'A'..='Z' => ((c as u8 - b'A' + 13) % 26 + b'A') as char,
            _ => c,
        })
        .collect()
}

/// Apply VOE's reversible obfuscation to one JSON-array string; the decoded object.
pub fn decode_blob(blob: &str) -> Option<serde_json::Map<String, serde_json::Value>> {
    let outer: serde_json::Value = serde_json::from_str(blob).ok()?;
    let first = match &outer {
        serde_json::Value::Array(items) => items.first()?,
        other => other,
    };
    let mut s = rot13(first.as_str()?);
    for pair in JUNK_PAIRS {
        s = s.replace(pair, "");
    }
    let shifted: String = b64_text(&s)?
        .chars()
        .map(|c| char::from_u32((c as u32).checked_sub(3)?))
        .collect::<Option<_>>()?;
    let reversed: String = shifted.chars().rev().collect();
    match serde_json::from_str(&b64_text(&reversed)?).ok()? {
        serde_json::Value::Object(obj) => Some(obj),
        _ => None,
    }
}

/// The stream URL from a VOE embed page: `source`, else `direct_access_url`.
pub fn parse_embed(markup: &str) -> Option<String> {
    let obj = decode_blob(JSON_RE.captures(markup)?[1].trim())?;
    ["source", "direct_access_url"].iter().find_map(|key| {
        obj.get(*key)?
            .as_str()
            .filter(|v| !v.is_empty())
            .map(String::from)
    })
}

/// `scheme://netloc` of a URL.
fn origin(url: &str) -> String {
    Url::parse(url)
        .map(|u| u[..Position::BeforePath].to_string())
        .unwrap_or_default()
}

pub fn extract(client: &Client, embed_url: &str) -> Option<Stream> {
    let mut resp = client.fetch(embed_url, &[]).ok()?;
    // Follow the JS bounce to the mirror domain (at most a couple of hops).
    for _ in 0..3 {
        let Some(hop) = REDIRECT_RE.captures(&resp.text).map(|c| c[1].to_string()) else {
            break;
        };
        resp = client
            .fetch(&hop, &[("Referer", &origin(&resp.url))])
            .ok()?;
    }
    let url = parse_embed(&resp.text)?;
    Some(Stream {
        url,
        headers: vec![
            ("Referer".into(), origin(&resp.url)),
            ("User-Agent".into(), client.user_agent().to_string()),
        ],
    })
}
