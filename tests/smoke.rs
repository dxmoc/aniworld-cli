mod common;

#[test]
fn server_serves_and_records() {
    let server = common::Server::start(|seen| common::Reply::html(format!("hello {}", seen.path)));
    let url = format!("{}/x?a=1", server.url);
    let body = ureq::get(&url).call().unwrap().into_body().read_to_string().unwrap();
    assert_eq!(body, "hello /x?a=1");
    assert_eq!(server.requests()[0].path, "/x?a=1");
    assert!(common::fixture("search_naruto.html").contains("cover-card"));
}
