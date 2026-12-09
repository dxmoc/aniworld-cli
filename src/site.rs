//! The site as one object: the HTTP client plus the per-run page cache.
//! `search`, `series` and `episode` add their methods in their own files.
//! Also the text helpers they share, matching Python's string semantics.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::LazyLock;

use regex::{Captures, Regex};
use scraper::ElementRef;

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

/// Python `str.isspace`: Rust's `is_whitespace` plus the separators U+001C..U+001F.
pub(crate) fn is_py_space(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

/// Python `html.unescape(" ".join(el.get_text().split()))`: the site
/// double-escapes some text, so entities survive the HTML parser once.
pub(crate) fn clean_text(el: ElementRef) -> String {
    let text: String = el.text().collect();
    let words: Vec<&str> = text.split(is_py_space).filter(|w| !w.is_empty()).collect();
    unescape(&words.join(" "))
}

/// Python `str.isprintable` is false for these: categories C* and Z* except the space.
static NON_PRINTABLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[[\p{C}\p{Z}]--\x20]").unwrap());

/// Drop what Python's `str.isprintable` rejects; site text must not reach the
/// terminal with escape sequences.
pub(crate) fn printable(text: &str) -> String {
    NON_PRINTABLE.replace_all(text, "").into_owned()
}

/// Port of Python's `html.unescape` (HTML5 rules, incl. semicolon-less legacy names).
pub(crate) fn unescape(s: &str) -> String {
    static CHARREF: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"&(#[0-9]+;?|#[xX][0-9a-fA-F]+;?|[^\t\n\x0c <&#;]{1,32};?)").unwrap());
    if !s.contains('&') {
        return s.to_string();
    }
    CHARREF.replace_all(s, |caps: &Captures| charref(&caps[1])).into_owned()
}

/// Names HTML5 also accepts without the trailing semicolon.
const LEGACY_ENTITIES: &str = "Aacute aacute Acirc acirc acute AElig aelig Agrave agrave AMP amp Aring aring \
    Atilde atilde Auml auml brvbar Ccedil ccedil cedil cent COPY copy curren deg divide Eacute eacute Ecirc \
    ecirc Egrave egrave ETH eth Euml euml frac12 frac14 frac34 GT gt Iacute iacute Icirc icirc iexcl Igrave \
    igrave iquest Iuml iuml laquo LT lt macr micro middot nbsp not Ntilde ntilde Oacute oacute Ocirc ocirc \
    Ograve ograve ordf ordm Oslash oslash Otilde otilde Ouml ouml para plusmn pound QUOT quot raquo REG reg \
    sect shy sup1 sup2 sup3 szlig THORN thorn times Uacute uacute Ucirc ucirc Ugrave ugrave uml Uuml uuml \
    Yacute yacute yen yuml";

/// What HTML5 maps the numeric references 0x80..=0x9F to (windows-1252).
const C1_REPLACEMENTS: &str = "\u{20ac}\u{81}\u{201a}\u{192}\u{201e}\u{2026}\u{2020}\u{2021}\u{2c6}\u{2030}\
    \u{160}\u{2039}\u{152}\u{8d}\u{17d}\u{8f}\u{90}\u{2018}\u{2019}\u{201c}\u{201d}\u{2022}\u{2013}\u{2014}\
    \u{2dc}\u{2122}\u{161}\u{203a}\u{153}\u{9d}\u{17e}\u{178}";

/// Python `html._replace_charref`.
fn charref(s: &str) -> String {
    if let Some(digits) = s.strip_prefix('#') {
        let digits = digits.trim_end_matches(';');
        let num = match digits.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16),
            None => digits.parse(),
        };
        // The regex only lets digits through, so an error is an overflow.
        return match num.unwrap_or(u32::MAX) {
            0 => "\u{fffd}".into(),
            0x0d => "\r".into(),
            n @ 0x80..=0x9f => C1_REPLACEMENTS.chars().nth(n as usize - 0x80).unwrap().to_string(),
            0xd800..=0xdfff | 0x110000.. => "\u{fffd}".into(),
            0x01..=0x08 | 0x0b | 0x0e..=0x1f | 0x7f | 0xfdd0..=0xfdef => String::new(),
            n if n & 0xfffe == 0xfffe => String::new(),
            n => char::from_u32(n).unwrap().to_string(),
        };
    }
    let named = |name: &str| {
        let i = html_escape::NAMED_ENTITIES.binary_search_by(|(n, _)| n.cmp(&name.as_bytes())).ok()?;
        Some(html_escape::NAMED_ENTITIES[i].1)
    };
    let exact = match s.strip_suffix(';') {
        Some(name) => named(name),
        None => LEGACY_ENTITIES.split_whitespace().find(|n| *n == s).and_then(named),
    };
    if let Some(value) = exact {
        return value.to_string();
    }
    // Longest legacy name that is a proper prefix, as the standard defines it.
    let prefix =
        LEGACY_ENTITIES.split_whitespace().filter(|n| n.len() < s.len() && s.starts_with(n)).max_by_key(|n| n.len());
    match prefix {
        Some(name) => format!("{}{}", named(name).unwrap(), &s[name.len()..]),
        None => format!("&{s}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unescape_matches_python() {
        // Expected values from CPython 3.13 `html.unescape`.
        let cases = [
            ("Naruto&#039;s", "Naruto's"),
            ("Rock Lee &amp; His", "Rock Lee & His"),
            ("&amp", "&"),
            ("&ampx;", "&x;"),
            ("&notit;", "\u{ac}it;"),
            ("&notin;", "\u{2209}"),
            ("&foo;", "&foo;"),
            ("&", "&"),
            ("&#;", "&#;"),
            ("&#x;", "&#x;"),
            ("&#65", "A"),
            ("&#x41;&#X42", "AB"),
            ("&#0;", "\u{fffd}"),
            ("&#13;", "\r"),
            ("&#1;", ""),
            ("&#x7f;", ""),
            ("&#128;", "\u{20ac}"),
            ("&#x81;", "\u{81}"),
            ("&#xd800;", "\u{fffd}"),
            ("&#99999999999999;", "\u{fffd}"),
            ("&#xfffe;&#x10ffff;", ""),
            ("&lt&gt", "<>"),
            ("&amp;lt;", "&lt;"),
            ("&nbsp;x", "\u{a0}x"),
            ("&AMP;&AMP", "&&"),
            ("&Amp;", "&Amp;"),
        ];
        for (input, want) in cases {
            assert_eq!(unescape(input), want, "{input:?}");
        }
    }

    #[test]
    fn printable_drops_what_python_isprintable_rejects() {
        assert_eq!(printable("A\x1b[2J B\u{a0}C\u{200b}D\u{2028}E\t"), "A[2J BCDE");
        assert_eq!(printable("Ünïcödé ok"), "Ünïcödé ok");
    }

    #[test]
    fn python_whitespace_includes_the_separators() {
        assert!(is_py_space('\x1f') && is_py_space('\u{3000}') && is_py_space('\u{85}'));
        assert!(!is_py_space('\u{200b}') && !is_py_space('x'));
    }
}
