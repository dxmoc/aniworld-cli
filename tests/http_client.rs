//! Smoke tests for the shared client; the full port of test_m15/test_m17 cookie
//! tests lives in the http agent's test files.
mod common;

use aniworld_cli::http::{Client, Error};
use common::{Reply, Server};

#[test]
fn retries_server_errors_then_returns_the_last_answer() {
    let server = Server::start(|_| Reply::new(502, "bad gateway"));
    let client = Client::new(&server.url, "ua", None).without_delays();
    let resp = client.get(&format!("{}/x", server.url), &[]).unwrap();
    assert_eq!(resp.status, 502);
    assert_eq!(server.requests().len(), 4);
}

#[test]
fn no_redirect_returns_the_redirect_itself() {
    let server = Server::start(|seen| {
        if seen.path == "/r" { Reply::redirect(302, "/target") } else { Reply::html("target") }
    });
    let client = Client::new(&server.url, "ua", None).without_delays();
    let resp = client.get_no_redirect(&format!("{}/r", server.url)).unwrap();
    assert_eq!(resp.status, 302);
    let followed = client.get(&format!("{}/r", server.url), &[]).unwrap();
    assert_eq!(followed.text, "target");
    assert!(followed.url.ends_with("/target"));
}

#[test]
fn query_headers_and_token_cookie_reach_the_site() {
    let server = Server::start(|_| Reply::html("ok"));
    let client = Client::new(&server.url, "test-agent", Some("abc%3D")).without_delays();
    client.get(&format!("{}/suche", server.url), &[("term", "one piece"), ("type", "shows")]).unwrap();
    let seen = &server.requests()[0];
    assert_eq!(seen.path, "/suche?term=one%20piece&type=shows");
    assert_eq!(seen.header("User-Agent"), Some("test-agent"));
    assert_eq!(seen.header("Accept-Language"), Some("de-DE,de;q=0.9,en;q=0.6"));
    assert_eq!(seen.header("Cookie"), Some("remember_token=abc%3D"));
}

#[test]
fn site_block_is_an_error_but_other_hosts_keep_their_403() {
    let server = Server::start(|_| Reply::new(403, "<html>ddos-guard</html>").header("Content-Type", "text/html"));
    let client = Client::new(&server.url, "ua", None).without_delays();
    match client.get(&format!("{}/anime/x", server.url), &[]) {
        Err(Error::Blocked { status: 403, protection, .. }) => assert_eq!(protection, "DDoS-Guard"),
        other => panic!("expected Blocked, got {other:?}"),
    }
    let other_host = format!("http://localhost:{}/seg.ts", server.port);
    assert_eq!(client.get(&other_host, &[]).unwrap().status, 403);
    assert_eq!(client.status(&other_host, &[]).unwrap(), 403);
}

#[test]
fn connection_refused_is_a_network_error() {
    let port = { std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port() };
    let client = Client::new("http://127.0.0.1:1", "ua", None).without_delays();
    assert!(matches!(client.fetch(&format!("http://127.0.0.1:{port}/"), &[]), Err(Error::Network(_))));
}
