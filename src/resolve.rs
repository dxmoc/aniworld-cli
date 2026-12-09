//! Pick and resolve a playable stream from a list of hosters, with a liveness
//! check before a stream is accepted. Port of `aniworld_cli/resolve.py`.

use crate::config::Prefs;
use crate::http::{Client, Error};
use crate::models::{Hoster, Stream};

/// Distinct languages offered, ordered by `prefs.languages`; unknown ones last (kept).
pub fn available_languages(hosters: &[Hoster], prefs: &Prefs) -> Vec<String> {
    let _ = (hosters, prefs);
    todo!()
}

/// Order hosters for resolution: with `language`, only that language, by
/// hoster priority; else by (language priority, hoster priority), dropping
/// languages that are not in the priority list.
pub fn order_hosters(hosters: &[Hoster], language: Option<&str>, prefs: &Prefs) -> Vec<Hoster> {
    let _ = (hosters, language, prefs);
    todo!()
}

/// First non-comment line of an m3u8, resolved against `base_url`.
pub fn first_entry(playlist: &str, base_url: &str) -> Option<String> {
    let _ = (playlist, base_url);
    todo!()
}

/// Best-effort check that `stream` delivers bytes: HLS master -> variant ->
/// first segment must answer 200/206; progressive URLs are probed directly.
/// Network errors count as not live.
pub fn stream_is_live(client: &Client, stream: &Stream) -> bool {
    let _ = (client, stream);
    todo!()
}

/// Whether the site's `/r` link of `hoster` hands off to its captcha page
/// (not followed; body contains "frameBridge").
pub fn captcha_gated(client: &Client, hoster: &Hoster) -> Result<bool, Error> {
    let _ = (client, hoster);
    todo!()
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
    let _ = (client, hosters, language, prefs, report, verify);
    todo!()
}
