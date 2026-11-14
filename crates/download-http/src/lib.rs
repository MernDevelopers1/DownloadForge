//! DownloadForge HTTP: Range requests, TLS connection pool, and Site Credential authentication.
//!
//! Mental Model for MERN developers:
//! This is like Axios or fetch with an interceptor:
//! `axios.interceptors.request.use((config) => { ... add Basic Auth or Cookie ... })`
//! When connecting to a URL, if site credentials exist (or auth headers are given),
//! it attaches `Authorization: Basic base64(user:pass)` and custom headers seamlessly.

use reqwest::header::{
    HeaderMap, HeaderName, HeaderValue, ACCEPT_ENCODING, ACCEPT_RANGES, AUTHORIZATION,
    CONTENT_DISPOSITION, CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, ETAG,
    IF_RANGE, LAST_MODIFIED, RANGE, RETRY_AFTER, WWW_AUTHENTICATE,
};
use reqwest::{Client, StatusCode};
use std::collections::HashMap;
use std::str::FromStr;
use std::time::Duration;
use thiserror::Error;

pub mod auth;
pub mod policy;
pub mod proxy;

pub use proxy::{ManualProxy, ProxyConfig, ProxyKind};

/// Time allowed to establish a TCP + TLS connection.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Total time allowed for a metadata probe (headers only; bodies are never read).
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(20);

/// Request headers that must never be forwarded from the browser: the engine owns
/// transport framing, byte ranges and (identity) content encoding.
const BLOCKED_FORWARD_HEADERS: &[&str] = &[
    "range",
    "if-range",
    "content-length",
    "host",
    "connection",
    "accept-encoding",
    "transfer-encoding",
    "te",
    "upgrade",
    "keep-alive",
    "proxy-connection",
];

pub fn is_blocked_forward_header(name: &str) -> bool {
    BLOCKED_FORWARD_HEADERS
        .iter()
        .any(|h| name.eq_ignore_ascii_case(h))
}

#[derive(Error, Debug)]
pub enum HttpError {
    #[error("Network error: {0}")]
    Network(#[from] reqwest::Error),
    #[error("Invalid URL: {0}")]
    InvalidUrl(#[from] url::ParseError),
    #[error("Server returned HTTP status {code}")]
    HttpStatus {
        code: u16,
        retry_after: Option<Duration>,
    },
    #[error("Server ignored the byte-range request (answered 200 for offset {offset})")]
    RangeIgnored { offset: u64 },
    #[error("Server returned a mismatching Content-Range: {0}")]
    RangeMismatch(String),
    #[error("Remote file changed during download (validator mismatch)")]
    RemoteChanged,
    #[error("Unsupported Content-Encoding for ranged transfer: {0}")]
    ContentEncoding(String),
    #[error("Connection stalled: no data received for {0:?}")]
    Stalled(Duration),
    #[error("Connection closed before the requested range was complete")]
    UnexpectedEof,
    #[error("Blocked by network policy: {0}")]
    Blocked(String),
}

impl HttpError {
    /// Whether retrying the same request later may succeed.
    pub fn is_transient(&self) -> bool {
        match self {
            HttpError::Network(e) => !e.is_builder() && !e.is_redirect(),
            HttpError::HttpStatus { code, .. } => {
                matches!(code, 408 | 425 | 429) || (*code >= 500 && *code != 501 && *code != 505)
            }
            HttpError::RangeMismatch(_) | HttpError::Stalled(_) | HttpError::UnexpectedEof => true,
            _ => false,
        }
    }

    /// Server-requested back-off (`Retry-After`), if any.
    pub fn retry_after(&self) -> Option<Duration> {
        match self {
            HttpError::HttpStatus { retry_after, .. } => *retry_after,
            _ => None,
        }
    }

    /// Stable machine-readable code for UI and FFI layers.
    pub fn code(&self) -> String {
        match self {
            HttpError::Network(e) if e.is_timeout() => "NET_TIMEOUT".into(),
            HttpError::Network(e) if e.is_connect() => "NET_CONNECT".into(),
            HttpError::Network(_) => "NET_IO".into(),
            HttpError::InvalidUrl(_) => "URL_INVALID".into(),
            HttpError::HttpStatus { code, .. } => format!("HTTP_{}", code),
            HttpError::RangeIgnored { .. } => "RANGE_IGNORED".into(),
            HttpError::RangeMismatch(_) => "RANGE_MISMATCH".into(),
            HttpError::RemoteChanged => "REMOTE_CHANGED".into(),
            HttpError::ContentEncoding(_) => "CONTENT_ENCODING".into(),
            HttpError::Stalled(_) => "NET_STALLED".into(),
            HttpError::UnexpectedEof => "NET_EOF".into(),
            HttpError::Blocked(_) => "POLICY_BLOCKED".into(),
        }
    }
}

fn header_str(headers: &HeaderMap, name: reqwest::header::HeaderName) -> Option<&str> {
    headers.get(name).and_then(|v| v.to_str().ok())
}

fn validator_of(headers: &HeaderMap) -> Option<String> {
    header_str(headers, ETAG)
        .or_else(|| header_str(headers, LAST_MODIFIED))
        .map(|v| v.to_string())
}

pub fn retry_after_of(headers: &HeaderMap) -> Option<Duration> {
    let s = header_str(headers, RETRY_AFTER)?.trim();
    if let Ok(secs) = s.parse::<u64>() {
        return Some(Duration::from_secs(secs));
    }
    parse_http_date(s).map(|target| {
        target
            .duration_since(std::time::SystemTime::now())
            .unwrap_or(Duration::ZERO)
    })
}

/// Parses an HTTP-date per RFC 9110 §5.6.7 (IMF-fixdate, RFC 850, asctime).
pub fn parse_http_date(s: &str) -> Option<std::time::SystemTime> {
    let s = s.trim();
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() < 4 {
        return None;
    }

    fn parse_month(m: &str) -> Option<usize> {
        match m.to_ascii_lowercase().as_str() {
            "jan" => Some(1),
            "feb" => Some(2),
            "mar" => Some(3),
            "apr" => Some(4),
            "may" => Some(5),
            "jun" => Some(6),
            "jul" => Some(7),
            "aug" => Some(8),
            "sep" => Some(9),
            "oct" => Some(10),
            "nov" => Some(11),
            "dec" => Some(12),
            _ => None,
        }
    }

    fn parse_time(t: &str) -> Option<(u32, u32, u32)> {
        let mut it = t.split(':');
        let h = it.next()?.parse::<u32>().ok()?;
        let m = it.next()?.parse::<u32>().ok()?;
        let s = it.next()?.parse::<u32>().ok()?;
        if h < 24 && m < 60 && s <= 60 && it.next().is_none() {
            Some((h, m, s))
        } else {
            None
        }
    }

    fn is_leap_year(y: i64) -> bool {
        (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0)
    }

    fn days_from_1970(year: i64) -> i64 {
        let y = year - 1;
        let leaps = (y / 4 - y / 100 + y / 400) - (1969 / 4 - 1969 / 100 + 1969 / 400);
        (year - 1970) * 365 + leaps
    }

    const DAYS_BEFORE_MONTH: [i64; 13] = [0, 0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];

    let (day, month, year, (hour, min, sec)) = if parts[0].ends_with(',') {
        if parts[1].contains('-') {
            // RFC 850: "06-Nov-94"
            let mut date_parts = parts[1].split('-');
            let d = date_parts.next()?.parse::<u32>().ok()?;
            let m = parse_month(date_parts.next()?)?;
            let mut y = date_parts.next()?.parse::<i64>().ok()?;
            if y < 70 {
                y += 2000;
            } else if y < 100 {
                y += 1900;
            }
            let time = parse_time(parts[2])?;
            (d, m, y, time)
        } else {
            // IMF-fixdate: "Sun, 06 Nov 1994 08:49:37 GMT"
            if parts.len() < 5 {
                return None;
            }
            let d = parts[1].parse::<u32>().ok()?;
            let m = parse_month(parts[2])?;
            let y = parts[3].parse::<i64>().ok()?;
            let time = parse_time(parts[4])?;
            (d, m, y, time)
        }
    } else {
        // asctime: "Sun Nov  6 08:49:37 1994"
        if parts.len() < 5 {
            return None;
        }
        let m = parse_month(parts[1])?;
        let d = parts[2].parse::<u32>().ok()?;
        let time = parse_time(parts[3])?;
        let y = parts[4].parse::<i64>().ok()?;
        (d, m, y, time)
    };

    if month == 0 || month > 12 || day == 0 || day > 31 {
        return None;
    }

    let leap_day = if month > 2 && is_leap_year(year) {
        1
    } else {
        0
    };
    let total_days = days_from_1970(year) + DAYS_BEFORE_MONTH[month] + leap_day + (day as i64 - 1);
    if total_days < 0 {
        return None;
    }
    let total_secs = total_days * 86400 + hour as i64 * 3600 + min as i64 * 60 + sec as i64;
    if total_secs < 0 {
        return None;
    }
    Some(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(total_secs as u64))
}

/// Parses `bytes START-END/TOTAL` (TOTAL may be `*`).
pub fn parse_content_range(v: &str) -> Option<(u64, u64, Option<u64>)> {
    let rest = v.trim().strip_prefix("bytes")?.trim();
    let (span, total) = rest.split_once('/')?;
    let (s, e) = span.split_once('-')?;
    let total = total.trim().parse::<u64>().ok();
    Some((s.trim().parse().ok()?, e.trim().parse().ok()?, total))
}

fn check_identity_encoding(headers: &HeaderMap) -> Result<(), HttpError> {
    match header_str(headers, CONTENT_ENCODING) {
        Some(enc) if !enc.trim().is_empty() && !enc.eq_ignore_ascii_case("identity") => {
            Err(HttpError::ContentEncoding(enc.to_string()))
        }
        _ => Ok(()),
    }
}

/// Result of [`HttpClient::get_page_with_policy`]. `body` is `None` for non-text responses.
#[derive(Debug, Clone)]
pub struct FetchedPage {
    pub final_url: String,
    pub content_type: String,
    pub body: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ProbeInfo {
    pub url: String,
    pub final_url: String,
    pub total_bytes: Option<u64>,
    pub ranges: bool,
    pub validator: Option<String>,
    pub content_disposition: Option<String>,
    pub content_type: Option<String>,
}

/// Optional site authentication credentials passed into HTTP client methods.
#[derive(Debug, Clone, Default)]
pub struct RequestAuth {
    pub username: Option<String>,
    pub password: Option<String>,
    pub custom_headers: HashMap<String, String>,
    /// The request originates from a web page (browser integration): refuse loopback, private
    /// and link-local destinations, including via redirects and DNS answers (SSRF protection).
    pub public_only: bool,
    /// Whether Basic authentication is permitted over unencrypted HTTP (P9-0).
    pub allow_unencrypted_basic: bool,
}

impl RequestAuth {
    pub fn new(username: Option<&str>, password: Option<&str>) -> Self {
        Self {
            username: username.map(|s| s.to_string()),
            password: password.map(|s| s.to_string()),
            custom_headers: HashMap::new(),
            public_only: false,
            allow_unencrypted_basic: false,
        }
    }

    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.custom_headers
            .insert(name.to_string(), value.to_string());
        self
    }

    pub fn with_allow_unencrypted_basic(mut self, allow: bool) -> Self {
        self.allow_unencrypted_basic = allow;
        self
    }
}

struct Clients {
    client: Client,
    /// Same settings, but restricted to public destinations (see [`policy`]).
    public_client: Client,
    proxy: ProxyConfig,
}

/// Resolved site login information for authentication challenges.
#[derive(Debug, Clone, Default)]
pub struct ResolvedSiteLogin {
    pub username: String,
    pub password: String,
    pub allow_unencrypted_http: bool,
}

/// Looks up a login (user, password) for a host: the Site Manager, with the password from the
/// OS keyring (P7-5). Only asked when a server answers 401.
pub type CredentialProvider =
    std::sync::Arc<dyn Fn(&str) -> Option<ResolvedSiteLogin> + Send + Sync>;

/// Cheap to clone; every clone sees proxy changes made with [`HttpClient::set_proxy`] and the
/// credential provider.
#[derive(Clone)]
pub struct HttpClient {
    inner: std::sync::Arc<std::sync::RwLock<Clients>>,
    creds: std::sync::Arc<std::sync::RwLock<Option<CredentialProvider>>>,
    /// Digest state per origin, so later requests answer the challenge up front (nonce count).
    digests: std::sync::Arc<std::sync::Mutex<HashMap<String, (auth::DigestChallenge, u32)>>>,
}

impl HttpClient {
    pub fn new() -> Result<Self, HttpError> {
        Self::with_proxy(ProxyConfig::System)
    }

    pub fn with_proxy(proxy: ProxyConfig) -> Result<Self, HttpError> {
        Ok(Self {
            inner: std::sync::Arc::new(std::sync::RwLock::new(Self::build(proxy)?)),
            creds: Default::default(),
            digests: Default::default(),
        })
    }

    /// One client configuration; `public_only` adds the public-only resolver and redirect rule.
    fn builder(
        proxy: &ProxyConfig,
        public_only: bool,
    ) -> Result<reqwest::ClientBuilder, reqwest::Error> {
        let b = proxy.apply(
            Client::builder()
                .user_agent("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
                // No total timeout: a segment may legitimately stream for hours. Stalls are
                // detected by the engine's read-idle timeout instead.
                .connect_timeout(CONNECT_TIMEOUT)
                .pool_max_idle_per_host(32),
        )?;
        Ok(if public_only {
            b.dns_resolver(std::sync::Arc::new(policy::PublicOnlyResolver {
                proxy_host: proxy.proxy_host().map(str::to_string),
            }))
            .redirect(policy::public_redirect_policy())
        } else {
            b
        })
    }

    fn build(proxy: ProxyConfig) -> Result<Clients, HttpError> {
        let client = Self::builder(&proxy, false)?.build()?;
        let public_client = Self::builder(&proxy, true)?.build()?;
        Ok(Clients {
            client,
            public_client,
            proxy,
        })
    }

    /// Switches every clone to a new proxy configuration (P7-4). Requests already running keep
    /// their connection; new requests use the new clients.
    pub fn set_proxy(&self, proxy: ProxyConfig) -> Result<(), HttpError> {
        if self.proxy() == proxy {
            return Ok(()); // keep the connection pools
        }
        let built = Self::build(proxy)?;
        *self.inner.write().expect("http clients lock") = built;
        Ok(())
    }

    /// Sets where logins come from when a server asks (P7-5). `None` disables it.
    pub fn set_credential_provider(&self, provider: Option<CredentialProvider>) {
        *self.creds.write().expect("credential provider lock") = provider;
    }

    fn credentials_for(&self, host: &str, auth: Option<&RequestAuth>) -> Option<ResolvedSiteLogin> {
        if let Some(user) = auth.and_then(|a| a.username.clone()) {
            return Some(ResolvedSiteLogin {
                username: user,
                password: auth.and_then(|a| a.password.clone()).unwrap_or_default(),
                allow_unencrypted_http: auth.is_some_and(|a| a.allow_unencrypted_basic),
            });
        }
        let provider = self
            .creds
            .read()
            .expect("credential provider lock")
            .clone()?;
        provider(host)
    }

    /// Sends a request and answers a 401 challenge with the host's login: Digest (SHA-256 over
    /// MD5), then NTLMv2, then Basic. Nothing secret is sent before the server asks, except a
    /// Digest answer to a challenge this origin already issued.
    async fn send_authed(
        &self,
        client: &Client,
        url: &str,
        method: &str,
        auth: Option<&RequestAuth>,
        build: &(dyn Fn(&Client) -> reqwest::RequestBuilder + Send + Sync),
    ) -> Result<reqwest::Response, reqwest::Error> {
        let parsed = reqwest::Url::parse(url).ok();
        let host = parsed
            .as_ref()
            .and_then(|u| u.host_str())
            .unwrap_or("")
            .trim_start_matches('[')
            .trim_end_matches(']')
            .to_string();
        let origin = parsed
            .as_ref()
            .map(|u| {
                format!(
                    "{}://{}:{}",
                    u.scheme(),
                    host,
                    u.port_or_known_default().unwrap_or(0)
                )
            })
            .unwrap_or_default();
        let uri = parsed
            .as_ref()
            .map(|u| match u.query() {
                Some(q) => format!("{}?{}", u.path(), q),
                None => u.path().to_string(),
            })
            .unwrap_or_else(|| "/".into());
        let digest_answer = |origin: &str, uri: &str, user: &str, pass: &str| -> Option<String> {
            let mut m = self.digests.lock().expect("digest lock");
            let (challenge, nc) = m.get_mut(origin)?;
            *nc += 1;
            let cnonce = auth::random_bytes::<16>()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>();
            Some(auth::digest_authorization(
                challenge, user, pass, method, uri, *nc, &cnonce,
            ))
        };

        let known_digest = self
            .digests
            .lock()
            .expect("digest lock")
            .contains_key(&origin);
        let pre = if known_digest {
            self.credentials_for(&host, auth)
                .and_then(|l| digest_answer(&origin, &uri, &l.username, &l.password))
        } else {
            None
        };
        let mut req = self.apply_auth(build(client), auth);
        if let Some(h) = &pre {
            req = req.header(AUTHORIZATION, h);
        }
        let res = req
            .try_clone()
            .unwrap_or_else(|| self.apply_auth(build(client), auth))
            .send()
            .await?;
        if res.status() != StatusCode::UNAUTHORIZED {
            return Ok(res);
        }
        // If redirected, use the final URL's host and scheme to look up credentials and origin
        let final_url = res.url();
        let host = final_url
            .host_str()
            .unwrap_or("")
            .trim_start_matches('[')
            .trim_end_matches(']')
            .to_string();
        let origin = format!(
            "{}://{}:{}",
            final_url.scheme(),
            host,
            final_url.port_or_known_default().unwrap_or(0)
        );
        let uri = match final_url.query() {
            Some(q) => format!("{}?{}", final_url.path(), q),
            None => final_url.path().to_string(),
        };

        // The job's own login (and its browser cookies) belong to the host the job named. After
        // a redirect to another host, only that host's Site Manager login may answer.
        let orig_host = parsed
            .as_ref()
            .and_then(|u| u.host_str())
            .unwrap_or("")
            .trim_start_matches('[')
            .trim_end_matches(']')
            .to_ascii_lowercase();
        let cross_host = !host.eq_ignore_ascii_case(&orig_host);
        let job_auth = if cross_host { None } else { auth };
        let Some(login) = self.credentials_for(&host, job_auth) else {
            return Ok(res);
        };
        // Answer the challenge with the *same* request (Range, If-Range, Accept-Encoding,
        // timeout: A5.2) sent to the final URL, plus the Authorization header.
        let target = final_url.clone();
        let replay = |authz: String| {
            let target = target.clone();
            let rebuilt = req.try_clone().and_then(|b| b.build().ok());
            let fallback = self.apply_auth(build(client), job_auth);
            async move {
                let mut request = match rebuilt {
                    Some(r) => r,
                    None => fallback.build()?,
                };
                *request.url_mut() = target;
                let headers = request.headers_mut();
                headers.remove(AUTHORIZATION);
                if cross_host {
                    headers.remove(reqwest::header::COOKIE);
                }
                if let Ok(v) = HeaderValue::from_str(&authz) {
                    headers.insert(AUTHORIZATION, v);
                }
                client.execute(request).await
            }
        };
        let challenges = auth::parse_challenges(
            res.headers()
                .get_all(WWW_AUTHENTICATE)
                .iter()
                .filter_map(|v| v.to_str().ok()),
        );
        let digest = challenges
            .iter()
            .filter_map(|c| match c {
                auth::Challenge::Digest(d) => Some(d),
                _ => None,
            })
            .max_by_key(|d| d.algorithm.to_ascii_uppercase().starts_with("SHA-256"));
        let login_pair = (login.username.clone(), login.password.clone());
        if let Some(d) = digest {
            // A fresh challenge (new nonce, or our cached answer was refused): start at nc=1.
            self.digests
                .lock()
                .expect("digest lock")
                .insert(origin.clone(), (d.clone(), 0));
            let h = digest_answer(&origin, &uri, &login.username, &login.password)
                .expect("just inserted");
            let res = replay(h).await?;
            if res.status() == StatusCode::UNAUTHORIZED {
                // Wrong login: forget the state so the next request asks again.
                self.digests.lock().expect("digest lock").remove(&origin);
            }
            return Ok(res);
        }
        if challenges
            .iter()
            .any(|c| matches!(c, auth::Challenge::Ntlm(_)))
        {
            return self.send_ntlm(auth, build, &login_pair).await;
        }
        if challenges.contains(&auth::Challenge::Basic) {
            // Basic auth transmits credentials in base64 without encryption. Refuse over plain
            // http:// unless the destination is loopback (for local development/testing) or the
            // Site Manager login explicitly opts in (P9-0).
            let effective_host = final_url.host_str().unwrap_or("");
            let is_loopback = effective_host == "localhost"
                || effective_host == "127.0.0.1"
                || effective_host == "::1"
                || effective_host == "[::1]"
                || effective_host.starts_with("127.0.0.1:")
                || effective_host.starts_with("localhost:");
            // Phase 10 (P10-0): Loopback exemption checks the connect target (no proxy in between),
            // not merely the URL host, because a proxy could observe plain HTTP credentials.
            let connect_target_is_loopback = is_loopback && !self.proxy().may_proxy();
            let is_secure = final_url.scheme() == "https"
                || connect_target_is_loopback
                || login.allow_unencrypted_http;
            if !is_secure {
                return Ok(res);
            }
            return replay(auth::basic_authorization(&login.username, &login.password)).await;
        }
        Ok(res)
    }

    /// NTLM authenticates a TCP connection, so the handshake runs on a client that holds exactly
    /// one HTTP/1.1 connection: Type 1 -> 401 with Type 2 -> the request again with Type 3.
    async fn send_ntlm(
        &self,
        auth: Option<&RequestAuth>,
        build: &(dyn Fn(&Client) -> reqwest::RequestBuilder + Send + Sync),
        login: &(String, String),
    ) -> Result<reqwest::Response, reqwest::Error> {
        let proxy = self.proxy();
        let one = Self::builder(&proxy, auth.is_some_and(|a| a.public_only))?
            .pool_max_idle_per_host(1)
            .http1_only()
            .build()?;
        let first = self
            .apply_auth(build(&one), auth)
            .header(AUTHORIZATION, auth::ntlm_negotiate())
            .send()
            .await?;
        if first.status() != StatusCode::UNAUTHORIZED {
            return Ok(first);
        }
        let challenge = first
            .headers()
            .get_all(WWW_AUTHENTICATE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .find_map(|v| v.strip_prefix("NTLM ").and_then(auth::ntlm_parse_challenge));
        let Some(challenge) = challenge else {
            return Ok(first);
        };
        // Read the 401 body so the same connection carries the next request.
        let _ = first.bytes().await;
        let answer = auth::ntlm_authenticate(
            &challenge,
            &login.0,
            &login.1,
            auth::random_bytes::<8>(),
            auth::filetime_now(),
        );
        self.apply_auth(build(&one), auth)
            .header(AUTHORIZATION, answer)
            .send()
            .await
    }

    pub fn proxy(&self) -> ProxyConfig {
        self.inner.read().expect("http clients lock").proxy.clone()
    }

    /// Enforces the public-only policy on `url` (A5.15): no literal private address, and when
    /// a proxy may resolve the name itself (so the public-only resolver never sees it), the
    /// name is resolved here first and every address must be public.
    pub async fn check_public(&self, url: &reqwest::Url) -> Result<(), HttpError> {
        policy::check_url(url).map_err(|e| HttpError::Blocked(e.to_string()))?;
        if !self.proxy().may_proxy() {
            return Ok(());
        }
        let Some(host) = url.host_str() else {
            return Err(HttpError::Blocked(url.to_string()));
        };
        let host = host.trim_start_matches('[').trim_end_matches(']');
        if host.parse::<std::net::IpAddr>().is_ok() {
            return Ok(()); // literal: already checked above
        }
        let port = url.port_or_known_default().unwrap_or(443);
        let addrs: Vec<_> = tokio::net::lookup_host((host, port))
            .await
            .map_err(|e| HttpError::Blocked(format!("{host}: {e}")))?
            .collect();
        if addrs.is_empty() || addrs.iter().any(|a| !policy::is_public_ip(a.ip())) {
            return Err(HttpError::Blocked(format!(
                "{host} resolves to a local or private network address"
            )));
        }
        Ok(())
    }

    /// Picks the client for a request and enforces the destination policy on its URL.
    async fn client_for(&self, url: &str, auth: Option<&RequestAuth>) -> Result<Client, HttpError> {
        if auth.is_some_and(|a| a.public_only) {
            let parsed = reqwest::Url::parse(url)?;
            self.check_public(&parsed).await?;
            Ok(self
                .inner
                .read()
                .expect("http clients lock")
                .public_client
                .clone())
        } else {
            Ok(self.inner.read().expect("http clients lock").client.clone())
        }
    }

    /// Converts transport errors, surfacing policy blocks (raised inside DNS/redirect handling).
    pub fn net_error(e: reqwest::Error) -> HttpError {
        // Error messages end up in logs and the UI; signed CDN URLs carry credentials in the query.
        let e = e.without_url();
        if policy::is_blocked(&e) {
            HttpError::Blocked(e.to_string())
        } else {
            HttpError::Network(e)
        }
    }

    /// Attaches Basic Auth and custom headers to an outgoing request builder.
    fn apply_auth(
        &self,
        mut req: reqwest::RequestBuilder,
        auth: Option<&RequestAuth>,
    ) -> reqwest::RequestBuilder {
        if let Some(a) = auth {
            // Logins are not sent up front: `send_authed` answers the server's 401 challenge
            // (Basic, Digest or NTLM), so a password never goes to a server that did not ask.

            // Apply custom headers (like Cookie, Referer, User-Agent)
            // Filter out transport/range headers so they never override segment range requests
            for (key, val) in &a.custom_headers {
                if is_blocked_forward_header(key) {
                    continue;
                }
                if let (Ok(hname), Ok(hval)) =
                    (HeaderName::from_str(key), HeaderValue::from_str(val))
                {
                    req = req.header(hname, hval);
                }
            }
        }
        req
    }

    pub async fn probe(&self, url: &str) -> Result<ProbeInfo, HttpError> {
        self.probe_with_auth(url, None).await
    }

    /// Fetches full response body text from  respecting proxy and public-only check.
    pub async fn get_text(&self, url: &str) -> Result<String, HttpError> {
        self.get_text_with_policy(url, false).await
    }

    /// Same, with explicit  SSRF check (A5.15).
    pub async fn get_text_with_policy(
        &self,
        url: &str,
        public_only: bool,
    ) -> Result<String, HttpError> {
        let parsed = reqwest::Url::parse(url)?;
        if public_only {
            self.check_public(&parsed).await?;
        }
        let raw = self.raw_client(public_only);
        let resp = self
            .send_authed(&raw, url, "GET", None, &|c| c.get(parsed.clone()))
            .await?;
        if !resp.status().is_success() {
            return Err(HttpError::HttpStatus {
                code: resp.status().as_u16(),
                retry_after: None,
            });
        }
        Ok(resp.text().await?)
    }

    /// One crawler GET (Site Grabber): the final URL after redirects, the Content-Type and, only
    /// for HTML or text, the body capped at `max_bytes`. Other bodies (files behind links without
    /// an extension) are never read, so a multi-GB file costs one request header, not memory.
    pub async fn get_page_with_policy(
        &self,
        url: &str,
        public_only: bool,
        max_bytes: usize,
    ) -> Result<FetchedPage, HttpError> {
        let parsed = reqwest::Url::parse(url)?;
        if public_only {
            self.check_public(&parsed).await?;
        }
        let raw = self.raw_client(public_only);
        let mut resp = self
            .send_authed(&raw, url, "GET", None, &|c| c.get(parsed.clone()))
            .await?;
        if !resp.status().is_success() {
            return Err(HttpError::HttpStatus {
                code: resp.status().as_u16(),
                retry_after: None,
            });
        }
        let final_url = resp.url().to_string();
        let content_type = header_str(resp.headers(), CONTENT_TYPE)
            .unwrap_or("")
            .to_ascii_lowercase();
        let is_text = content_type.is_empty()
            || content_type.contains("html")
            || content_type.starts_with("text/");
        if !is_text {
            return Ok(FetchedPage {
                final_url,
                content_type,
                body: None,
            });
        }
        let mut buf = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(Self::net_error)? {
            let room = max_bytes.saturating_sub(buf.len());
            buf.extend_from_slice(&chunk[..chunk.len().min(room)]);
            if buf.len() >= max_bytes {
                break;
            }
        }
        Ok(FetchedPage {
            final_url,
            content_type,
            body: Some(String::from_utf8_lossy(&buf).into_owned()),
        })
    }

    /// The underlying client (HLS/DASH). With `public_only`, call [`HttpClient::check_public`]
    /// on every URL before requesting it.
    pub fn raw_client(&self, public_only: bool) -> Client {
        let c = self.inner.read().expect("http clients lock");
        if public_only {
            c.public_client.clone()
        } else {
            c.client.clone()
        }
    }

    /// Probes remote URL with optional authentication credentials.
    /// Uses HEAD first, and falls back to GET Range 0-0, then GET Range 0-, then plain GET.
    pub async fn probe_with_auth(
        &self,
        url: &str,
        auth: Option<&RequestAuth>,
    ) -> Result<ProbeInfo, HttpError> {
        let ok = |s: StatusCode| s.is_success() || s == StatusCode::PARTIAL_CONTENT;
        let client = self.client_for(url, auth).await?;
        let send = |method: &'static str, range: Option<&'static str>| {
            let client = &client;
            async move {
                let build = move |c: &Client| {
                    let r = if method == "HEAD" {
                        c.head(url)
                    } else {
                        c.get(url)
                    };
                    let r = r.header(ACCEPT_ENCODING, "identity").timeout(PROBE_TIMEOUT);
                    match range {
                        Some(v) => r.header(RANGE, v),
                        None => r,
                    }
                };
                self.send_authed(client, url, method, auth, &build).await
            }
        };
        let head_res = match send("HEAD", None).await {
            // A policy block will not change on the GET fallbacks; report it directly.
            Err(e) if policy::is_blocked(&e) => return Err(Self::net_error(e)),
            other => other,
        };
        let response = match head_res {
            // A HEAD saying `Content-Length: 0` is not trusted: dynamic pages (YouTube watch
            // pages) answer HEAD that way and still send a body to GET. A really empty file is
            // confirmed by the GET fallbacks below.
            Ok(res)
                if res.status().is_success()
                    && header_str(res.headers(), CONTENT_LENGTH)
                        .and_then(|v| v.parse::<u64>().ok())
                        .is_some_and(|n| n > 0) =>
            {
                res
            }
            _ => {
                // Fallback 1: GET range 0-0 for media streams (YouTube, CDNs that block HEAD)
                match send("GET", Some("bytes=0-0")).await {
                    Ok(res) if ok(res.status()) => res,
                    _ => {
                        // Fallback 2: GET range 0- (open range for TikTok, Instagram, and streaming CDNs)
                        match send("GET", Some("bytes=0-")).await {
                            Ok(res) if ok(res.status()) => res,
                            // Fallback 3: Plain GET without Range header
                            _ => send("GET", None).await.map_err(Self::net_error)?,
                        }
                    }
                }
            }
        };

        let status = response.status();
        if !ok(status) {
            return Err(HttpError::HttpStatus {
                code: status.as_u16(),
                retry_after: retry_after_of(response.headers()),
            });
        }

        let headers = response.headers();
        let content_range = header_str(headers, CONTENT_RANGE).and_then(parse_content_range);
        let final_url = response.url().to_string();
        let content_disposition = header_str(headers, CONTENT_DISPOSITION).map(|s| s.to_string());
        let content_type = header_str(headers, CONTENT_TYPE).map(|s| s.to_string());

        // On a 206 the Content-Length is the size of the *slice* (e.g. 1 byte for `bytes=0-0`);
        // the full size is only in Content-Range's `/TOTAL`.
        let total_bytes = if status == StatusCode::PARTIAL_CONTENT {
            content_range.and_then(|(_, _, total)| total)
        } else {
            header_str(headers, CONTENT_LENGTH).and_then(|v| v.parse::<u64>().ok())
        };

        let ranges = header_str(headers, ACCEPT_RANGES)
            .map(|v| v.eq_ignore_ascii_case("bytes"))
            .unwrap_or(false)
            || status == StatusCode::PARTIAL_CONTENT;

        Ok(ProbeInfo {
            url: url.to_string(),
            final_url,
            total_bytes,
            ranges,
            validator: validator_of(headers),
            content_disposition,
            content_type,
        })
    }

    /// Fetches an HTTP byte range for a segment worker and **validates** that the response body
    /// really starts at `start`. A response is accepted only if it is:
    /// - `206` with `Content-Range` starting exactly at `start`, or
    /// - `200` (full body) when `start == 0` and the validator (if known) is unchanged.
    ///
    /// Any other `200` is reported as [`HttpError::RangeIgnored`] or [`HttpError::RemoteChanged`]
    /// so the engine never writes a body at the wrong offset.
    pub async fn fetch_range_with_auth(
        &self,
        url: &str,
        start: u64,
        end: Option<u64>,
        validator: Option<&str>,
        auth: Option<&RequestAuth>,
    ) -> Result<reqwest::Response, HttpError> {
        let range_val = match end {
            Some(e) => format!("bytes={}-{}", start, e),
            None => format!("bytes={}-", start),
        };
        let client = self.client_for(url, auth).await?;
        let build = |c: &Client| {
            let req = c
                .get(url)
                .header(RANGE, range_val.as_str())
                .header(ACCEPT_ENCODING, "identity");
            match validator {
                Some(val) => req.header(IF_RANGE, val),
                None => req,
            }
        };
        let res = self
            .send_authed(&client, url, "GET", auth, &build)
            .await
            .map_err(Self::net_error)?;
        let status = res.status();
        let headers = res.headers();

        if status == StatusCode::PARTIAL_CONTENT {
            check_identity_encoding(headers)?;
            let cr = header_str(headers, CONTENT_RANGE)
                .unwrap_or_default()
                .to_string();
            match parse_content_range(&cr) {
                Some((s, _, _)) if s == start => Ok(res),
                _ => Err(HttpError::RangeMismatch(format!(
                    "requested {}-, got '{}'",
                    start, cr
                ))),
            }
        } else if status.is_success() {
            check_identity_encoding(headers)?;
            let changed = match (validator, validator_of(headers)) {
                (Some(expected), Some(actual)) => expected != actual,
                _ => false,
            };
            if changed {
                Err(HttpError::RemoteChanged)
            } else if start == 0 {
                Ok(res)
            } else {
                Err(HttpError::RangeIgnored { offset: start })
            }
        } else {
            Err(HttpError::HttpStatus {
                code: status.as_u16(),
                retry_after: retry_after_of(headers),
            })
        }
    }

    /// Standard fetch_range without explicit auth (backwards-compatible).
    pub async fn fetch_range(
        &self,
        url: &str,
        start: u64,
        end: Option<u64>,
        validator: Option<&str>,
    ) -> Result<reqwest::Response, HttpError> {
        self.fetch_range_with_auth(url, start, end, validator, None)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::engine::general_purpose::STANDARD as BASE64;
    use base64::Engine;

    #[test]
    fn test_request_auth_basic_auth_encoding() {
        let auth = RequestAuth::new(Some("admin"), Some("secret123"))
            .with_header("User-Agent", "DownloadForge/0.1.0");

        assert_eq!(auth.username.as_deref(), Some("admin"));
        assert_eq!(auth.password.as_deref(), Some("secret123"));
        assert_eq!(
            auth.custom_headers.get("User-Agent").unwrap(),
            "DownloadForge/0.1.0"
        );

        // Verify base64 string
        let token = format!("{}:{}", auth.username.unwrap(), auth.password.unwrap());
        let encoded = BASE64.encode(token.as_bytes());
        assert_eq!(encoded, "YWRtaW46c2VjcmV0MTIz");
    }

    #[test]
    fn test_parse_content_range() {
        assert_eq!(
            parse_content_range("bytes 0-0/12345"),
            Some((0, 0, Some(12345)))
        );
        assert_eq!(
            parse_content_range("bytes 100-199/*"),
            Some((100, 199, None))
        );
        assert_eq!(parse_content_range("items 1-2/3"), None);
        assert_eq!(parse_content_range("bytes */100"), None);
    }

    #[test]
    fn test_browser_transport_headers_blocked() {
        for h in [
            "Range",
            "accept-encoding",
            "Connection",
            "Host",
            "If-Range",
            "TE",
        ] {
            assert!(is_blocked_forward_header(h), "{h}");
        }
        for h in ["Cookie", "Referer", "User-Agent", "Authorization", "Origin"] {
            assert!(!is_blocked_forward_header(h), "{h}");
        }
    }

    #[test]
    fn test_transient_classification() {
        let s = |code| HttpError::HttpStatus {
            code,
            retry_after: None,
        };
        assert!(s(503).is_transient() && s(429).is_transient() && s(408).is_transient());
        assert!(!s(404).is_transient() && !s(403).is_transient() && !s(501).is_transient());
        assert!(!HttpError::RangeIgnored { offset: 1 }.is_transient());
        assert_eq!(s(404).code(), "HTTP_404");
    }

    #[test]
    fn test_parse_http_date_formats() {
        // Standard IMF-fixdate: Sun, 06 Nov 1994 08:49:37 GMT -> 784111777 secs since UNIX_EPOCH
        let t1 = parse_http_date("Sun, 06 Nov 1994 08:49:37 GMT").unwrap();
        assert_eq!(
            t1.duration_since(std::time::SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
            784111777
        );

        // RFC 850 format
        let t2 = parse_http_date("Sunday, 06-Nov-94 08:49:37 GMT").unwrap();
        assert_eq!(
            t2.duration_since(std::time::SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
            784111777
        );

        // asctime format
        let t3 = parse_http_date("Sun Nov  6 08:49:37 1994").unwrap();
        assert_eq!(
            t3.duration_since(std::time::SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
            784111777
        );

        // HeaderMap with HTTP-date in future
        let mut headers = HeaderMap::new();
        headers.insert(
            RETRY_AFTER,
            HeaderValue::from_static("Sun, 06 Nov 2050 08:49:37 GMT"),
        );
        let ra = retry_after_of(&headers);
        assert!(ra.is_some());
        assert!(ra.unwrap() > Duration::from_secs(86400 * 365));

        // HeaderMap with integer seconds
        let mut headers_secs = HeaderMap::new();
        headers_secs.insert(RETRY_AFTER, HeaderValue::from_static("120"));
        assert_eq!(
            retry_after_of(&headers_secs),
            Some(Duration::from_secs(120))
        );
    }
}
