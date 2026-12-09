//! Pick and resolve a playable stream from a list of hosters, with a liveness
//! check before a stream is accepted. Port of `aniworld_cli/resolve.py`.

use url::Url;

use crate::config::Prefs;
use crate::extractors::dispatch;
use crate::http::{Client, Error};
use crate::i18n::t;
use crate::models::{Hoster, Stream};

/// Status codes that mean "the CDN served us bytes" (206 = partial/Range reply).
const OK_STATUS: [u16; 2] = [200, 206];

/// Index of `item` in `list`, or `list.len()` when absent.
fn rank(list: &[String], item: &str) -> usize {
    list.iter().position(|x| x == item).unwrap_or(list.len())
}

/// Distinct languages offered, ordered by `prefs.languages`; unknown ones last (kept).
pub fn available_languages(hosters: &[Hoster], prefs: &Prefs) -> Vec<String> {
    let mut uniq: Vec<String> = Vec::new();
    for h in hosters {
        if !uniq.contains(&h.lang) {
            uniq.push(h.lang.clone());
        }
    }
    uniq.sort_by_key(|lang| rank(&prefs.languages, lang));
    uniq
}

/// Order hosters for resolution: with `language`, only that language, by
/// hoster priority; else by (language priority, hoster priority), dropping
/// languages that are not in the priority list.
pub fn order_hosters(hosters: &[Hoster], language: Option<&str>, prefs: &Prefs) -> Vec<Hoster> {
    let host_pri: Vec<String> = prefs.hosters.iter().map(|h| h.to_lowercase()).collect();
    let host_rank = |h: &Hoster| rank(&host_pri, &h.name.to_lowercase());
    let mut candidates: Vec<Hoster>;
    if let Some(language) = language {
        candidates = hosters
            .iter()
            .filter(|h| h.lang == language)
            .cloned()
            .collect();
        candidates.sort_by_key(host_rank);
    } else {
        candidates = hosters
            .iter()
            .filter(|h| prefs.languages.contains(&h.lang))
            .cloned()
            .collect();
        candidates.sort_by_key(|h| (rank(&prefs.languages, &h.lang), host_rank(h)));
    }
    candidates
}

/// First non-comment line of an m3u8, resolved against `base_url`.
pub fn first_entry(playlist: &str, base_url: &str) -> Option<String> {
    let line = playlist
        .split(['\r', '\n'])
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))?;
    // Like urljoin, an unusable base leaves the entry as is.
    Some(
        Url::parse(base_url)
            .and_then(|b| b.join(line))
            .map_or_else(|_| line.to_string(), String::from),
    )
}

/// Best-effort check that `stream` delivers bytes: HLS master -> variant ->
/// first segment must answer 200/206; progressive URLs are probed directly.
/// Network errors count as not live.
pub fn stream_is_live(client: &Client, stream: &Stream) -> bool {
    let headers: Vec<(&str, &str)> = stream
        .headers
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let mut target = stream.url.clone();
    if target.to_lowercase().contains(".m3u8") {
        let Ok(master) = client.fetch(&stream.url, &headers) else {
            return false;
        };
        if !OK_STATUS.contains(&master.status) {
            return false;
        }
        let Some(entry) = first_entry(&master.text, &stream.url) else {
            return true; // nothing to drill into; the master itself was OK
        };
        target = entry;
        if target.to_lowercase().contains(".m3u8") {
            let Ok(variant) = client.fetch(&target, &headers) else {
                return false;
            };
            if !OK_STATUS.contains(&variant.status) {
                return false;
            }
            let Some(segment) = first_entry(&variant.text, &target) else {
                return true;
            };
            target = segment;
        }
    }
    client
        .status(&target, &headers)
        .is_ok_and(|s| OK_STATUS.contains(&s))
}

/// Whether the site's `/r` link of `hoster` hands off to its captcha page
/// (not followed; body contains "frameBridge").
pub fn captcha_gated(client: &Client, hoster: &Hoster) -> Result<bool, Error> {
    if Url::parse(&hoster.redirect_url).map_or(true, |u| u.path() != "/r") {
        return Ok(false);
    }
    Ok(client
        .get_no_redirect(&hoster.redirect_url)?
        .text
        .contains("frameBridge"))
}

/// Try ordered hosters (only those with an extractor) until one yields a live
/// stream. Probes the first candidate's `/r` link once and returns
/// `Error::Captcha` when it is gated. `report` gets the status lines
/// (`resolving_hoster`, `extract_failed`, `stream_dead`, `resolved_stream`).
pub fn resolve_stream(
    client: &Client,
    hosters: &[Hoster],
    language: Option<&str>,
    prefs: &Prefs,
    report: &mut dyn FnMut(&str),
    verify: bool,
) -> Result<Option<(Stream, Hoster)>, Error> {
    let candidates: Vec<_> = order_hosters(hosters, language, prefs)
        .into_iter()
        .filter_map(|h| Some((dispatch(&h.name)?, h)))
        .collect();
    // Every /r link sits behind the same gate, so probing one is enough.
    if let Some((_, first)) = candidates.first()
        && captcha_gated(client, first)?
    {
        return Err(Error::Captcha {
            url: first.redirect_url.clone(),
        });
    }
    for (extract, hoster) in candidates {
        report(&t("resolving_hoster", &[&hoster.name]));
        let Some(stream) = extract(client, &hoster.redirect_url) else {
            report(&t("extract_failed", &[&hoster.name]));
            continue;
        };
        if verify && !stream_is_live(client, &stream) {
            report(&t("stream_dead", &[&hoster.name]));
            continue;
        }
        report(&t("resolved_stream", &[&hoster.name]));
        return Ok(Some((stream, hoster)));
    }
    Ok(None)
}
