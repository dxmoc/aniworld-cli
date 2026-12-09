//! Shared HTTP client: realistic UA, timeouts, retry/backoff, polite delay,
//! cookie jar, and bot-protection detection for the site's own pages.
//! Port of `aniworld_cli/http.py`.

use std::fmt;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use ureq::ResponseExt;
use url::Url;

use crate::config;

/// Statuses a bot protection answers with (Cloudflare challenge, DDoS-Guard 403).
pub const BLOCK_STATUSES: [u16; 2] = [403, 503];
pub const CLOUDFLARE_MARKERS: [&str; 4] = ["just a moment", "cf-chl", "challenge-platform", "cf-browser-verification"];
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
    if !BLOCK_STATUSES.contains(&resp.status) {
        return None;
    }
    let server = resp.header("Server").unwrap_or("").to_lowercase();
    let body: String = resp.text.chars().take(4000).collect::<String>().to_lowercase();
    if server.contains("cloudflare") && CLOUDFLARE_MARKERS.iter().any(|m| body.contains(m)) {
        return Some("Cloudflare".into());
    }
    if server.contains("ddos-guard") || DDOS_GUARD_MARKERS.iter().any(|m| body.contains(m)) {
        return Some("DDoS-Guard".into());
    }
    let html = resp.header("Content-Type").unwrap_or("").to_lowercase().contains("html");
    if resp.status == 403 && html {
        return Some(if server.is_empty() { "an unidentified filter".into() } else { server });
    }
    None
}

/// Retried like urllib3's `Retry(status_forcelist=...)`.
const RETRY_STATUSES: [u16; 5] = [429, 500, 502, 503, 504];
/// Longest wait a `Retry-After` header can ask for.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(30);

/// `host:port` of a URL, the part Python's `urlparse(...).netloc` compares.
fn netloc(url: &str) -> Option<(String, Option<u16>)> {
    let parsed = Url::parse(url).ok()?;
    Some((parsed.host_str()?.to_lowercase(), parsed.port_or_known_default()))
}

/// The process-wide session (Python `requests.Session` + `get_session`).
pub struct Client {
    agent: ureq::Agent,
    base_url: String,
    user_agent: String,
    last_request: Mutex<Option<Instant>>,
    delay: Duration,
    backoff: f64,
}

impl Client {
    /// Python `new_session` + `_set_login_cookie`: default headers `User-Agent`
    /// and `Accept-Language: de-DE,de;q=0.9,en;q=0.6`, retries, a cookie jar,
    /// proxy from the environment (HTTP(S)_PROXY) or, on Windows, the system
    /// proxy settings, like requests. `token`
    /// becomes the `remember_token` cookie for the host of `base_url` only.
    pub fn new(base_url: &str, user_agent: &str, token: Option<&str>) -> Client {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .user_agent(user_agent)
            .timeout_connect(Some(config::CONNECT_TIMEOUT))
            .timeout_per_read(Some(config::READ_TIMEOUT))
            .build()
            .into();
        if let (Some(token), Ok(uri)) = (token, base_url.parse::<ureq::http::Uri>()) {
            // Host-only cookie: never sent to hoster or CDN hosts.
            if let Ok(cookie) = ureq::Cookie::parse(format!("{}={token}; Path=/", crate::auth::COOKIE_NAME), &uri) {
                let _ = agent.cookie_jar_lock().insert(cookie, &uri);
            }
        }
        Client {
            agent,
            base_url: base_url.to_string(),
            user_agent: user_agent.to_string(),
            last_request: Mutex::new(None),
            delay: config::REQUEST_DELAY,
            backoff: config::BACKOFF_FACTOR,
        }
    }

    /// No polite delay and no retry backoff, for tests against a local server.
    pub fn without_delays(mut self) -> Client {
        self.delay = Duration::ZERO;
        self.backoff = 0.0;
        self
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn user_agent(&self) -> &str {
        &self.user_agent
    }

    /// Python `http.get(url, params=query)`: polite delay, retries, follows
    /// redirects, and `Error::Blocked` for a bot-protection page from the
    /// site's own host (never for other hosts: hoster CDNs answer 403 on purpose).
    pub fn get(&self, url: &str, query: &[(&str, &str)]) -> Result<Response, Error> {
        self.throttle();
        let resp = self.send(url, query, &[], true)?;
        self.check_block(url, resp)
    }

    /// Like `get`, but does not follow redirects (Python `allow_redirects=False`).
    pub fn get_no_redirect(&self, url: &str) -> Result<Response, Error> {
        self.throttle();
        let resp = self.send(url, &[], &[], false)?;
        self.check_block(url, resp)
    }

    /// Python `session.get(url, headers=...)` as the extractors use it: retries
    /// and cookies, follows redirects, no polite delay, no block check.
    pub fn fetch(&self, url: &str, headers: &[(&str, &str)]) -> Result<Response, Error> {
        self.send(url, &[], headers, true)
    }

    /// Status of a GET to `url` without downloading the body (Python
    /// `session.get(..., stream=True)` then `close()`), for the liveness probe.
    pub fn status(&self, url: &str, headers: &[(&str, &str)]) -> Result<u16, Error> {
        self.call(url, &[], headers, true).map(|r| r.status().as_u16())
    }

    /// Keep a small minimum gap between requests to the site.
    fn throttle(&self) {
        let mut last = self.last_request.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(wait) = last.and_then(|at| self.delay.checked_sub(at.elapsed())) {
            std::thread::sleep(wait);
        }
        *last = Some(Instant::now());
    }

    /// Checks the requested `url`, not the final one: a site page redirected to
    /// another host that answers with a challenge is still a blocked site page.
    fn check_block(&self, url: &str, resp: Response) -> Result<Response, Error> {
        if netloc(url).is_none() || netloc(url) != netloc(&self.base_url) {
            return Ok(resp);
        }
        match blocked_by(&resp) {
            Some(protection) => Err(Error::Blocked { url: url.to_string(), status: resp.status, protection }),
            None => Ok(resp),
        }
    }

    fn send(
        &self,
        url: &str,
        query: &[(&str, &str)],
        headers: &[(&str, &str)],
        redirects: bool,
    ) -> Result<Response, Error> {
        let mut resp = self.call(url, query, headers, redirects)?;
        let final_url = resp.get_uri().to_string();
        let status = resp.status().as_u16();
        let headers = resp
            .headers()
            .iter()
            .map(|(k, v)| (k.as_str().to_string(), String::from_utf8_lossy(v.as_bytes()).into_owned()))
            .collect();
        let bytes = resp.body_mut().read_to_vec().map_err(|e| Error::Network(e.to_string()))?;
        Ok(Response { status, url: final_url, headers, text: String::from_utf8_lossy(&bytes).into_owned() })
    }

    /// One GET with urllib3-style retries: up to MAX_RETRIES more attempts on
    /// transport errors and retryable statuses; the last response is returned
    /// as is once retries run out (Python `raise_on_status=False`).
    fn call(
        &self,
        url: &str,
        query: &[(&str, &str)],
        headers: &[(&str, &str)],
        redirects: bool,
    ) -> Result<ureq::http::Response<ureq::Body>, Error> {
        let mut attempt = 0;
        loop {
            let mut req = self.agent.get(url).header("Accept-Language", "de-DE,de;q=0.9,en;q=0.6");
            for (k, v) in query {
                req = req.query(*k, *v);
            }
            for (k, v) in headers {
                req = req.header(*k, *v);
            }
            let result = req.config().max_redirects(if redirects { 10 } else { 0 }).build().call();
            let retry_after = match &result {
                Ok(r) if RETRY_STATUSES.contains(&r.status().as_u16()) => Some(
                    r.headers()
                        .get("Retry-After")
                        .and_then(|v| v.to_str().ok()?.trim().parse::<u64>().ok())
                        .map(|s| Duration::from_secs(s).min(MAX_RETRY_AFTER)),
                ),
                Ok(_) => None,
                Err(_) => Some(None),
            };
            match retry_after {
                Some(after) if attempt < config::MAX_RETRIES => {
                    attempt += 1;
                    // urllib3 2.x: no wait before the first retry, then factor * 2^(n-1).
                    let backoff = if attempt <= 1 { 0.0 } else { self.backoff * f64::powi(2.0, attempt as i32 - 1) };
                    let wait = after.unwrap_or(Duration::ZERO).max(Duration::from_secs_f64(backoff));
                    std::thread::sleep(wait);
                }
                _ => return result.map_err(|e| Error::Network(e.to_string())),
            }
        }
    }
}
