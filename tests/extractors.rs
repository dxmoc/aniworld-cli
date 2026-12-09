//! Extractor tests: offline parsing (ports of test_m4_voe / test_m5_extractors)
//! and the full extract flows against a local server.
mod common;

use aniworld_cli::extractors::{vidmoly, voe};
use aniworld_cli::http::Client;
use common::{Reply, Server, fixture};

#[test]
fn voe_parse_embed_yields_stream_url() {
    let url = voe::parse_embed(&fixture("voe_mirror.html")).expect("stream url");
    assert!(url.starts_with("https://"));
    // Prefers the HLS source for this fixture.
    assert!(url.contains(".m3u8"));
}

#[test]
fn voe_parse_embed_handles_junk() {
    assert_eq!(voe::parse_embed("<html>no json here</html>"), None);
    assert_eq!(
        voe::parse_embed(r#"<script type="application/json">["not-base64"]</script>"#),
        None
    );
}

#[test]
fn vidmoly_parse_embed() {
    let url = vidmoly::parse_embed(&fixture("embed_vidmoly.html")).expect("stream url");
    assert!(url.ends_with(".m3u8") || url.contains(".m3u8?"));
    assert!(url.starts_with("https://"));
}

#[test]
fn vidmoly_parse_embed_none() {
    assert_eq!(vidmoly::parse_embed("<html>nothing</html>"), None);
}

#[test]
fn voe_extract_follows_the_js_bounce_to_the_mirror() {
    // Same server under two origins, so "origin of the previous/final page" is observable.
    let server = Server::start(|seen| {
        let port = seen
            .header("Host")
            .unwrap()
            .rsplit(':')
            .next()
            .unwrap()
            .to_string();
        match seen.path.as_str() {
            "/e/yda8qozrvf1c" if seen.header("Host").unwrap().starts_with("127.0.0.1") => {
                Reply::html(fixture("voe_embed.html").replace(
                    "https://juliewomanwish.com",
                    &format!("http://localhost:{port}"),
                ))
            }
            "/e/yda8qozrvf1c" => Reply::html(fixture("voe_mirror.html")),
            _ => Reply::new(404, ""),
        }
    });
    let client = Client::new("https://aniworld.example", "test-ua", None).without_delays();
    let stream = voe::extract(&client, &format!("{}/e/yda8qozrvf1c", server.url)).expect("stream");

    assert_eq!(
        Some(stream.url.clone()),
        voe::parse_embed(&fixture("voe_mirror.html"))
    );
    let mirror = format!("http://localhost:{}", server.port);
    assert_eq!(
        stream.headers,
        vec![
            ("Referer".into(), mirror),
            ("User-Agent".into(), "test-ua".into())
        ]
    );
    let seen = server.requests();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0].header("Referer"), None);
    assert_eq!(
        seen[1].header("Host"),
        Some(format!("localhost:{}", server.port).as_str())
    );
    assert_eq!(seen[1].header("Referer"), Some(server.url.as_str()));
}

#[test]
fn voe_extract_gives_up_after_three_bounces() {
    let server = Server::start(|seen| {
        let host = seen.header("Host").unwrap().to_string();
        Reply::html(fixture("embed_voe.html").replace(
            "https://juliewomanwish.com/e/l2pwwfwxravg",
            &format!("http://{host}/loop"),
        ))
    });
    let client = Client::new("https://aniworld.example", "ua", None).without_delays();
    assert_eq!(
        voe::extract(&client, &format!("{}/e/start", server.url)),
        None
    );
    assert_eq!(server.requests().len(), 4);
}

#[test]
fn voe_extract_network_error_is_none() {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let client = Client::new("https://aniworld.example", "ua", None).without_delays();
    assert_eq!(
        voe::extract(&client, &format!("http://127.0.0.1:{port}/e/x")),
        None
    );
}

#[test]
fn vidmoly_extract_sends_site_referer_and_uses_the_final_origin() {
    let server = Server::start(|seen| match seen.path.as_str() {
        "/redirect/vid" => {
            let port = seen
                .header("Host")
                .unwrap()
                .rsplit(':')
                .next()
                .unwrap()
                .to_string();
            Reply::redirect(302, &format!("http://localhost:{port}/embed-abc.html"))
        }
        "/embed-abc.html" => Reply::html(fixture("embed_vidmoly.html")),
        _ => Reply::new(404, ""),
    });
    let client = Client::new("https://aniworld.example", "test-ua", None).without_delays();
    let stream =
        vidmoly::extract(&client, &format!("{}/redirect/vid", server.url)).expect("stream");

    assert_eq!(
        Some(stream.url.clone()),
        vidmoly::parse_embed(&fixture("embed_vidmoly.html"))
    );
    let referer = format!("http://localhost:{}/", server.port);
    assert_eq!(
        stream.headers,
        vec![
            ("Referer".into(), referer),
            ("User-Agent".into(), "test-ua".into())
        ]
    );
    assert_eq!(
        server.requests()[0].header("Referer"),
        Some("https://aniworld.example/")
    );
}

#[test]
fn vidmoly_extract_without_sources_is_none() {
    let server = Server::start(|_| Reply::html("<html>File was deleted</html>"));
    let client = Client::new("https://aniworld.example", "ua", None).without_delays();
    assert_eq!(
        vidmoly::extract(&client, &format!("{}/embed-x.html", server.url)),
        None
    );
}
