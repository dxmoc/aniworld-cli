//! Shared HTTP client: realistic UA, timeouts, retry/backoff, polite delay,
//! cookie jar, and bot-protection detection for the site's own pages.
//! Port of `aniworld_cli/http.py`.

use std::fmt;

/// Statuses a bot protection answers with (Cloudflare challenge, DDoS-Guard 403).
pub const BLOCK_STATUSES: [u16; 2] = [403, 503];
pub const CLOUDFLARE_MARKERS: [&str; 4] =
    ["just a moment", "cf-chl", "challenge-platform", "cf-browser-verification"];
pub const DDOS_GUARD_MARKERS: [&str; 2] = ["ddos-guard", "ddos guard"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The site answered with a bot-protection page instead of content
    /// (Python `Blocked`). `protection` names what answered, e.g. "Cloudflare".
    Blocked { url: String, status: u16, protection: String },
    /// The site's `/r` hoster link answered with its captcha hand-off page
    /// (Python `CaptchaRequired`).
    Captcha { url: String },
    /// Transport failure: DNS, connect, timeout, TLS, broken body
    /// (Python `requests.RequestException`).
    Network(String),
}

impl Error {
    pub fn is_cloudflare(&self) -> bool {
        matches!(self, Error::Blocked { protection, .. } if protection == "Cloudflare")
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Blocked { url, status, protection } => write!(f, "{protection} blocked {url} (HTTP {status})"),
            Error::Captcha { url } => write!(f, "captcha required for {url}"),
            Error::Network(msg) => write!(f, "network error: {msg}"),
        }
    }
}

impl std::error::Error for Error {}

/// A fully read response.
#[derive(Debug, Clone, Default)]
pub struct Response {
    pub status: u16,
    /// Final URL after redirects (Python `resp.url`).
    pub url: String,
    /// Header names as received; look them up with `header`.
    pub headers: Vec<(String, String)>,
    /// Body decoded as UTF-8 (lossy).
    pub text: String,
}

impl Response {
    /// Case-insensitive header lookup (first match).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    /// Python `resp.ok`: status below 400.
    pub fn ok(&self) -> bool {
        self.status < 400
    }
}

/// Name the bot protection behind `resp`, or None when it is content
/// (Python `blocked_by`).
pub fn blocked_by(resp: &Response) -> Option<String> {
    let _ = resp;
    todo!("port http.blocked_by")
}

/// The process-wide session (Python `requests.Session` + `get_session`).
pub struct Client {
    // Implementation detail of the http module (ureq agent, throttle clock, ...).
}

impl Client {
    /// Python `new_session` + `_set_login_cookie`: default headers `User-Agent`
    /// and `Accept-Language: de-DE,de;q=0.9,en;q=0.6`, retries, a cookie jar,
    /// proxy from the environment (HTTP(S)_PROXY, like requests). `token`
    /// becomes the `remember_token` cookie for the host of `base_url` only.
    pub fn new(base_url: &str, user_agent: &str, token: Option<&str>) -> Client {
        let _ = (base_url, user_agent, token);
        todo!("port http.new_session")
    }

    pub fn base_url(&self) -> &str {
        todo!()
    }

    pub fn user_agent(&self) -> &str {
        todo!()
    }

    /// Python `http.get(url, params=query)`: polite delay, retries, follows
    /// redirects, and `Error::Blocked` for a bot-protection page from the
    /// site's own host (never for other hosts: hoster CDNs answer 403 on purpose).
    pub fn get(&self, url: &str, query: &[(&str, &str)]) -> Result<Response, Error> {
        let _ = (url, query);
        todo!("port http.get")
    }

    /// Like `get`, but does not follow redirects (Python `allow_redirects=False`).
    pub fn get_no_redirect(&self, url: &str) -> Result<Response, Error> {
        let _ = url;
        todo!()
    }

    /// Python `session.get(url, headers=...)` as the extractors use it: retries
    /// and cookies, follows redirects, no polite delay, no block check.
    pub fn fetch(&self, url: &str, headers: &[(&str, &str)]) -> Result<Response, Error> {
        let _ = (url, headers);
        todo!()
    }

    /// Status of a GET to `url` without downloading the body (Python
    /// `session.get(..., stream=True)` then `close()`), for the liveness probe.
    pub fn status(&self, url: &str, headers: &[(&str, &str)]) -> Result<u16, Error> {
        let _ = (url, headers);
        todo!()
    }
}
