//! Resolver tests: ordering (test_m4_voe, test_m7_language), liveness and
//! fallback (test_m9_liveness), captcha hand-off (test_m3), against a local server.
mod common;

use aniworld_cli::config::{LANG_ENG_SUB, LANG_GER_DUB, LANG_GER_SUB, Prefs};
use aniworld_cli::http::{Client, Error};
use aniworld_cli::models::{Hoster, Stream};
use aniworld_cli::resolve::{
    available_languages, captcha_gated, first_entry, order_hosters, resolve_stream, stream_is_live,
};
use base64::Engine;
use common::{Reply, Seen, Server, fixture};

fn h(name: &str, lang: &str) -> Hoster {
    Hoster {
        name: name.into(),
        lang_key: 0,
        lang: lang.into(),
        redirect_url: format!("/redirect/{name}-{lang}"),
    }
}

fn names_langs(hosters: &[Hoster]) -> Vec<(&str, &str)> {
    hosters
        .iter()
        .map(|h| (h.name.as_str(), h.lang.as_str()))
        .collect()
}

fn client(server: &Server) -> Client {
    Client::new(&server.url, "test-ua", None).without_delays()
}

/// `http://<host>` the request was sent to, for building absolute URLs in replies.
fn origin_of(seen: &Seen) -> String {
    format!("http://{}", seen.header("Host").unwrap())
}

/// A VOE embed page whose blob decodes to `json` (the inverse of the decode pipeline).
fn voe_page(json: &str) -> String {
    let b64 = |s: &str| base64::engine::general_purpose::STANDARD.encode(s);
    let shifted: String = b64(json)
        .chars()
        .rev()
        .map(|c| char::from_u32(c as u32 + 3).unwrap())
        .collect();
    let mut inner = b64(&shifted);
    inner.insert_str(4, "@$");
    let rot13: String = inner
        .chars()
        .map(|c| match c {
            'a'..='z' => ((c as u8 - b'a' + 13) % 26 + b'a') as char,
            'A'..='Z' => ((c as u8 - b'A' + 13) % 26 + b'A') as char,
            _ => c,
        })
        .collect();
    format!(
        r#"<script type="application/json">{}</script>"#,
        serde_json::json!([rot13])
    )
}

// --- ordering --------------------------------------------------------------

#[test]
fn order_prefers_language_then_hoster() {
    let hosters = [
        h("Vidoza", LANG_GER_SUB),
        h("VOE", LANG_ENG_SUB),
        h("Filemoon", LANG_GER_DUB),
        h("VOE", LANG_GER_DUB),
    ];
    let ordered = order_hosters(&hosters, None, &Prefs::default());
    // German dub first; within it, VOE outranks Filemoon. Then ger-sub, then eng-sub.
    assert_eq!(
        names_langs(&ordered),
        [
            ("VOE", LANG_GER_DUB),
            ("Filemoon", LANG_GER_DUB),
            ("Vidoza", LANG_GER_SUB),
            ("VOE", LANG_ENG_SUB)
        ]
    );
}

#[test]
fn order_drops_unknown_languages() {
    let hosters = [h("VOE", "lang-99"), h("VOE", LANG_GER_DUB)];
    assert_eq!(
        names_langs(&order_hosters(&hosters, None, &Prefs::default())),
        [("VOE", LANG_GER_DUB)]
    );
}

#[test]
fn order_respects_lang_override() {
    let prefs = Prefs {
        languages: vec!["eng-sub".into()],
        ..Prefs::default()
    };
    let hosters = [h("VOE", LANG_GER_DUB), h("VOE", LANG_ENG_SUB)];
    assert_eq!(
        names_langs(&order_hosters(&hosters, None, &prefs)),
        [("VOE", LANG_ENG_SUB)]
    );
}

#[test]
fn available_languages_ordered_by_priority() {
    let hosters = [
        h("VOE", LANG_ENG_SUB),
        h("Vidmoly", LANG_GER_DUB),
        h("VOE", LANG_GER_SUB),
        h("Doodstream", LANG_GER_DUB), // duplicate language
    ];
    assert_eq!(
        available_languages(&hosters, &Prefs::default()),
        [LANG_GER_DUB, LANG_GER_SUB, LANG_ENG_SUB]
    );
}

#[test]
fn available_languages_keeps_unknown_last() {
    let hosters = [h("VOE", "lang-9"), h("VOE", LANG_GER_DUB)];
    assert_eq!(
        available_languages(&hosters, &Prefs::default()),
        [LANG_GER_DUB, "lang-9"]
    );
}

#[test]
fn order_restricts_to_chosen_language() {
    let hosters = [
        h("VOE", LANG_GER_DUB),
        h("Vidmoly", LANG_GER_SUB),
        h("Filemoon", LANG_GER_SUB),
        h("VOE", LANG_GER_SUB),
    ];
    let ordered = order_hosters(&hosters, Some(LANG_GER_SUB), &Prefs::default());
    // Hoster priority within the language; unranked ones keep their page order.
    assert_eq!(
        names_langs(&ordered),
        [
            ("VOE", LANG_GER_SUB),
            ("Vidmoly", LANG_GER_SUB),
            ("Filemoon", LANG_GER_SUB)
        ]
    );
}

#[test]
fn order_language_allows_unknown_token() {
    let hosters = [h("VOE", "lang-9"), h("VOE", "ger-dub")];
    assert_eq!(
        names_langs(&order_hosters(&hosters, Some("lang-9"), &Prefs::default())),
        [("VOE", "lang-9")]
    );
}

#[test]
fn first_entry_skips_comments_and_joins_like_urljoin() {
    let base = "https://cdn/x/master.m3u8?t=1";
    assert_eq!(
        first_entry(
            "#EXTM3U\r\n\r\n#EXT-X-STREAM-INF:X=1\r\n  index.m3u8?t=1  \r\n",
            base
        )
        .unwrap(),
        "https://cdn/x/index.m3u8?t=1"
    );
    assert_eq!(
        first_entry("/hls/seg0.ts", base).unwrap(),
        "https://cdn/hls/seg0.ts"
    );
    assert_eq!(
        first_entry("https://other/seg.ts\nnext.ts", base).unwrap(),
        "https://other/seg.ts"
    );
    assert_eq!(first_entry("#EXTM3U\n#EXT-X-ENDLIST\n", base), None);
}

// --- liveness ----------------------------------------------------------------

/// master -> variant -> segment, the segment answering `segment_status`; unknown paths 404.
fn hls_server(segment_status: u16) -> Server {
    Server::start(move |seen| match seen.path.as_str() {
        "/x/master.m3u8" => Reply::new(200, "#EXTM3U\nindex.m3u8?t=1\n"),
        "/x/index.m3u8?t=1" => Reply::new(200, "#EXTM3U\nseg0.ts\n"),
        "/x/seg0.ts" => Reply::new(segment_status, ""),
        _ => Reply::new(404, ""),
    })
}

#[test]
fn hls_live_when_segment_ok() {
    let server = hls_server(200);
    let stream = Stream {
        url: format!("{}/x/master.m3u8", server.url),
        headers: vec![
            ("Referer".into(), "https://voe.example".into()),
            ("User-Agent".into(), "stream-ua".into()),
        ],
    };
    assert!(stream_is_live(&client(&server), &stream));
    let seen = server.requests();
    assert_eq!(
        seen.iter().map(|s| s.path.as_str()).collect::<Vec<_>>(),
        ["/x/master.m3u8", "/x/index.m3u8?t=1", "/x/seg0.ts"]
    );
    // Every hop carries the stream's own headers.
    assert!(
        seen.iter()
            .all(|s| s.header("Referer") == Some("https://voe.example"))
    );
    assert!(
        seen.iter()
            .all(|s| s.header("User-Agent") == Some("stream-ua"))
    );
}

#[test]
fn hls_dead_when_segment_403() {
    let server = hls_server(403);
    let stream = Stream {
        url: format!("{}/x/master.m3u8", server.url),
        headers: vec![],
    };
    assert!(!stream_is_live(&client(&server), &stream));
}

#[test]
fn progressive_live_and_dead() {
    let server = Server::start(|seen| match seen.path.as_str() {
        "/video.mp4" => Reply::new(200, "bytes"),
        "/partial.mp4" => Reply::new(206, "bytes"),
        _ => Reply::new(403, ""),
    });
    let live = |path: &str| {
        stream_is_live(
            &client(&server),
            &Stream {
                url: format!("{}{path}", server.url),
                headers: vec![],
            },
        )
    };
    assert!(live("/video.mp4"));
    assert!(live("/partial.mp4"));
    assert!(!live("/gone.mp4"));
}

#[test]
fn network_error_is_not_live() {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let client = Client::new("http://127.0.0.1:1", "ua", None).without_delays();
    let stream = Stream {
        url: format!("http://127.0.0.1:{port}/x/master.m3u8"),
        headers: vec![],
    };
    assert!(!stream_is_live(&client, &stream));
}

// --- resolve_stream ------------------------------------------------------------

/// VOE answers a stream whose segment is 403, Vidmoly a progressive file that loads.
fn hoster_server() -> Server {
    Server::start(|seen| match seen.path.as_str() {
        "/redirect/voe" => Reply::html(voe_page(&format!(
            r#"{{"source":"{}/voe/master.m3u8"}}"#,
            origin_of(seen)
        ))),
        "/redirect/vid" => Reply::html(format!(
            "sources: [{{ file: '{}/vid/video.mp4' }}]",
            origin_of(seen)
        )),
        "/redirect/broken" => Reply::html("<html>no player</html>"),
        "/voe/master.m3u8" => Reply::new(200, "#EXTM3U\nindex.m3u8\n"),
        "/voe/index.m3u8" => Reply::new(200, "#EXTM3U\nseg0.ts\n"),
        "/vid/video.mp4" => Reply::new(200, "bytes"),
        _ => Reply::new(403, ""),
    })
}

fn hoster(server: &Server, name: &str, path: &str) -> Hoster {
    Hoster {
        name: name.into(),
        lang_key: 1,
        lang: LANG_GER_DUB.into(),
        redirect_url: format!("{}{path}", server.url),
    }
}

#[test]
fn resolve_falls_back_to_next_hoster_when_first_is_dead() {
    let server = hoster_server();
    let hosters = [
        hoster(&server, "VOE", "/redirect/voe"),
        hoster(&server, "Vidmoly", "/redirect/vid"),
    ];
    let mut lines = Vec::new();
    let (stream, chosen) = resolve_stream(
        &client(&server),
        &hosters,
        Some(LANG_GER_DUB),
        &Prefs::default(),
        &mut |line: &str| lines.push(line.to_string()),
        true,
    )
    .unwrap()
    .expect("a live stream");

    assert_eq!(chosen.name, "Vidmoly");
    assert_eq!(stream.url, format!("{}/vid/video.mp4", server.url));
    assert_eq!(
        stream.headers,
        vec![
            ("Referer".into(), format!("{}/", server.url)),
            ("User-Agent".into(), "test-ua".into())
        ]
    );
    assert_eq!(
        lines,
        [
            "Resolving VOE...",
            "Stream from VOE is not playable (e.g. 403), trying the next hoster...",
            "Resolving Vidmoly...",
            "Vidmoly links fetched",
        ]
    );
    // The VOE stream was drilled down to its segment before it was given up.
    assert!(server.requests().iter().any(|s| s.path == "/voe/seg0.ts"));
}

#[test]
fn verify_false_accepts_first_without_checking() {
    let server = hoster_server();
    let hosters = [hoster(&server, "VOE", "/redirect/voe")];
    let (stream, chosen) = resolve_stream(
        &client(&server),
        &hosters,
        Some(LANG_GER_DUB),
        &Prefs::default(),
        &mut |_| {},
        false,
    )
    .unwrap()
    .expect("stream");
    assert_eq!(chosen.name, "VOE");
    assert_eq!(stream.url, format!("{}/voe/master.m3u8", server.url));
    assert_eq!(
        stream.headers,
        vec![
            ("Referer".into(), server.url.clone()),
            ("User-Agent".into(), "test-ua".into())
        ]
    );
    // The liveness check must not run.
    assert!(
        server
            .requests()
            .iter()
            .all(|s| !s.path.starts_with("/voe/"))
    );
}

#[test]
fn resolve_reports_extract_failure_and_skips_hosters_without_extractor() {
    let server = hoster_server();
    let hosters = [
        hoster(&server, "Doodstream", "/redirect/dood"),
        hoster(&server, "VOE", "/redirect/broken"),
        hoster(&server, "Vidmoly", "/redirect/vid"),
    ];
    let mut lines = Vec::new();
    let (_, chosen) = resolve_stream(
        &client(&server),
        &hosters,
        None,
        &Prefs::default(),
        &mut |line: &str| lines.push(line.to_string()),
        true,
    )
    .unwrap()
    .expect("stream");
    assert_eq!(chosen.name, "Vidmoly");
    assert_eq!(
        lines,
        [
            "Resolving VOE...",
            "Could not resolve VOE, trying the next hoster...",
            "Resolving Vidmoly...",
            "Vidmoly links fetched",
        ]
    );
    assert!(server.requests().iter().all(|s| s.path != "/redirect/dood"));
}

#[test]
fn resolve_returns_none_when_every_hoster_fails() {
    let server = hoster_server();
    let hosters = [hoster(&server, "VOE", "/redirect/broken")];
    let result = resolve_stream(
        &client(&server),
        &hosters,
        None,
        &Prefs::default(),
        &mut |_| {},
        true,
    )
    .unwrap();
    assert_eq!(result, None);
}

// --- captcha -------------------------------------------------------------------

#[test]
fn captcha_handoff_is_reported_not_treated_as_failed_hosters() {
    let server = Server::start(|seen| {
        if seen.path.starts_with("/r?") {
            Reply::html(fixture("captcha_handoff.html"))
        } else {
            Reply::new(404, "")
        }
    });
    // Like the episode page: every hoster behind the site's /r link; Doodstream has no extractor.
    let link = |lang: &str, name: &str, token: &str| Hoster {
        name: name.into(),
        lang_key: 1,
        lang: lang.into(),
        redirect_url: format!("{}/r?t={token}", server.url),
    };
    let hosters = [
        link(LANG_GER_DUB, "Doodstream", "dood"),
        link(LANG_GER_SUB, "VOE", "voe"),
        link(LANG_GER_SUB, "Vidmoly", "vid"),
    ];
    let mut lines = Vec::new();
    let result = resolve_stream(
        &client(&server),
        &hosters,
        None,
        &Prefs::default(),
        &mut |line: &str| lines.push(line.to_string()),
        true,
    );
    assert_eq!(
        result,
        Err(Error::Captcha {
            url: format!("{}/r?t=voe", server.url)
        })
    );
    assert!(lines.is_empty());
    let seen = server.requests();
    assert_eq!(
        seen.iter().map(|s| s.path.as_str()).collect::<Vec<_>>(),
        ["/r?t=voe"]
    );
}

#[test]
fn captcha_probe_does_not_follow_the_redirect() {
    let server = Server::start(|seen| match seen.path.as_str() {
        "/r?t=x" => Reply::redirect(302, "/hoster"),
        _ => Reply::html(fixture("captcha_handoff.html")),
    });
    let gated = captcha_gated(&client(&server), &hoster(&server, "VOE", "/r?t=x")).unwrap();
    assert!(!gated);
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn captcha_probe_only_checks_r_links() {
    let server = Server::start(|_| Reply::html(fixture("captcha_handoff.html")));
    assert!(!captcha_gated(&client(&server), &hoster(&server, "VOE", "/redirect/voe")).unwrap());
    assert!(server.requests().is_empty());
}
