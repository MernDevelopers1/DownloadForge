//! DownloadForge HTTP: Range requests, TLS connection pool, and Site Credential authentication.
//!
//! Mental Model for MERN developers:
//! This is like Axios or fetch with an interceptor:
//! `axios.interceptors.request.use((config) => { ... add Basic Auth or Cookie ... })`
//! When connecting to a URL, if site credentials exist (or auth headers are given),
//! it attaches `Authorization: Basic base64(user:pass)` and custom headers seamlessly.

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use reqwest::header::{
    HeaderMap, HeaderName, HeaderValue, ACCEPT_ENCODING, ACCEPT_RANGES, AUTHORIZATION,
    CONTENT_DISPOSITION, CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, ETAG,
    IF_RANGE, LAST_MODIFIED, RANGE, RETRY_AFTER,
};
use reqwest::{Client, StatusCode};
use std::collections::HashMap;
use std::str::FromStr;
use std::time::Duration;
use thiserror::Error;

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

fn retry_after_of(headers: &HeaderMap) -> Option<Duration> {
    header_str(headers, RETRY_AFTER)
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(Duration::from_secs)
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
}

impl RequestAuth {
    pub fn new(username: Option<&str>, password: Option<&str>) -> Self {
        Self {
            username: username.map(|s| s.to_string()),
            password: password.map(|s| s.to_string()),
            custom_headers: HashMap::new(),
            public_only: false,
        }
    }

    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.custom_headers
            .insert(name.to_string(), value.to_string());
        self
    }
}

struct Clients {
    client: Client,
    /// Same settings, but restricted to public destinations (see [`policy`]).
    public_client: Client,
    proxy: ProxyConfig,
}

/// Cheap to clone; every clone sees proxy changes made with [`HttpClient::set_proxy`].
#[derive(Clone)]
pub struct HttpClient {
    inner: std::sync::Arc<std::sync::RwLock<Clients>>,
}

impl HttpClient {
    pub fn new() -> Result<Self, HttpError> {
        Self::with_proxy(ProxyConfig::System)
    }

    pub fn with_proxy(proxy: ProxyConfig) -> Result<Self, HttpError> {
        Ok(Self {
            inner: std::sync::Arc::new(std::sync::RwLock::new(Self::build(proxy)?)),
        })
    }

    fn build(proxy: ProxyConfig) -> Result<Clients, HttpError> {
        let builder = || {
            proxy.apply(
                Client::builder()
                    .user_agent("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
                    // No total timeout: a segment may legitimately stream for hours. Stalls
                    // are detected by the engine's read-idle timeout instead.
                    .connect_timeout(CONNECT_TIMEOUT)
                    .pool_max_idle_per_host(32),
            )
        };
        let client = builder()?.build()?;
        let public_client = builder()?
            .dns_resolver(std::sync::Arc::new(policy::PublicOnlyResolver))
            .redirect(policy::public_redirect_policy())
            .build()?;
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
            // Apply HTTP Basic Auth if credentials are provided
            if let (Some(user), Some(pass)) = (&a.username, &a.password) {
                let token = format!("{}:{}", user, pass);
                let encoded = BASE64.encode(token.as_bytes());
                req = req.header(AUTHORIZATION, format!("Basic {}", encoded));
            }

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
        let send = |req: reqwest::RequestBuilder| {
            self.apply_auth(
                req.header(ACCEPT_ENCODING, "identity")
                    .timeout(PROBE_TIMEOUT),
                auth,
            )
            .send()
        };

        let client = self.client_for(url, auth).await?;
        let head_res = match send(client.head(url)).await {
            // A policy block will not change on the GET fallbacks; report it directly.
            Err(e) if policy::is_blocked(&e) => return Err(Self::net_error(e)),
            other => other,
        };
        let response = match head_res {
            Ok(res) if res.status().is_success() && res.headers().contains_key(CONTENT_LENGTH) => {
                res
            }
            _ => {
                // Fallback 1: GET range 0-0 for media streams (YouTube, CDNs that block HEAD)
                match send(client.get(url).header(RANGE, "bytes=0-0")).await {
                    Ok(res) if ok(res.status()) => res,
                    _ => {
                        // Fallback 2: GET range 0- (open range for TikTok, Instagram, and streaming CDNs)
                        match send(client.get(url).header(RANGE, "bytes=0-")).await {
                            Ok(res) if ok(res.status()) => res,
                            // Fallback 3: Plain GET without Range header
                            _ => send(client.get(url)).await.map_err(Self::net_error)?,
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
        let mut req = self
            .client_for(url, auth)
            .await?
            .get(url)
            .header(RANGE, range_val)
            .header(ACCEPT_ENCODING, "identity");
        if let Some(val) = validator {
            req = req.header(IF_RANGE, val);
        }
        let res = self
            .apply_auth(req, auth)
            .send()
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
}
