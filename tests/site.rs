//! Ports of test_m2_search, test_m3_series_episode, test_m15_blocked and the
//! session part of test_m17_login, plus checks for what the port decides itself.
//! Offline: fixtures and a local server, no network.
mod common;

use std::sync::Arc;

use aniworld_cli::config::{self, DEFAULT_BASE_URL, DEFAULT_USER_AGENT, LANG_ENG_SUB, LANG_GER_DUB, LANG_GER_SUB};
use aniworld_cli::episode::{self, classify_language, parse_language_map};
use aniworld_cli::http::{Client, Error, Response, blocked_by};
use aniworld_cli::models::{Episode, Series};
use aniworld_cli::search::parse;
use aniworld_cli::series::{parse_episodes, parse_seasons};
use aniworld_cli::site::Site;
use common::{Reply, Server, fixture};

const BASE: &str = DEFAULT_BASE_URL;

fn site(server: &Server) -> Site {
    Site::new(Client::new(&server.url, "ua", None).without_delays())
}

fn paths(server: &Server) -> Vec<String> {
    server.requests().into_iter().map(|r| r.path).collect()
}

// --- test_m2_search ---------------------------------------------------------

fn card(slug: &str, title: &str) -> String {
    format!(
        r#"<div class="card cover-card"><a href="/anime/{slug}" class="show-cover"></a><h6 class="show-title">{title}</h6></div>"#
    )
}

fn slugs(series: &[Series]) -> Vec<&str> {
    series.iter().map(|s| s.slug.as_str()).collect()
}

#[test]
fn parse_keeps_only_series_roots() {
    let series = parse(&fixture("search_naruto.html"), "", BASE);
    assert!(!series.is_empty(), "expected at least one series");
    for s in &series {
        assert_eq!(s.url, format!("{BASE}/anime/{}", s.slug));
    }
}

#[test]
fn parse_dedupes_and_reads_titles() {
    let series = parse(&fixture("search_naruto.html"), "", BASE);
    let mut unique = slugs(&series);
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), series.len(), "slugs must be unique");
    assert_eq!(series.iter().find(|s| s.slug == "naruto").unwrap().title, "Naruto");
}

#[test]
fn parse_decodes_entities_in_title() {
    let series = parse(&fixture("search_naruto.html"), "", BASE);
    let spinoff = series.iter().find(|s| s.slug == "naruto-spin-off-rock-lee-his-ninja-pals").unwrap();
    assert_eq!(spinoff.title, "Naruto Spin-Off: Rock Lee & His Ninja Pals");
}

#[test]
fn parse_handles_garbage() {
    assert!(parse("", "", BASE).is_empty());
    assert!(parse(r#"<a href="/anime/x" class="show-cover"></a>"#, "", BASE).is_empty()); // outside a card
    assert!(parse(&card("x/staffel-1", "x"), "", BASE).is_empty());
}

#[test]
fn parse_moves_title_matches_first_keeping_site_order() {
    let markup: String = [
        ("toradora", "Toradora!"),
        ("frieren", "Frieren: Beyond"),
        ("berghof", "Die Kinder vom Berghof"),
        ("frieren-2", "Frieren 2"),
    ]
    .iter()
    .map(|(slug, title)| card(slug, title))
    .collect();
    assert_eq!(slugs(&parse(&markup, "frieren", BASE)), ["frieren", "frieren-2", "toradora", "berghof"]);
    assert_eq!(slugs(&parse(&markup, "", BASE))[0], "toradora");
}

#[test]
fn parse_reads_the_whole_fixture_like_python() {
    // Reference output of the Python parser (BeautifulSoup) on the same fixture.
    let series = parse(&fixture("search_naruto.html"), "naruto", "http://x");
    let got: Vec<(&str, &str)> = series.iter().map(|s| (s.slug.as_str(), s.title.as_str())).collect();
    assert_eq!(
        got,
        [
            ("naruto", "Naruto"),
            ("naruto-shippuden", "Naruto Shippuden"),
            ("naruto-spin-off-rock-lee-his-ninja-pals", "Naruto Spin-Off: Rock Lee & His Ninja Pals"),
            ("boruto-naruto-next-generations", "Boruto: Naruto Next Generations"),
        ]
    );
    assert_eq!(series[0].url, "http://x/anime/naruto");
}

#[test]
fn parse_title_falls_back_to_the_slug_and_double_unescapes() {
    let markup = format!(
        r#"<div class="cover-card"><a class="show-cover" href="/anime/no-title/"></a></div>{}{}{}"#,
        card("x", "  Tom &amp;amp;   Jerry\n"),
        card("x", "duplicate"),
        card("re-zero", "Re:<b>Zero</b> <i>-</i> Arc"),
    );
    let got: Vec<(String, String)> = parse(&markup, "", BASE).into_iter().map(|s| (s.slug, s.title)).collect();
    assert_eq!(
        got,
        [
            ("no-title".into(), "no-title".into()),
            ("x".into(), "Tom & Jerry".into()),
            // Text nodes join before splitting, as with BeautifulSoup's get_text().
            ("re-zero".into(), "Re:Zero - Arc".into()),
        ]
    );
}

#[test]
fn search_sends_the_stripped_query_and_parses_the_page() {
    let server = Server::start(|_| Reply::html(fixture("search_naruto.html")));
    let found = site(&server).search("  naruto shippuden \n").unwrap();
    assert_eq!(paths(&server), ["/suche?term=naruto%20shippuden&type=shows"]);
    assert_eq!(found[0].slug, "naruto-shippuden");
    assert_eq!(found[0].url, format!("{}/anime/naruto-shippuden", server.url));
}

// --- test_m3_series_episode -------------------------------------------------

#[test]
fn parse_seasons_includes_films_as_zero() {
    assert_eq!(parse_seasons(&fixture("series_naruto.html"), "naruto"), [0, 1, 2, 3, 4]);
}

#[test]
fn parse_episodes_staffel_one() {
    let eps = parse_episodes(&fixture("series_naruto.html"), "naruto", 1, BASE);
    assert!(!eps.is_empty(), "expected episodes for season 1");
    assert_eq!(eps[0].number, 1);
    assert_eq!(eps[0].season, 1);
    assert!(eps[0].url.ends_with("/anime/naruto/staffel-1/episode-1"));
    let nums: Vec<u32> = eps.iter().map(|e| e.number).collect();
    assert!(nums.windows(2).all(|w| w[0] < w[1]), "strictly increasing, no dupes");
    assert_eq!(eps[0].label(), "S01E01 – Wer ist Naruto?");
    // Same count and last entry as the Python parser.
    assert_eq!(eps.len(), 52);
    assert_eq!(eps[51].number, 52);
}

#[test]
fn parse_episodes_films() {
    let eps = parse_episodes(&fixture("films_naruto.html"), "naruto", 0, BASE);
    assert!(!eps.is_empty(), "expected film entries");
    assert!(eps.iter().all(|e| e.season == 0));
    assert!(eps[0].url.ends_with("/anime/naruto/staffel-0/episode-1"));
    assert!(eps[0].label().starts_with("Film 1"));
    // No German title: the original one is used; the site double-escapes entities.
    assert_eq!(eps[0].title, "Hidden Leaf Village Grand Sports Festival! [OVA]");
    assert_eq!(eps[1].title, "Geheimmission im Land des ewigen Schnees");
    assert_eq!(eps[5].title, "Naruto's ultimate heroes [OVA]");
    assert_eq!(eps.len(), 6);
}

#[test]
fn parse_episodes_without_title_table_and_with_escape_codes() {
    let nav = r#"<nav id="episode-nav"><a href="/anime/x/staffel-1/episode-1">1</a></nav>"#;
    assert_eq!(parse_episodes(nav, "x", 1, BASE)[0].title, "");
    let cell = "<table><tr class=\"episode-row\" onclick=\"window.location='/anime/x/staffel-1/episode-1'\">\
        <td class=\"episode-title-cell\"><strong> </strong><span>A\x1b[2J\n  B</span></td>\
        <td><span class=\"lang-chip__txt\">SUB</span></td></tr></table>";
    assert_eq!(parse_episodes(&format!("{nav}{cell}"), "x", 1, BASE)[0].title, "A[2J B");
}

#[test]
fn parse_episodes_dedupes_and_sorts_and_ignores_other_seasons() {
    let nav = r#"<nav id="episode-nav">
        <a href="/anime/x/staffel-1/episode-3/">3</a>
        <a href="/anime/x/staffel-1/episode-1">1</a>
        <a href="/anime/x/staffel-1/episode-3">3 again</a>
        <a href="/anime/x/staffel-2/episode-2">other season</a>
        <a href="/anime/y/staffel-1/episode-2">other series</a>
        <a href="/anime/x/staffel-1/episode-2/extra">deeper</a>
    </nav>"#;
    let eps = parse_episodes(nav, "x", 1, BASE);
    let got: Vec<(u32, &str)> = eps.iter().map(|e| (e.number, e.url.as_str())).collect();
    assert_eq!(
        got,
        [
            (1, "https://aniworld.to/anime/x/staffel-1/episode-1"),
            (3, "https://aniworld.to/anime/x/staffel-1/episode-3/")
        ]
    );
}

#[test]
fn series_page_is_fetched_once_and_serves_its_first_season() {
    let page = Arc::new(fixture("series_naruto.html"));
    let server = Server::start(move |_| Reply::html(page.as_str()));
    let site = site(&server);
    let naruto = Series { title: "Naruto".into(), slug: "naruto".into(), url: format!("{}/anime/naruto", server.url) };

    assert_eq!(site.list_seasons(&naruto).unwrap(), [0, 1, 2, 3, 4]);
    assert_eq!(site.list_episodes(&naruto, 1).unwrap().len(), 52);
    assert_eq!(site.list_seasons(&naruto).unwrap(), [0, 1, 2, 3, 4]);
    assert_eq!(paths(&server), ["/anime/naruto"]);
    // Any other season still needs its own page (the fake serves season 1 again).
    assert!(site.list_episodes(&naruto, 2).unwrap().is_empty());
    assert_eq!(paths(&server), ["/anime/naruto", "/anime/naruto/staffel-2"]);
}

#[test]
fn season_pages_are_cached_too() {
    let page = Arc::new(fixture("films_naruto.html"));
    let server = Server::start(move |_| Reply::html(page.as_str()));
    let site = site(&server);
    let naruto = Series { title: "Naruto".into(), slug: "naruto".into(), url: format!("{}/anime/naruto", server.url) };

    // Without the series page cached, the season page is fetched directly.
    let films = site.list_episodes(&naruto, 0).unwrap();
    assert_eq!(films.len(), 6);
    assert_eq!(films[0].url, format!("{}/anime/naruto/staffel-0/episode-1", server.url));
    assert_eq!(site.list_episodes(&naruto, 0).unwrap(), films);
    assert_eq!(paths(&server), ["/anime/naruto/staffel-0"]);
}

#[test]
fn failed_page_is_not_cached() {
    let server = Server::start(|_| Reply::new(404, ""));
    let site = site(&server);
    let naruto = Series { title: "Naruto".into(), slug: "naruto".into(), url: format!("{}/naruto", server.url) };
    assert!(site.list_seasons(&naruto).unwrap().is_empty());
    assert!(site.list_seasons(&naruto).unwrap().is_empty());
    assert_eq!(paths(&server), ["/naruto", "/naruto"]);
}

#[test]
fn language_map_derived_not_hardcoded() {
    let map = parse_language_map(&fixture("episode_naruto_s1e1.html"));
    // We do not assume which integer means what; the derived mapping covers all three tokens.
    for token in [LANG_GER_DUB, LANG_GER_SUB, LANG_ENG_SUB] {
        assert!(map.iter().any(|(_, t)| t == token), "{token} missing in {map:?}");
    }
    // Page order, as the Python parser sees it.
    assert_eq!(map, [(1, LANG_GER_DUB.into()), (3, LANG_GER_SUB.into()), (2, LANG_ENG_SUB.into())]);
}

#[test]
fn parse_hosters() {
    let hosters = episode::parse_hosters(&fixture("episode_naruto_s1e1.html"), BASE);
    assert!(!hosters.is_empty(), "expected hoster entries");
    assert!(hosters.iter().any(|h| h.name == "VOE"));
    for h in &hosters {
        assert!(h.redirect_url.starts_with(&format!("{BASE}/r?t=")));
        assert!([LANG_GER_DUB, LANG_GER_SUB, LANG_ENG_SUB].contains(&h.lang.as_str()) || h.lang.starts_with("lang-"));
    }
    // Same entries as the Python parser.
    assert_eq!(hosters.len(), 14);
    assert_eq!((hosters[0].name.as_str(), hosters[0].lang_key, hosters[0].lang.as_str()), ("VOE", 1, LANG_GER_DUB));
}

#[test]
fn language_map_keeps_first_position_and_last_label() {
    let markup = r#"
        <button data-play-url="/r?t=a" data-provider-name="VOE" data-language-id="2" data-language-label="Mystery">a</button>
        <button data-play-url="/r?t=b" data-provider-name="VOE" data-language-id=" 1 " data-language-label="Deutsch">b</button>
        <button data-play-url="/r?t=c" data-provider-name="VOE" data-language-id="2" data-language-label="English Sub">c</button>
        <button data-play-url="/r?t=d" data-provider-name="VOE" data-language-id="x" data-language-label="Deutsch">d</button>
        <button data-play-url="/x" data-provider-name="Other" data-language-id="7">e</button>"#;
    assert_eq!(parse_language_map(markup), [(2, LANG_ENG_SUB.into()), (1, LANG_GER_DUB.into()), (7, "lang-7".into())]);
}

#[test]
fn hosters_skip_foreign_targets_and_blank_names() {
    let markup = r#"
        <button data-play-url="/r?t=1" data-provider-name="  VOE " data-language-id="5">ok</button>
        <button data-play-url="https://evil/r?t=2" data-provider-name="VOE" data-language-id="1">abs</button>
        <button data-play-url="/r?t=3" data-provider-name="  " data-language-id="1">blank</button>
        <button data-play-url="/r?t=4" data-provider-name="Vidmoly" data-language-id="1" data-language-label="Deutsch · Untertitel">sub</button>"#;
    let got: Vec<(String, i64, String, String)> = episode::parse_hosters(markup, "http://b")
        .into_iter()
        .map(|h| (h.name, h.lang_key, h.lang, h.redirect_url))
        .collect();
    assert_eq!(
        got,
        [
            ("VOE".into(), 5, "lang-5".into(), "http://b/r?t=1".into()),
            ("Vidmoly".into(), 1, LANG_GER_SUB.into(), "http://b/r?t=4".into()),
        ]
    );
}

#[test]
fn classify_language_labels() {
    assert_eq!(classify_language("Deutsch · Synchron"), LANG_GER_DUB);
    assert_eq!(classify_language("Deutsch · Untertitel"), LANG_GER_SUB);
    assert_eq!(classify_language("Englisch · Untertitel"), LANG_ENG_SUB);
    assert_eq!(classify_language("English Sub"), LANG_ENG_SUB);
    assert_eq!(classify_language("GERMAN"), LANG_GER_DUB);
    assert_eq!(classify_language("English"), LANG_ENG_SUB);
    assert_eq!(classify_language("Japanisch"), "");
    assert_eq!(classify_language(""), "");
}

#[test]
fn list_hosters_reads_the_episode_page() {
    let page = Arc::new(fixture("episode_naruto_s1e1.html"));
    let server = Server::start(move |_| Reply::html(page.as_str()));
    let episode = Episode {
        series_slug: "naruto".into(),
        url: format!("{}/anime/naruto/staffel-1/episode-1", server.url),
        season: 1,
        number: 1,
        title: String::new(),
    };
    let hosters = site(&server).list_hosters(&episode).unwrap();
    assert_eq!(hosters.len(), 14);
    assert_eq!(hosters[0].redirect_url, format!("{}/r?t=TOKEN", server.url));
    assert_eq!(paths(&server), ["/anime/naruto/staffel-1/episode-1"]);
}

// --- test_m15_blocked -------------------------------------------------------

const DDOS_GUARD_PAGE: &str = "<html><head><title>403 Forbidden</title></head>\
    <body><center><h1>403 Forbidden</h1></center><hr><center>nginx</center></body></html>";
const CLOUDFLARE_PAGE: &str = "<html><body>Just a moment...</body></html>";

fn fake(status: u16, body: &str, ctype: &str, server: &str) -> Response {
    Response {
        status,
        url: String::new(),
        headers: vec![("Content-Type".into(), ctype.into()), ("Server".into(), server.into())],
        text: body.into(),
    }
}

fn serve(status: u16, body: &'static str, server: &'static str) -> Server {
    Server::start(move |_| Reply::new(status, body).header("Content-Type", "text/html").header("Server", server))
}

#[test]
fn ddos_guard_403_is_named() {
    assert_eq!(blocked_by(&fake(403, DDOS_GUARD_PAGE, "text/html", "ddos-guard")).as_deref(), Some("DDoS-Guard"));
}

#[test]
fn cloudflare_challenge_is_named() {
    assert_eq!(blocked_by(&fake(503, CLOUDFLARE_PAGE, "text/html", "cloudflare")).as_deref(), Some("Cloudflare"));
}

#[test]
fn generic_html_403_reports_the_server() {
    assert_eq!(blocked_by(&fake(403, "<html>no</html>", "text/html", "nginx")).as_deref(), Some("nginx"));
}

#[test]
fn html_403_without_a_server_header_is_still_a_block() {
    assert_eq!(blocked_by(&fake(403, "<html>no</html>", "text/html", "")).as_deref(), Some("an unidentified filter"));
}

#[test]
fn json_403_is_left_to_the_caller() {
    // An API-level refusal is not a block; the caller decides what to do with it.
    assert_eq!(blocked_by(&fake(403, r#"{"error": "nope"}"#, "application/json", "nginx")), None);
}

#[test]
fn http_404_is_missing_content_not_a_block() {
    assert_eq!(blocked_by(&fake(404, DDOS_GUARD_PAGE, "text/html", "ddos-guard")), None);
}

#[test]
fn site_page_raises_blocked() {
    let server = serve(403, DDOS_GUARD_PAGE, "ddos-guard");
    let client = Client::new(&server.url, "ua", None).without_delays();
    let err = client.get(&format!("{}/ajax/search", server.url), &[]).unwrap_err();
    let Error::Blocked { status, ref protection, .. } = err else { panic!("expected Blocked, got {err:?}") };
    assert_eq!(status, 403);
    assert_eq!(protection, "DDoS-Guard");
    assert!(!err.is_cloudflare());
}

#[test]
fn hoster_cdn_keeps_its_own_403() {
    // resolve probes a segment on purpose and falls through to the next hoster
    // on 403, so a media response must stay a response.
    let server = serve(403, "", "ddos-guard");
    let client = Client::new(&server.url, "ua", None).without_delays();
    let cdn = format!("http://localhost:{}/stream/master.m3u8", server.port);
    assert_eq!(client.get(&cdn, &[]).unwrap().status, 403);
}

#[test]
fn search_raises_instead_of_returning_nothing() {
    let server = serve(403, DDOS_GUARD_PAGE, "ddos-guard");
    assert!(matches!(site(&server).search("frieren"), Err(Error::Blocked { .. })));
}

#[test]
fn soft_block_with_http_200_is_not_an_empty_result() {
    // A challenge or maintenance page can arrive with 200 and an HTML body.
    let server = serve(200, CLOUDFLARE_PAGE, "cloudflare");
    match site(&server).search("frieren") {
        Err(Error::Blocked { protection, status: 200, url }) => {
            assert_eq!(protection, "an HTML page");
            assert_eq!(url, format!("{}/suche", server.url));
        }
        other => panic!("expected Blocked, got {other:?}"),
    }
}

#[test]
fn empty_query_still_returns_nothing_without_a_request() {
    let server = serve(403, DDOS_GUARD_PAGE, "ddos-guard");
    assert!(site(&server).search("   ").unwrap().is_empty());
    assert!(server.requests().is_empty());
}

// --- test_m17_login (session part) ------------------------------------------

const TOKEN: &str = "s3cr3t-remember-token-value";

fn cookie_seen(client: &Client, url: &str, server: &Server) -> Option<String> {
    client.get(url, &[]).unwrap();
    server.requests().last().unwrap().header("Cookie").map(String::from)
}

#[test]
fn session_sends_cookie_to_site_host() {
    let server = Server::start(|_| Reply::html("ok"));
    let client = Client::new(&server.url, "ua", Some(TOKEN)).without_delays();
    let url = format!("{}/anime/x", server.url);
    assert_eq!(cookie_seen(&client, &url, &server), Some(format!("remember_token={TOKEN}")));
}

#[test]
fn session_respects_base_url_host() {
    // A mirror as base URL: the cookie belongs to its host, not to the default one.
    let server = Server::start(|_| Reply::html("ok"));
    let mirror = format!("http://localhost:{}", server.port);
    let client = Client::new(&mirror, "ua", Some(TOKEN)).without_delays();
    assert_eq!(cookie_seen(&client, &format!("{mirror}/x"), &server), Some(format!("remember_token={TOKEN}")));
    assert_eq!(cookie_seen(&client, &format!("{}/x", server.url), &server), None);
}

#[test]
fn session_without_token_has_no_cookie() {
    let server = Server::start(|_| Reply::html("ok"));
    let client = Client::new(&server.url, "ua", None).without_delays();
    assert_eq!(cookie_seen(&client, &format!("{}/x", server.url), &server), None);
}

#[test]
fn cookie_not_sent_to_other_hosts() {
    let server = Server::start(|_| Reply::html("ok"));
    let client = Client::new(&server.url, "ua", Some(TOKEN)).without_delays();
    let site_cookie = cookie_seen(&client, &format!("{}/r?t=1", server.url), &server).unwrap_or_default();
    assert!(site_cookie.contains("remember_token="));
    assert_eq!(cookie_seen(&client, &format!("http://localhost:{}/e/x", server.port), &server), None);
    assert!(client.fetch(&format!("http://localhost:{}/e/y", server.port), &[]).is_ok());
    assert_eq!(server.requests().last().unwrap().header("Cookie"), None);
}

#[test]
fn new_session_has_helpers_but_no_cookie() {
    // The session check_token builds: UA and retries, no saved token.
    let server = Server::start(|_| Reply::new(502, ""));
    let client = Client::new(&server.url, DEFAULT_USER_AGENT, None).without_delays();
    client.get(&format!("{}/", server.url), &[]).unwrap();
    let seen = server.requests();
    assert_eq!(seen.len(), 1 + config::MAX_RETRIES as usize);
    assert_eq!(seen[0].header("User-Agent"), Some(DEFAULT_USER_AGENT));
    assert!(seen.iter().all(|r| r.header("Cookie").is_none()));
}
